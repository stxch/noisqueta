//! Gravação do set: vídeo do visual (sem interface) + áudio do master.
//!
//! - Vídeo: quadros NV12 lidos da GPU (`Renderer::rec_*`) vão por um canal para
//!   uma thread que escreve no stdin de um ffmpeg (NVENC, ou x264 sem NVIDIA),
//!   gerando um `.parcial.mkv`. O índice de cada quadro vem do relógio da
//!   gravação: se a saída ao vivo engasgar, o quadro anterior é repetido e o
//!   vídeo não perde a sincronia com o áudio.
//! - Áudio: outra thread lê a cópia estéreo da captura (`TapShared`) e grava um
//!   `.parcial.wav` (16 bits), completando com silêncio quando a saída do
//!   Windows fica parada. O cabeçalho é reescrito a cada segundo: se o app cair,
//!   os dois arquivos continuam legíveis.
//! - No fim, os dois viram um `.mp4` (vídeo copiado, áudio AAC 320k) e os
//!   parciais são apagados. Parciais esquecidos aparecem no painel para recuperar.

use anyhow::{anyhow, Context, Result};
use pulso_audio::TapShared;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    H264,
    Hevc,
}

#[derive(Clone, Debug)]
pub struct RecOptions {
    pub w: u32,
    pub h: u32,
    pub fps: u32,
    pub codec: Codec,
    pub folder: PathBuf,
    /// Atraso aplicado ao áudio no MP4 final (ms; negativo adianta).
    pub sync_ms: f32,
    /// Guardar também vídeo e áudio em arquivos separados.
    pub tracks: bool,
}

/// Contadores lidos pelo painel.
#[derive(Default)]
pub struct RecStats {
    pub written: AtomicU64,
    pub duplicated: AtomicU64,
    pub dropped: AtomicU64,
    pub audio_samples: AtomicU64,
    pub silence_samples: AtomicU64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Finish {
    Working(String),
    Done(PathBuf),
    Failed(String),
}

pub(crate) fn no_window(c: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

/// Hora local para o nome do arquivo ("2026-11-29_23h10").
pub fn stamp() -> String {
    let t = local_time();
    format!("{:04}-{:02}-{:02}_{:02}h{:02}m{:02}", t[0], t[1], t[2], t[3], t[4], t[5])
}

/// Hora local: ano, mês, dia, hora, minuto, segundo, milissegundo.
pub fn local_time() -> [u16; 7] {
    #[cfg(windows)]
    {
        #[repr(C)]
        #[derive(Default)]
        struct SystemTime {
            year: u16,
            month: u16,
            dow: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            ms: u16,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetLocalTime(t: *mut SystemTime);
        }
        let mut t = SystemTime::default();
        // SAFETY: a função só preenche a struct apontada
        unsafe { GetLocalTime(&mut t) };
        [t.year, t.month, t.day, t.hour, t.minute, t.second, t.ms]
    }
    #[cfg(not(windows))]
    {
        let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        [1970, 1, 1, (s / 3600 % 24) as u16, (s / 60 % 60) as u16, (s % 60) as u16, 0]
    }
}

pub fn default_folder() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    home.join("Videos").join(pulso_core::APP_NAME)
}

fn bitrate_mbps(w: u32, h: u32, fps: u32, codec: Codec) -> f32 {
    // o grão do Pulso comprime mal: taxa alta de propósito
    let px = (w * h) as f32 / (1920.0 * 1080.0);
    let base = 25.0 * px.powf(0.85) * (fps as f32 / 60.0).max(0.5);
    if codec == Codec::Hevc { base * 0.7 } else { base }
}

/// Codificador de vídeo, na ordem em que é tentado: placa NVIDIA, vídeo
/// integrado Intel (QuickSync), AMD (AMF) e, por último, o processador.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enc {
    Nvenc,
    Qsv,
    Amf,
    /// Codificador do próprio Windows (Media Foundation; existe no ffmpeg LGPL).
    Mf,
    Cpu,
}

impl Enc {
    const ORDER: [Enc; 5] = [Enc::Nvenc, Enc::Qsv, Enc::Amf, Enc::Mf, Enc::Cpu];

