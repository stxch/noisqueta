//! ffmpeg como subprocesso: localizar o executável, sondar vídeos, listar câmeras
//! e ler quadros RGBA crus de um pipe numa thread própria.
//!
//! Os buffers dos quadros circulam entre a thread de leitura e o app (pool):
//! nenhum quadro aloca memória depois dos primeiros.

use anyhow::{anyhow, Context, Result};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TryRecvError};

#[cfg(windows)]
fn no_window(c: &mut Command) -> &mut Command {
    // sem isto, cada ffmpeg abre uma janela de console por cima do app
    use std::os::windows::process::CommandExt;
    c.creation_flags(0x0800_0000) // CREATE_NO_WINDOW
}
#[cfg(not(windows))]
fn no_window(c: &mut Command) -> &mut Command {
    c
}

fn find_tool(name: &str) -> Option<PathBuf> {
    let exe = format!("{name}.exe");
    if let Some(p) = std::env::var_os(format!("PULSO_{}", name.to_uppercase())) {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
    }
    // ao lado do pulso.exe
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        let p = dir.join(&exe);
        if p.is_file() {
            return Some(p);
        }
    }
    // PATH
    if let Some(path) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&path) {
            let p = d.join(&exe);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    // instalação pelo winget (Gyan.FFmpeg), que nem sempre entra no PATH do app
    let pk = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Microsoft").join("WinGet").join("Packages");
    for e in std::fs::read_dir(pk).ok()?.flatten() {
        if !e.file_name().to_string_lossy().contains("FFmpeg") {
            continue;
        }
        for sub in std::fs::read_dir(e.path()).ok()?.flatten() {
            let p = sub.path().join("bin").join(&exe);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

pub fn ffmpeg_path() -> Option<PathBuf> {
    find_tool("ffmpeg")
}
pub fn ffprobe_path() -> Option<PathBuf> {
    find_tool("ffprobe")
}

fn cmd(p: &Path) -> Command {
    let mut c = Command::new(p);
    no_window(&mut c);
    c
}

/// Largura, altura e quadros por segundo do primeiro stream de vídeo.
pub fn probe(path: &Path) -> Result<(u32, u32, f64)> {
    let fp = ffprobe_path().ok_or_else(|| anyhow!("ffprobe não encontrado"))?;
    let out = cmd(&fp)
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height,avg_frame_rate,r_frame_rate", "-of", "csv=p=0"])
        .arg(path)
        .stdin(Stdio::null())
        .output()
        .context("rodar ffprobe")?;
    let s = String::from_utf8_lossy(&out.stdout);
    let line = s.lines().next().ok_or_else(|| anyhow!("sem stream de vídeo"))?;
    let f: Vec<&str> = line.split(',').collect();
    if f.len() < 3 {
        return Err(anyhow!("resposta estranha do ffprobe: {line}"));
    }
    let w: u32 = f[0].trim().parse()?;
    let h: u32 = f[1].trim().parse()?;
    let rate = |r: &str| -> Option<f64> {
        let (a, b) = r.trim().split_once('/')?;
        let (a, b): (f64, f64) = (a.parse().ok()?, b.parse().ok()?);
        (b > 0.0 && a > 0.0).then_some(a / b)
    };
    let fps = f.get(2).and_then(|r| rate(r)).or_else(|| f.get(3).and_then(|r| rate(r))).unwrap_or(30.0).clamp(1.0, 240.0);
    Ok((w, h, fps))
}

/// Câmeras do DirectShow (Windows).
pub fn list_cameras() -> Vec<String> {
    let Some(ff) = ffmpeg_path() else { return vec![] };
    let Ok(out) = cmd(&ff).args(["-hide_banner", "-list_devices", "true", "-f", "dshow", "-i", "dummy"]).stdin(Stdio::null()).output() else {
        return vec![];
    };
    let s = String::from_utf8_lossy(&out.stderr);
    s.lines()
        .filter(|l| l.contains("(video)"))
        .filter_map(|l| {
            let a = l.find('"')?;
            let b = l[a + 1..].find('"')?;
            Some(l[a + 1..a + 1 + b].to_string())
        })
        .collect()
}

/// Tamanho de saída: no máximo 1920 de largura (subir 4K por quadro não vale a pena),
/// dimensões pares.
pub fn fit(w: u32, h: u32, max_w: u32) -> (u32, u32) {
    let (w2, h2) = if w > max_w { (max_w, (h as f64 * max_w as f64 / w as f64).round() as u32) } else { (w, h) };
    ((w2 / 2 * 2).max(2), (h2 / 2 * 2).max(2))
}

/// Um processo do ffmpeg mandando quadros RGBA por um pipe.
pub struct Stream {
    child: Child,
    rx: Receiver<Vec<u8>>,
    pool_tx: SyncSender<Vec<u8>>,
    pub w: u32,
    pub h: u32,
    pub fps: f64,
    /// Quadro atual (o último recebido).
    pub cur: Vec<u8>,
    pub frames: u64,
    pub ended: bool,
    /// Quadros em NV12 (Y w×h + UV intercalado w×h/2), não RGBA.
    pub nv12: bool,
}

pub enum Input<'a> {
    /// Arquivo de vídeo, em loop.
    File(&'a Path),
    /// Câmera do DirectShow.
    Camera(&'a str),
}

impl Stream {
    /// `live`: câmera (descarta quadros velhos); arquivo segura a decodificação
    /// até o app consumir (o ritmo é do app, que acelera com o grave).
    pub fn open(input: Input, w: u32, h: u32, fps: f64) -> Result<Self> {
        Self::open_fmt(input, w, h, fps, false)
    }

    /// Câmera em NV12 (a GPU converte a cor): sem a conversão para RGBA no
    /// processador e 62% menos bytes por quadro. `fps` > 0 limita os quadros.
    pub fn open_camera_nv12(name: &str, w: u32, h: u32, fps: f64) -> Result<Self> {
        Self::open_fmt(Input::Camera(name), w, h, fps, true)
    }

    fn open_fmt(input: Input, w: u32, h: u32, fps: f64, nv12: bool) -> Result<Self> {
        let (w, h) = ((w / 2 * 2).max(2), (h / 2 * 2).max(2));
        let ff = ffmpeg_path().ok_or_else(|| anyhow!("ffmpeg não encontrado (instale com: winget install Gyan.FFmpeg)"))?;
        let mut c = cmd(&ff);
        c.args(["-hide_banner", "-loglevel", "error", "-nostdin"]);
        let live = matches!(input, Input::Camera(_));
        match input {
            Input::File(p) => {
                c.args(["-hwaccel", "auto", "-stream_loop", "-1", "-i"]).arg(p);
            }
            Input::Camera(name) => {
                // baixa latência: sem buffer de entrada nem análise inicial; o
                // leitor já descarta quadros velhos, então não precisa de fila grande
                c.args([
                    "-f", "dshow", "-fflags", "nobuffer", "-flags", "low_delay", "-probesize", "32", "-analyzeduration", "0",
                    "-rtbufsize", "8M", "-video_size", "1280x720", "-i",
                ])
                .arg(format!("video={name}"));
            }
        }
        let vf = if nv12 && fps > 0.0 { format!("fps={fps},scale={w}:{h}:flags=bilinear") } else { format!("scale={w}:{h}:flags=bilinear") };
        c.args(["-an", "-sn", "-vf", &vf, "-pix_fmt", if nv12 { "nv12" } else { "rgba" }, "-f", "rawvideo", "-"]);
        let mut child = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().context("abrir ffmpeg")?;
        let mut stdout = child.stdout.take().ok_or_else(|| anyhow!("sem stdout"))?;
        let size = if nv12 { (w * h * 3 / 2) as usize } else { (w * h * 4) as usize };
        let (tx, rx) = sync_channel::<Vec<u8>>(2);
        let (pool_tx, pool_rx) = sync_channel::<Vec<u8>>(4);
        for _ in 0..3 {
            let _ = pool_tx.try_send(vec![0u8; size]);
        }
        std::thread::Builder::new()
            .name("pulso-ffmpeg".into())
            .spawn(move || {
                let mut spare: Option<Vec<u8>> = None;
                loop {
                    let mut buf = match spare.take() {
                        Some(b) => b,
                        None => match pool_rx.recv() {
                            Ok(b) => b,
                            Err(_) => return,
                        },
                    };
                    buf.resize(size, 0);
                    if stdout.read_exact(&mut buf).is_err() {
                        return; // fim do arquivo ou processo encerrado
                    }
                    if live {
                        // câmera: se o app ainda não pegou o anterior, este quadro
                        // é descartado e o mesmo buffer recebe o próximo
                        match tx.try_send(buf) {
                            Ok(()) => {}
                            Err(std::sync::mpsc::TrySendError::Full(b)) => spare = Some(b),
                            Err(std::sync::mpsc::TrySendError::Disconnected(_)) => return,
                        }
                    } else if tx.send(buf).is_err() {
                        return;
                    }
                }
            })?;
        Ok(Self { child, rx, pool_tx, w, h, fps, cur: vec![0u8; size], frames: 0, ended: false, nv12 })
    }

    /// Pega o próximo quadro, se houver. Devolve `true` se `cur` mudou.
    pub fn next(&mut self) -> bool {
        match self.rx.try_recv() {
            Ok(mut b) => {
                std::mem::swap(&mut self.cur, &mut b);
                let _ = self.pool_tx.try_send(b);
                self.frames += 1;
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.ended = true;
                false
            }
        }
    }

    /// Fica só com o quadro mais recente (câmera).
    pub fn latest(&mut self) -> bool {
        let mut got = false;
        while self.next() {
            got = true;
        }
        got
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Lê um quadro só (miniatura de vídeo), já cortado no formato do quadro.
pub fn grab_thumb(path: &Path, tw: u32, th: u32) -> Result<Vec<u8>> {
    let ff = ffmpeg_path().ok_or_else(|| anyhow!("ffmpeg não encontrado"))?;
    let out = cmd(&ff)
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-ss", "1", "-i"])
        .arg(path)
        .args([
            "-frames:v",
            "1",
            "-vf",
            &format!("scale={tw}:{th}:force_original_aspect_ratio=increase,crop={tw}:{th}"),
            "-pix_fmt",
            "rgba",
            "-f",
            "rawvideo",
            "-",
        ])
        .stdin(Stdio::null())
        .output()?;
    if out.stdout.len() < (tw * th * 4) as usize {
        return Err(anyhow!("miniatura vazia"));
    }
    Ok(out.stdout)
}
