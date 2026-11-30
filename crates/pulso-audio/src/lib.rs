//! Captura e análise de áudio do Pulso.
//!
//! Uma thread dedicada é dona do stream do cpal (WASAPI no Windows) e da
//! análise. O callback do cpal só faz downmix para mono e empurra numa fila sem
//! lock (`rtrb`). A thread de análise consome a fila, roda o espectro a cada 256
//! amostras e publica um `Signals` num triple buffer, lido pelo render a cada
//! quadro. Nada aloca no caminho quente.

pub mod analyzer;
pub mod drop;

use analyzer::{demo_raw, Dsp, Spectrum, HOP};
use anyhow::{anyhow, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use pulso_core::Signals;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceKind {
    /// Saída capturada por WASAPI loopback (o que está tocando nela).
    Loopback,
    /// Entrada comum (mic, VB-Cable "CABLE Output"…).
    Input,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DeviceInfo {
    pub name: String,
    pub kind: DeviceKind,
    pub is_default: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Demo,
    Device { kind: DeviceKind, name: String },
}

/// Lista saídas (para loopback) e entradas.
pub fn list_devices() -> Vec<DeviceInfo> {
    let host = cpal::default_host();
    let mut v = Vec::new();
    let def_out = host.default_output_device().and_then(|d| d.name().ok());
    let def_in = host.default_input_device().and_then(|d| d.name().ok());
    if let Ok(devs) = host.output_devices() {
        for d in devs {
            if let Ok(name) = d.name() {
                let is_default = def_out.as_deref() == Some(name.as_str());
                v.push(DeviceInfo { name, kind: DeviceKind::Loopback, is_default });
            }
        }
    }
    if let Ok(devs) = host.input_devices() {
        for d in devs {
            if let Ok(name) = d.name() {
                let is_default = def_in.as_deref() == Some(name.as_str());
                v.push(DeviceInfo { name, kind: DeviceKind::Input, is_default });
            }
        }
    }
    v
}

/// Estado legível pela interface (atualizado raramente, fora do caminho quente).
#[derive(Clone, Debug, Default)]
pub struct AudioStatus {
    pub label: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub error: Option<String>,
    /// Segundos desde o último pacote vindo do dispositivo.
    pub silent_for: f32,
}

enum Cmd {
    SetSource(Source),
    Quit,
}

pub struct AudioEngine {
    tx: mpsc::Sender<Cmd>,
    signals: triple_buffer::Output<Signals>,
    sens: Arc<[AtomicU32; 3]>,
    status: Arc<Mutex<AudioStatus>>,
    tap: TapShared,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl AudioEngine {
    pub fn start(source: Source) -> Self {
        let (tx, rx) = mpsc::channel();
        let (input, output) = triple_buffer::triple_buffer(&Signals::default());
        let sens = Arc::new([AtomicU32::new(1f32.to_bits()), AtomicU32::new(1f32.to_bits()), AtomicU32::new(1f32.to_bits())]);
        let status = Arc::new(Mutex::new(AudioStatus::default()));
        let (s2, st2) = (sens.clone(), status.clone());
        let tap = TapShared::default();
        let tap2 = tap.clone();
        let thread = std::thread::Builder::new()
            .name("pulso-audio".into())
            .spawn(move || worker(rx, input, s2, st2, source, tap2))
            .expect("thread de áudio");
        Self { tx, signals: output, sens, status, tap, thread: Some(thread) }
    }

    pub fn set_source(&self, s: Source) {
        let _ = self.tx.send(Cmd::SetSource(s));
    }

    /// Sensibilidade por banda (sliders sB, sM, sH).
    pub fn set_sens(&self, s: [f32; 3]) {
        for i in 0..3 {
            self.sens[i].store(s[i].to_bits(), Ordering::Relaxed);
        }
    }

    /// Sinais mais recentes (sem lock).
    pub fn signals(&mut self) -> Signals {
        *self.signals.read()
    }

    /// Cópia estéreo do áudio para a gravação.
    pub fn tap(&self) -> TapShared {
        self.tap.clone()
    }

    pub fn status(&self) -> AudioStatus {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        let _ = self.tx.send(Cmd::Quit);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Cópia estéreo do áudio capturado, para a gravação do set.
#[derive(Clone)]
pub struct TapShared {
    /// Ponta de leitura da fila e taxa de amostragem do dispositivo atual.
    slot: Arc<Mutex<Option<(rtrb::Consumer<f32>, u32)>>>,
    /// O callback só copia enquanto está ligado.
    on: Arc<std::sync::atomic::AtomicBool>,
}

impl Default for TapShared {
    fn default() -> Self {
        Self { slot: Arc::new(Mutex::new(None)), on: Arc::new(std::sync::atomic::AtomicBool::new(false)) }
    }
}

impl TapShared {
    pub fn set_on(&self, on: bool) {
        self.on.store(on, Ordering::Relaxed);
    }

    /// Copia o que chegou (estéreo intercalado) para `out`. Devolve a taxa de
    /// amostragem, ou `None` se não há dispositivo (demonstração).
    pub fn read(&self, out: &mut Vec<f32>) -> Option<u32> {
        let mut g = self.slot.lock().ok()?;
        let (cons, sr) = g.as_mut()?;
        let n = cons.slots();
        if n > 0 {
            if let Ok(rc) = cons.read_chunk(n) {
                let (a, b) = rc.as_slices();
                out.extend_from_slice(a);
                out.extend_from_slice(b);
                rc.commit_all();
            }
        }
        Some(*sr)
    }
}

struct Live {
    _stream: cpal::Stream,
    cons: rtrb::Consumer<f32>,
    sr: u32,
    failed: Arc<Mutex<Option<String>>>,
}

fn find_device(kind: DeviceKind, name: &str) -> Result<cpal::Device> {
    let host = cpal::default_host();
    let mut devs: Box<dyn Iterator<Item = cpal::Device>> = match kind {
        DeviceKind::Loopback => Box::new(host.output_devices()?),
        DeviceKind::Input => Box::new(host.input_devices()?),
    };
    devs.find(|d| d.name().map(|n| n == name).unwrap_or(false))
        .ok_or_else(|| anyhow!("dispositivo não encontrado: {name}"))
}

fn open(kind: DeviceKind, name: &str, tap: &TapShared) -> Result<(Live, u16)> {
    let dev = find_device(kind, name)?;
    // no loopback o formato é o do mix da saída
    let cfg = match kind {
        DeviceKind::Loopback => dev.default_output_config(),
        DeviceKind::Input => dev.default_input_config(),
    }
    .context("formato do dispositivo")?;
    let sr = cfg.sample_rate().0;
    let ch = cfg.channels() as usize;
    let (mut prod, cons) = rtrb::RingBuffer::<f32>::new(sr as usize); // 1 s de folga
    // cópia estéreo para a gravação (2 s de folga), só enquanto `tap.on`; a
    // ponta de leitura fica no slot compartilhado, trocada a cada dispositivo novo
    let (mut tprod, tcons) = rtrb::RingBuffer::<f32>::new(sr as usize * 4);
    if let Ok(mut s) = tap.slot.lock() {
        *s = Some((tcons, sr));
    }
    let tap_on = tap.on.clone();
    let failed = Arc::new(Mutex::new(None));
    let f2 = failed.clone();
    let err = move |e: cpal::StreamError| {
        log::warn!("stream de áudio: {e}");
        if let Ok(mut f) = f2.lock() {
            *f = Some(e.to_string());
        }
    };
    let sc: cpal::StreamConfig = cfg.config();
    macro_rules! build {
        ($t:ty, $conv:expr) => {
            dev.build_input_stream(
                &sc,
                move |data: &[$t], _: &cpal::InputCallbackInfo| {
                    let k = 1.0 / ch as f32;
                    let rec = tap_on.load(Ordering::Relaxed);
                    for fr in data.chunks_exact(ch) {
                        let mut s = 0.0f32;
                        for &x in fr {
                            s += $conv(x);
                        }
                        let _ = prod.push(s * k); // fila cheia = descarta (análise travada)
                        if rec {
                            let l = $conv(fr[0]);
                            let r = if ch > 1 { $conv(fr[1]) } else { l };
                            let _ = tprod.push(l);
                            let _ = tprod.push(r);
                        }
                    }
                },
                err,
                None,
            )
        };
    }
    let stream = match cfg.sample_format() {
        cpal::SampleFormat::F32 => build!(f32, |x: f32| x),
        cpal::SampleFormat::I16 => build!(i16, |x: i16| x as f32 / 32768.0),
        cpal::SampleFormat::I32 => build!(i32, |x: i32| x as f32 / 2147483648.0),
        cpal::SampleFormat::U16 => build!(u16, |x: u16| (x as f32 - 32768.0) / 32768.0),
        f => return Err(anyhow!("formato de amostra não suportado: {f:?}")),
    }
    .context("abrir stream")?;
    stream.play().context("iniciar stream")?;
    Ok((Live { _stream: stream, cons, sr, failed }, cfg.channels()))
}

fn set_status(st: &Mutex<AudioStatus>, f: impl FnOnce(&mut AudioStatus)) {
    if let Ok(mut s) = st.lock() {
        f(&mut s);
    }
}

fn worker(
    rx: mpsc::Receiver<Cmd>,
    mut out: triple_buffer::Input<Signals>,
    sens: Arc<[AtomicU32; 3]>,
    status: Arc<Mutex<AudioStatus>>,
    first: Source,
    tap: TapShared,
) {
    let mut source = first;
    let mut live: Option<Live> = None;
    let mut spec = Spectrum::new(48000.0);
    let mut dsp = Dsp::default();
    let mut rng = 0x9e3779b97f4a7c15u64;
    let mut retry_at: Option<Instant> = None;
    let t0 = Instant::now();
    let mut clock = 0.0f64; // relógio da análise em segundos
    let mut last_packet = Instant::now();
    let mut last_real = Instant::now();
    let mut chunk = [0f32; 1024];
    let mut demo_last = Instant::now();
    let mut reopen = true;

    loop {
        // comandos
        while let Ok(c) = rx.try_recv() {
            match c {
                Cmd::Quit => return,
                Cmd::SetSource(s) => {
                    source = s;
                    reopen = true;
                }
            }
        }
        let sv = [0, 1, 2].map(|i| f32::from_bits(sens[i].load(Ordering::Relaxed)));

        if reopen || retry_at.is_some_and(|t| Instant::now() >= t) {
            reopen = false;
            retry_at = None;
            live = None;
            // sem dispositivo, a gravação passa a escrever silêncio
            if let Ok(mut s) = tap.slot.lock() {
                *s = None;
            }
            match &source {
                Source::Demo => {
                    set_status(&status, |s| {
                        *s = AudioStatus { label: "demonstração (batida simulada a 126 BPM)".into(), ..Default::default() }
                    });
                    demo_last = Instant::now();
                }
                Source::Device { kind, name } => match open(*kind, name, &tap) {
                    Ok((l, ch)) => {
                        if (l.sr as f32 - spec.sample_rate).abs() > 0.5 {
                            spec = Spectrum::new(l.sr as f32);
                        }
                        let label = match kind {
                            DeviceKind::Loopback => format!("{name} (loopback)"),
                            DeviceKind::Input => name.clone(),
                        };
                        set_status(&status, |s| {
                            *s = AudioStatus { label, sample_rate: l.sr, channels: ch, ..Default::default() }
                        });
                        last_packet = Instant::now();
                        live = Some(l);
                    }
                    Err(e) => {
                        let msg = format!("{e:#}");
                        log::warn!("áudio: {msg}");
                        set_status(&status, |s| s.error = Some(msg));
                        retry_at = Some(Instant::now() + Duration::from_secs(2));
                    }
                },
            }
        }

        match (&source, live.as_mut()) {
            (Source::Demo, _) => {
                let now = Instant::now();
                let dt = (now - demo_last).as_secs_f32();
                if dt >= HOP as f32 / 48000.0 {
                    demo_last = now;
                    clock = (now - t0).as_secs_f64();
                    dsp.step(demo_raw(clock, &mut rng), dt.min(0.05), clock, sv);
                    out.write(dsp.sig);
                }
            }
            (Source::Device { .. }, Some(l)) => {
                let failed = l.failed.lock().ok().and_then(|mut f| f.take());
                if let Some(msg) = failed {
                    // dispositivo sumiu ou foi invalidado: tenta reabrir
                    set_status(&status, |s| s.error = Some(format!("dispositivo caiu: {msg}; tentando reabrir")));
                    live = None;
                    retry_at = Some(Instant::now() + Duration::from_secs(1));
                    continue;
                }
                let dt = HOP as f32 / l.sr as f32;
                let avail = l.cons.slots();
                if avail > 0 {
                    last_packet = Instant::now();
                    last_real = last_packet;
                    let mut left = avail;
                    while left > 0 {
                        let n = left.min(chunk.len());
                        if let Ok(rc) = l.cons.read_chunk(n) {
                            let (a, b) = rc.as_slices();
                            chunk[..a.len()].copy_from_slice(a);
                            chunk[a.len()..a.len() + b.len()].copy_from_slice(b);
                            rc.commit_all();
                        }
                        for &s in &chunk[..n] {
                            clock += 1.0 / l.sr as f64;
                            if spec.push(s) {
                                dsp.step_with_power(spec.raw4(), spec.bass_power(), dt, clock, sv);
                            }
                        }
                        left -= n;
                    }
                    out.write(dsp.sig);
                } else {
                    // loopback de saída parada não manda pacotes: completa com silêncio
                    let gap = last_packet.elapsed();
                    if gap > Duration::from_millis(50) {
                        let n = (gap.as_secs_f64() * l.sr as f64) as usize;
                        for _ in 0..n.min(l.sr as usize) {
                            clock += 1.0 / l.sr as f64;
                            if spec.push(0.0) {
                                dsp.step_with_power(spec.raw4(), spec.bass_power(), dt, clock, sv);
                            }
                        }
                        last_packet = Instant::now();
                        out.write(dsp.sig);
                    }
                }
                let sf = last_real.elapsed().as_secs_f32();
                set_status(&status, |s| s.silent_for = sf);
            }
            (Source::Device { .. }, None) => {}
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}