    fn label(self, codec: Codec) -> &'static str {
        let h = codec == Codec::Hevc;
        match self {
            Enc::Nvenc => if h { "HEVC (NVENC)" } else { "H.264 (NVENC)" },
            Enc::Qsv => if h { "HEVC (Intel QuickSync)" } else { "H.264 (Intel QuickSync)" },
            Enc::Amf => if h { "HEVC (AMD AMF)" } else { "H.264 (AMD AMF)" },
            Enc::Mf => if h { "HEVC (Windows)" } else { "H.264 (Windows)" },
            Enc::Cpu => if h { "HEVC (x265, processador)" } else { "H.264 (x264, processador)" },
        }
    }
}

fn encoder_args(o: &RecOptions, enc: Enc) -> Vec<String> {
    let br = bitrate_mbps(o.w, o.h, o.fps, o.codec);
    let s = |x: &str| x.to_string();
    let h = o.codec == Codec::Hevc;
    let rate = |a: &mut Vec<String>| a.extend([s("-b:v"), format!("{br:.0}M"), s("-maxrate"), format!("{:.0}M", br * 1.6), s("-bufsize"), format!("{:.0}M", br * 2.0)]);
    let mut a: Vec<String> = vec![];
    match enc {
        Enc::Nvenc => {
            a.extend([s("-c:v"), s(if h { "hevc_nvenc" } else { "h264_nvenc" })]);
            a.extend(["-preset", "p5", "-tune", "hq", "-rc", "vbr", "-spatial-aq", "1"].map(s));
            rate(&mut a);
            a.extend([s("-g"), (o.fps * 2).to_string(), s("-bf"), s("2")]);
        }
        Enc::Qsv => {
            a.extend([s("-c:v"), s(if h { "hevc_qsv" } else { "h264_qsv" })]);
            a.extend(["-preset", "medium"].map(s));
            rate(&mut a);
            a.extend([s("-g"), (o.fps * 2).to_string()]);
        }
        Enc::Amf => {
            a.extend([s("-c:v"), s(if h { "hevc_amf" } else { "h264_amf" })]);
            a.extend(["-quality", "balanced", "-rc", "vbr_peak"].map(s));
            rate(&mut a);
            a.extend([s("-g"), (o.fps * 2).to_string()]);
        }
        Enc::Mf => {
            a.extend([s("-c:v"), s(if h { "hevc_mf" } else { "h264_mf" })]);
            a.extend([s("-rate_control"), s("cbr"), s("-b:v"), format!("{br:.0}M")]);
            a.extend([s("-g"), (o.fps * 2).to_string()]);
        }
        Enc::Cpu => {
            a.extend([s("-c:v"), s(if h { "libx265" } else { "libx264" })]);
            a.extend(["-preset", "veryfast", "-crf", "20"].map(s));
        }
    }
    a.extend(["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv"].map(s));
    a
}

/// Codificadores que funcionaram de verdade nesta máquina (teste de
/// codificação, não só "existe no ffmpeg"). None = ainda não testado.
static WORKING: std::sync::Mutex<Option<Vec<Enc>>> = std::sync::Mutex::new(None);

pub fn working_encoders() -> Option<Vec<Enc>> {
    WORKING.lock().ok()?.clone()
}

/// Testa cada codificador codificando 30 quadros reais (preto) no tamanho e
/// fps da gravação, numa thread, fora do set. Guarda o resultado em
/// `encoders.json` (chave: placa de vídeo + versão + tamanho) e só refaz o
/// teste quando algo disso muda.
pub fn probe_in_background(gpu: String, w: u32, h: u32, fps: u32, codec: Codec) {
    let path = pulso_core::Params::config_path().parent().map(|d| d.join("encoders.json")).unwrap_or_default();
    let key = format!("{gpu}|{}|{w}x{h}@{fps}|{codec:?}", env!("CARGO_PKG_VERSION"));
    if let Ok(txt) = std::fs::read_to_string(&path) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) {
            if v["chave"].as_str() == Some(key.as_str()) {
                let ok: Vec<Enc> = v["ok"].as_array().map(|a| a.iter().filter_map(|x| Enc::ORDER.iter().copied().find(|e| format!("{e:?}") == x.as_str().unwrap_or(""))).collect()).unwrap_or_default();
                log::info!("codificadores testados antes: {ok:?}");
                *WORKING.lock().unwrap() = Some(ok);
                return;
            }
        }
    }
    std::thread::Builder::new()
        .name("noisqueta-encoders".into())
        .spawn(move || {
            // espera o app abrir e assentar antes de testar
            std::thread::sleep(Duration::from_secs(8));
            let Some(ff) = pulso_media::ffmpeg::ffmpeg_path() else { return };
            let o = RecOptions { w, h, fps, codec, folder: PathBuf::new(), sync_ms: 0.0, tracks: false };
            let mut ok = Vec::new();
            for enc in Enc::ORDER {
                let mut c = Command::new(&ff);
                no_window(&mut c);
                c.args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i"]);
                c.arg(format!("color=c=black:s={w}x{h}:r={fps}"));
                c.args(["-frames:v", "30", "-pix_fmt", "nv12"]);
                c.args(encoder_args(&o, enc));
                c.args(["-f", "null", "-"]);
                let t = Instant::now();
                let good = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
                log::info!("teste do codificador {}: {} ({:.1} s)", enc.label(codec), if good { "funciona" } else { "falhou" }, t.elapsed().as_secs_f32());
                if good {
                    ok.push(enc);
                }
            }
            let names: Vec<String> = ok.iter().map(|e| format!("{e:?}")).collect();
            let _ = std::fs::write(&path, serde_json::json!({ "chave": key, "ok": names }).to_string());
            *WORKING.lock().unwrap() = Some(ok);
        })
        .ok();
}

/// Espaço livre no disco da pasta (bytes), se der para saber.
pub fn free_space(dir: &Path) -> Option<u64> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        extern "system" {
            fn GetDiskFreeSpaceExW(dir: *const u16, avail: *mut u64, total: *mut u64, free: *mut u64) -> i32;
        }
        let mut d = dir.to_path_buf();
        while !d.exists() {
            d = d.parent()?.to_path_buf();
        }
        let w: Vec<u16> = d.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let (mut a, mut t, mut f) = (0u64, 0u64, 0u64);
        if unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut a, &mut t, &mut f) } != 0 {
            return Some(a);
        }
        None
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
        None
    }
}

fn spawn_ffmpeg(o: &RecOptions, enc: Enc, out: &Path, log: &Path) -> Result<Child> {
    let ff = pulso_media::ffmpeg::ffmpeg_path().ok_or_else(|| anyhow!("ffmpeg não encontrado (winget install Gyan.FFmpeg)"))?;
    let errlog = std::fs::File::create(log).context("criar log do ffmpeg")?;
    let mut c = Command::new(ff);
    no_window(&mut c);
    c.args(["-hide_banner", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "nv12", "-s"]);
    c.arg(format!("{}x{}", o.w, o.h)).args(["-framerate", &o.fps.to_string(), "-i", "-"]);
    c.args(encoder_args(o, enc));
    c.args(["-f", "matroska"]).arg(out);
    Ok(c.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::from(errlog)).spawn()?)
}

pub struct Recorder {
    pub opts: RecOptions,
    pub stats: Arc<RecStats>,
    pub base: PathBuf,
    pub encoder: &'static str,
    start: Instant,
    frame_tx: Option<SyncSender<(u64, Vec<u8>)>>,
    pool_rx: Receiver<Vec<u8>>,
    last_index: Option<u64>,
    video: Option<std::thread::JoinHandle<Result<()>>>,
    audio: Option<std::thread::JoinHandle<Result<()>>>,
    stop: Arc<AtomicBool>,
    tap: TapShared,
}

fn partial(base: &Path, ext: &str) -> PathBuf {
    PathBuf::from(format!("{}.parcial.{ext}", base.display()))
}

impl Recorder {
    pub fn start(opts: RecOptions, tap: TapShared) -> Result<Self> {
        // cada gravação na sua pasta: vídeo, faixas separadas, cortes e legenda juntos
        let name = format!("noisqueta-{}", stamp());
        let dir = opts.folder.join(&name);
        std::fs::create_dir_all(&dir).with_context(|| format!("criar {}", dir.display()))?;
        let base = dir.join(&name);
        let mkv = partial(&base, "mkv");
        let wav = partial(&base, "wav");
        let log = partial(&base, "log");
        let frame_size = (opts.w * opts.h * 3 / 2) as usize;

        // tenta os codificadores das placas; o que não existe faz o ffmpeg
        // morrer logo de cara, e passa para o próximo (por último, o processador)
        let force = std::env::var("NOISQUETA_ENCODER").ok();
        // só os que passaram no teste real (se o teste já rodou e algum passou)
        let tested = working_encoders().filter(|v| !v.is_empty());
        let mut chosen = None;
        for enc in Enc::ORDER {
            if force.as_deref().is_some_and(|f| !format!("{enc:?}").eq_ignore_ascii_case(f)) {
                continue;
            }
            if force.is_none() && tested.as_ref().is_some_and(|v| !v.contains(&enc)) {
                log::info!("{} pulado: falhou no teste desta máquina", enc.label(opts.codec));
                continue;
            }
            let mut child = spawn_ffmpeg(&opts, enc, &mkv, &log)?;
            if enc != Enc::Cpu || force.is_none() {
                std::thread::sleep(Duration::from_millis(300));
                if let Ok(Some(_)) = child.try_wait() {
                    log::warn!("{} indisponível; tentando o próximo", enc.label(opts.codec));
                    continue;
                }
            }
            chosen = Some((child, enc));
            break;
        }
        let (mut child, enc) = match chosen {
            Some(c) => c,
            None => (spawn_ffmpeg(&opts, Enc::Cpu, &mkv, &log)?, Enc::Cpu),
        };
        let encoder = enc.label(opts.codec);
        if enc == Enc::Cpu {
            log::warn!("gravando pelo processador (mais pesado; pode competir com o Rekordbox)");
        }
        let stdin = child.stdin.take().ok_or_else(|| anyhow!("ffmpeg sem stdin"))?;

        let stats = Arc::new(RecStats::default());
        let stop = Arc::new(AtomicBool::new(false));
        let (frame_tx, frame_rx) = sync_channel::<(u64, Vec<u8>)>(6);
        let (pool_tx, pool_rx) = sync_channel::<Vec<u8>>(10);
        for _ in 0..8 {
            let _ = pool_tx.try_send(Vec::with_capacity(frame_size));
        }
        let st = stats.clone();
        let video = std::thread::Builder::new()
            .name("pulso-rec-video".into())
            .spawn(move || video_writer(child, stdin, frame_rx, pool_tx, st))?;
        tap.set_on(true);
        let (st, sp, tp) = (stats.clone(), stop.clone(), tap.clone());
        let audio = std::thread::Builder::new().name("pulso-rec-audio".into()).spawn(move || audio_writer(&wav, tp, sp, st))?;
        log::info!("gravando {}×{} {} fps em {} ({encoder})", opts.w, opts.h, opts.fps, base.display());
        Ok(Self {
            opts,
            stats,
            base,
            encoder,
            start: Instant::now(),
            frame_tx: Some(frame_tx),
            pool_rx,
            last_index: None,
            video: Some(video),
            audio: Some(audio),
            stop,
            tap,
        })
    }

    pub fn elapsed(&self) -> Duration {
        self.start.elapsed()
    }

    /// Índice do quadro a capturar agora (ou `None` se o deste instante já foi).
    pub fn want_frame(&mut self) -> Option<u64> {
        let idx = (self.start.elapsed().as_secs_f64() * self.opts.fps as f64) as u64;
        if self.last_index.is_some_and(|l| idx <= l) {
            return None;
        }
        self.last_index = Some(idx);
        Some(idx)
    }

    /// Entrega um quadro NV12 lido da GPU. Nunca bloqueia: fila cheia = descarte
    /// (a thread de vídeo repete o anterior para manter o tempo).
    pub fn submit(&mut self, index: u64, nv12: &[u8]) {
        let Some(tx) = &self.frame_tx else { return };
        let mut buf = self.pool_rx.try_recv().unwrap_or_default();
        buf.clear();
        buf.extend_from_slice(nv12);
        match tx.try_send((index, buf)) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {
                self.stats.dropped.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// Tamanho atual dos arquivos parciais (bytes).
    pub fn size(&self) -> u64 {
        ["mkv", "wav"].iter().filter_map(|e| std::fs::metadata(partial(&self.base, e)).ok()).map(|m| m.len()).sum()
    }

    /// Para e finaliza o MP4 numa thread; o estado vai para `finish`.
    pub fn stop(mut self, finish: Arc<Mutex<Finish>>, clips: Option<(Vec<crate::clips::Event>, crate::clips::ClipOpts)>) {
        let total = self.elapsed().as_secs_f32();
        self.tap.set_on(false);
        self.stop.store(true, Ordering::Relaxed);
        self.frame_tx = None; // fecha o canal: a thread de vídeo termina e fecha o ffmpeg
        let (video, audio) = (self.video.take(), self.audio.take());
        let base = self.base.clone();
        let (sync, tracks) = (self.opts.sync_ms, self.opts.tracks);
        if let Ok(mut f) = finish.lock() {
            *f = Finish::Working("Fechando o vídeo…".into());
        }
        std::thread::spawn(move || {
            let mut errs = vec![];
            if let Some(Err(e)) = video.map(|h| h.join().unwrap_or_else(|_| Err(anyhow!("thread de vídeo caiu")))) {
                errs.push(format!("vídeo: {e:#}"));
            }
            if let Some(Err(e)) = audio.map(|h| h.join().unwrap_or_else(|_| Err(anyhow!("thread de áudio caiu")))) {
                errs.push(format!("áudio: {e:#}"));
            }
            if let Ok(mut f) = finish.lock() {
                *f = Finish::Working("Gerando o MP4…".into());
            }
            let r = finalize(&base, sync, tracks);
            if let (Ok(mp4), Some((events, opts))) = (&r, &clips) {
                if let Ok(mut f) = finish.lock() {
                    *f = Finish::Working("Gerando os cortes 9:16…".into());
                }
                match crate::clips::make(mp4, events, total, opts) {
                    Ok(v) => log::info!("cortes curtos: {} arquivo(s)", v.len()),
                    Err(e) => errs.push(format!("cortes: {e:#}")),
                }
            }
            if let Ok(mut f) = finish.lock() {
                *f = match r {
                    Ok(p) if errs.is_empty() => Finish::Done(p),
                    Ok(p) => Finish::Failed(format!("{} (o MP4 saiu em {})", errs.join("; "), p.display())),
                    Err(e) => Finish::Failed(format!("{e:#}{}", if errs.is_empty() { String::new() } else { format!(" · {}", errs.join("; ")) })),
                };
            }
        });
    }
}

fn video_writer(mut child: Child, mut stdin: ChildStdin, rx: Receiver<(u64, Vec<u8>)>, pool: SyncSender<Vec<u8>>, st: Arc<RecStats>) -> Result<()> {
    let mut next: u64 = 0; // próximo índice que o ffmpeg espera
    let mut last: Option<Vec<u8>> = None;
    let mut result = Ok(());
    while let Ok((idx, buf)) = rx.recv() {
        if idx < next {
            let _ = pool.try_send(buf); // atrasado: já preenchido com repetição
            continue;
        }
        // buraco (saída ao vivo engasgou ou quadro descartado): repete o anterior
        if let Some(prev) = &last {
            while next < idx {
                if let Err(e) = stdin.write_all(prev) {
                    result = Err(anyhow!("escrever no ffmpeg: {e}"));
                    break;
                }
                st.duplicated.fetch_add(1, Ordering::Relaxed);
                next += 1;
            }
        }
        next = idx;
        if let Err(e) = stdin.write_all(&buf) {
            result = Err(anyhow!("escrever no ffmpeg: {e} (veja o .parcial.log)"));
            break;
        }
        st.written.fetch_add(1, Ordering::Relaxed);
        next += 1;
        if let Some(old) = last.replace(buf) {
            let _ = pool.try_send(old);
        }
    }
    drop(stdin); // fim do vídeo: o ffmpeg fecha o MKV
    let status = child.wait().context("esperar o ffmpeg")?;
    if result.is_ok() && !status.success() {
        result = Err(anyhow!("ffmpeg terminou com erro ({status}); veja o .parcial.log"));
    }
    result
}

/// WAV PCM 16 bits estéreo com o cabeçalho reescrito a cada segundo.
struct Wav {
    f: std::fs::File,
    data_bytes: u32,
    sr: u32,
}

impl Wav {
    fn create(path: &Path, sr: u32) -> Result<Self> {
        let mut w = Self { f: std::fs::File::create(path)?, data_bytes: 0, sr };
        w.header()?;
        Ok(w)
    }
    fn header(&mut self) -> Result<()> {
        let (ch, bits) = (2u16, 16u16);
        let block = ch * bits / 8;
        let mut h = Vec::with_capacity(44);
        h.extend_from_slice(b"RIFF");
        h.extend_from_slice(&(36 + self.data_bytes).to_le_bytes());
        h.extend_from_slice(b"WAVEfmt ");
        h.extend_from_slice(&16u32.to_le_bytes());
        h.extend_from_slice(&1u16.to_le_bytes());
        h.extend_from_slice(&ch.to_le_bytes());
        h.extend_from_slice(&self.sr.to_le_bytes());
        h.extend_from_slice(&(self.sr * block as u32).to_le_bytes());
        h.extend_from_slice(&block.to_le_bytes());
        h.extend_from_slice(&bits.to_le_bytes());
        h.extend_from_slice(b"data");
        h.extend_from_slice(&self.data_bytes.to_le_bytes());
        let pos = self.f.stream_position()?;
        self.f.seek(SeekFrom::Start(0))?;
        self.f.write_all(&h)?;
        self.f.seek(SeekFrom::Start(pos.max(44)))?;
        Ok(())
    }
    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.f.write_all(bytes)?;
        self.data_bytes = self.data_bytes.saturating_add(bytes.len() as u32);
        Ok(())
    }
}

fn audio_writer(path: &Path, tap: TapShared, stop: Arc<AtomicBool>, st: Arc<RecStats>) -> Result<()> {
    let mut buf: Vec<f32> = Vec::with_capacity(48000 * 2);
    // descarta o que já estava na fila: o áudio começa junto com o vídeo
    buf.clear();
    let first_sr = tap.read(&mut buf);
    buf.clear();
    let sr = first_sr.unwrap_or(48000);
    let mut wav = Wav::create(path, sr)?;
    let t0 = Instant::now();
    let mut frames: u64 = 0; // amostras estéreo gravadas
    let mut bytes: Vec<u8> = Vec::with_capacity(48000 * 4);
    let mut last_hdr = Instant::now();
    loop {
        let stopping = stop.load(Ordering::Relaxed);
        buf.clear();
        let cur_sr = tap.read(&mut buf);
        bytes.clear();
        if cur_sr == Some(sr) {
            for s in &buf {
                bytes.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
            }
            frames += (buf.len() / 2) as u64;
            st.audio_samples.fetch_add((buf.len() / 2) as u64, Ordering::Relaxed);
        }
        // saída parada (loopback não manda pacotes), demonstração ou troca de
        // dispositivo: completa com silêncio para o áudio não atrasar em relação ao vídeo
        let expected = (t0.elapsed().as_secs_f64() * sr as f64) as u64;
        let slack = (sr / 10) as u64; // 100 ms de tolerância (o Windows entrega em blocos)
        if expected > frames + slack {
            let fill = expected - frames - slack / 5;
            bytes.resize(bytes.len() + fill as usize * 4, 0);
            frames += fill;
            st.silence_samples.fetch_add(fill, Ordering::Relaxed);
        }
        if !bytes.is_empty() {
            wav.write(&bytes)?;
        }
        if last_hdr.elapsed() >= Duration::from_secs(1) {
            wav.header()?;
            last_hdr = Instant::now();
        }
        if stopping {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    wav.header()?;
    wav.f.flush()?;
    Ok(())
}

/// Junta `.parcial.mkv` + `.parcial.wav` num `.mp4` e apaga os parciais. Com
/// `tracks`, guarda também as faixas separadas para ajustar a sincronia num
/// editor: `<nome> - video.mp4` (só imagem) e `<nome> - audio.wav` (o áudio
/// original, sem compressão e sem o ajuste de sincronia).
pub fn finalize(base: &Path, sync_ms: f32, tracks: bool) -> Result<PathBuf> {
    let ff = pulso_media::ffmpeg::ffmpeg_path().ok_or_else(|| anyhow!("ffmpeg não encontrado"))?;
    let (mkv, wav, log) = (partial(base, "mkv"), partial(base, "wav"), partial(base, "log"));
    let mp4 = PathBuf::from(format!("{}.mp4", base.display()));
    if !mkv.exists() {
        return Err(anyhow!("vídeo parcial não encontrado: {}", mkv.display()));
    }
    let has_wav = std::fs::metadata(&wav).map(|m| m.len() > 44).unwrap_or(false);
    let mut c = Command::new(ff);
    no_window(&mut c);
    c.args(["-hide_banner", "-loglevel", "error", "-y", "-i"]).arg(&mkv);
    if has_wav {
        c.args(["-itsoffset", &format!("{:.3}", sync_ms / 1000.0), "-i"]).arg(&wav);
        c.args(["-map", "0:v:0", "-map", "1:a:0", "-c:v", "copy", "-c:a", "aac", "-b:a", "320k"]);
    } else {
        c.args(["-map", "0:v:0", "-c:v", "copy"]);
    }
    c.args(["-movflags", "+faststart"]).arg(&mp4);
    let out = c.stdin(Stdio::null()).output().context("rodar ffmpeg")?;
    if !out.status.success() {
        return Err(anyhow!("não consegui gerar o MP4: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    if tracks {
        let vid = PathBuf::from(format!("{} - video.mp4", base.display()));
        let mut c = Command::new(pulso_media::ffmpeg::ffmpeg_path().ok_or_else(|| anyhow!("ffmpeg não encontrado"))?);
        no_window(&mut c);
        c.args(["-hide_banner", "-loglevel", "error", "-y", "-i"]).arg(&mkv);
        c.args(["-map", "0:v:0", "-c:v", "copy", "-movflags", "+faststart"]).arg(&vid);
        let out = c.stdin(Stdio::null()).output().context("rodar ffmpeg")?;
        if !out.status.success() {
            return Err(anyhow!("não consegui gerar a faixa de vídeo: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        if has_wav {
            std::fs::rename(&wav, format!("{} - audio.wav", base.display())).context("guardar a faixa de áudio")?;
        }
    }
    for p in [&mkv, &wav, &log] {
        let _ = std::fs::remove_file(p);
    }
    Ok(mp4)
}

/// Gravações interrompidas (o app caiu antes de gerar o MP4), na pasta e nas
/// subpastas de cada gravação.
pub fn find_partials(folder: &Path) -> Vec<PathBuf> {
    let scan = |dir: &Path| -> Vec<PathBuf> {
        let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
        rd.flatten()
            .filter_map(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                n.strip_suffix(".parcial.mkv").map(|b| dir.join(b))
            })
            .collect()
    };
    let mut v = scan(folder);
    if let Ok(rd) = std::fs::read_dir(folder) {
        for e in rd.flatten().filter(|e| e.path().is_dir()) {
            v.extend(scan(&e.path()));
        }
    }
    v.sort();
    v
}

/// Uso do processador do sistema (%), medido entre duas chamadas.
pub struct CpuMeter {
    last: Option<(u64, u64)>,
}

impl CpuMeter {
    pub fn new() -> Self {
        Self { last: None }
    }
    pub fn sample(&mut self) -> Option<f32> {
        #[cfg(windows)]
        {
            #[link(name = "kernel32")]
            extern "system" {
                fn GetSystemTimes(idle: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
            }
            let (mut i, mut k, mut u) = (0u64, 0u64, 0u64);
            // SAFETY: três FILETIME (u64) preenchidos pela função
            if unsafe { GetSystemTimes(&mut i, &mut k, &mut u) } == 0 {
                return None;
            }
            let busy_total = (k + u, i); // kernel inclui o tempo ocioso
            let r = self.last.map(|(t0, i0)| {
                let (dt, di) = (busy_total.0.saturating_sub(t0), busy_total.1.saturating_sub(i0));
                if dt == 0 { 0.0 } else { (1.0 - di as f32 / dt as f32) * 100.0 }
            });
            self.last = Some(busy_total);
            r
        }
        #[cfg(not(windows))]
        None
    }
}

/// Uso da GPU e do encoder da NVIDIA (%), via nvidia-smi. Lento (~100 ms): chamar fora do quadro.
pub fn nvidia_usage() -> Option<(f32, f32)> {
    let mut c = Command::new("nvidia-smi");
    no_window(&mut c);
    let out = c.args(["--query-gpu=utilization.gpu,utilization.encoder", "--format=csv,noheader,nounits"]).output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    let mut it = s.lines().next()?.split(',').map(|x| x.trim().parse::<f32>().ok());
    Some((it.next()??, it.next()??))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taxa_de_bits_sobe_com_a_resolucao() {
        let a = bitrate_mbps(1280, 720, 60, Codec::H264);
        let b = bitrate_mbps(1920, 1080, 60, Codec::H264);
        let c = bitrate_mbps(3840, 2160, 60, Codec::H264);
        assert!(a < b && b < c, "{a} {b} {c}");
        assert!((b - 25.0).abs() < 0.1);
        assert!(bitrate_mbps(1920, 1080, 60, Codec::Hevc) < b);
    }

    #[test]
    fn nome_com_data() {
        let s = stamp();
        assert!(s.len() >= 10 && s.contains('_'), "{s}");
    }
}
