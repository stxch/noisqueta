//! Análise de áudio igual à do index.html.
//!
//! `Spectrum` imita o `AnalyserNode` do Chrome (fftSize 2048, janela Blackman,
//! dB de -100 a -30 mapeados em 0..1, suavização 0,3), para que os limiares do
//! web (0.015, 0.08, 1.3 × média…) continuem valendo. A diferença é que aqui o
//! espectro é recalculado a cada 256 amostras (5,3 ms a 48 kHz) em vez de a cada
//! quadro de vídeo; a suavização é ajustada para ter a mesma constante de tempo.
//!
//! `Dsp` é o `analyze()` do web: bandas, normalização por pico, envelopes de
//! ataque/release, kick e caixa por onset e BPM pela mediana dos intervalos.

use pulso_core::Signals;
use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};
use std::sync::Arc;

pub const FFT_SIZE: usize = 2048;
pub const BINS: usize = FFT_SIZE / 2;
pub const HOP: usize = 256;
const MIN_DB: f32 = -100.0;
const MAX_DB: f32 = -30.0;
/// O FFT do Chrome sai com o dobro da escala de um FFT sem normalização
/// (ele iguala a saída à do vDSP do Mac). Calibrar contra o web se precisar.
const MAG_SCALE: f32 = 2.0;
/// O Chrome suaviza a cada chamada de getByteFrequencyData (~60 por segundo).
const WEB_SMOOTHING: f32 = 0.3;
const WEB_CALL_RATE: f32 = 60.0;

pub struct Spectrum {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    ring: Vec<f32>,
    pos: usize,
    since_hop: usize,
    inbuf: Vec<f32>,
    outbuf: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    smooth: Vec<f32>,
    /// Equivalente a `getByteFrequencyData()/255`.
    pub bins: Vec<f32>,
    smoothing: f32,
    pub sample_rate: f32,
}

impl Spectrum {
    pub fn new(sample_rate: f32) -> Self {
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_SIZE);
        let n = FFT_SIZE as f32;
        // Blackman igual ao do Web Audio (alpha 0.16)
        let window = (0..FFT_SIZE)
            .map(|i| {
                let x = i as f32 / n;
                0.42 - 0.5 * (std::f32::consts::TAU * x).cos() + 0.08 * (2.0 * std::f32::consts::TAU * x).cos()
            })
            .collect();
        let hop_dt = HOP as f32 / sample_rate;
        Self {
            inbuf: fft.make_input_vec(),
            outbuf: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            fft,
            window,
            ring: vec![0.0; FFT_SIZE],
            pos: 0,
            since_hop: 0,
            smooth: vec![0.0; BINS],
            bins: vec![0.0; BINS],
            smoothing: WEB_SMOOTHING.powf(hop_dt * WEB_CALL_RATE),
            sample_rate,
        }
    }

    /// Empurra uma amostra; devolve `true` quando um novo espectro ficou pronto.
    #[inline]
    pub fn push(&mut self, s: f32) -> bool {
        self.ring[self.pos] = s;
        self.pos = (self.pos + 1) % FFT_SIZE;
        self.since_hop += 1;
        if self.since_hop >= HOP {
            self.since_hop = 0;
            self.compute();
            true
        } else {
            false
        }
    }

    fn compute(&mut self) {
        for i in 0..FFT_SIZE {
            self.inbuf[i] = self.ring[(self.pos + i) % FFT_SIZE] * self.window[i];
        }
        if self.fft.process_with_scratch(&mut self.inbuf, &mut self.outbuf, &mut self.scratch).is_err() {
            return;
        }
        let k_mag = MAG_SCALE / FFT_SIZE as f32;
        let k = self.smoothing;
        let range = 255.0 / (MAX_DB - MIN_DB);
        for i in 0..BINS {
            let mag = self.outbuf[i].norm() * k_mag;
            let s = k * self.smooth[i] + (1.0 - k) * mag;
            self.smooth[i] = if s.is_finite() { s } else { 0.0 };
            let db = 20.0 * self.smooth[i].log10();
            let byte = if db.is_finite() { (range * (db - MIN_DB)).floor().clamp(0.0, 255.0) } else { 0.0 };
            self.bins[i] = byte / 255.0;
        }
    }

    /// `band(lo, hi)` do web: RMS dos bins na faixa.
    pub fn band(&self, lo: f32, hi: f32) -> f32 {
        let ny = self.sample_rate / 2.0;
        let n = BINS as f32;
        let a = ((lo / ny * n).floor() as usize).max(1);
        let b = ((hi / ny * n).ceil() as usize).min(BINS - 1);
        if b < a {
            return 0.0;
        }
        let s: f32 = self.bins[a..=b].iter().map(|v| v * v).sum();
        (s / (b - a + 1) as f32).sqrt()
    }

    /// Potência linear média da faixa 30–160 Hz (para o detector de drop: em dB
    /// lineares o kick se destaca de um ruído espalhado pelo espectro todo).
    pub fn bass_power(&self) -> f32 {
        let ny = self.sample_rate / 2.0;
        let n = BINS as f32;
        let a = ((30.0 / ny * n).floor() as usize).max(1);
        let b = ((160.0 / ny * n).ceil() as usize).min(BINS - 1);
        self.smooth[a..=b].iter().map(|v| v * v).sum::<f32>() / (b - a + 1) as f32
    }

    /// As quatro faixas do Pulso: grave, médio, agudo, caixa.
    pub fn raw4(&self) -> [f32; 4] {
        [self.band(30.0, 160.0), self.band(160.0, 2500.0), self.band(2500.0, 14000.0), self.band(1500.0, 6000.0)]
    }
}

/// Detector de kick rápido, amostra a amostra, no grave filtrado (sem FFT).
///
/// O detector do web olha a faixa do grave na escala em dB do AnalyserNode,
/// que satura em -30 dB: com baixo contínuo (dubstep, 140, DnB, techno com
/// rumble) o grave já fica no teto e o kick quase não se destaca. Aqui o grave
/// passa por dois passa-baixas de 130 Hz; um envelope rápido (ataque 1 ms)
/// é comparado com a média lenta do próprio envelope. Atraso típico < 10 ms.
pub struct KickDetector {
    b: [f32; 5],
    z: [[f32; 2]; 2],
    fast: f32,
    slow: f32,
    peak: f32,
    prev: f32,
    a_att: f32,
    a_rel: f32,
    a_slow: f32,
    a_peak: f32,
    since: u32,
    refractory: u32,
    /// Kick acusado desde a última leitura.
    pending: bool,
}

impl KickDetector {
    pub fn new(sr: f32) -> Self {
        // biquad passa-baixas (RBJ), 130 Hz, Q 0,707
        let w = std::f32::consts::TAU * 130.0 / sr;
        let (s, c) = w.sin_cos();
        let alpha = s / (2.0 * std::f32::consts::FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        let b = [(1.0 - c) / 2.0 / a0, (1.0 - c) / a0, (1.0 - c) / 2.0 / a0, -2.0 * c / a0, (1.0 - alpha) / a0];
        let k = |tau: f32| 1.0 - (-1.0 / (tau * sr)).exp();
        Self {
            b,
            z: [[0.0; 2]; 2],
            fast: 0.0,
            slow: 0.0,
            peak: 0.0,
            prev: 0.0,
            a_att: k(0.001),
            a_rel: k(0.04),
            a_slow: k(0.3),
            a_peak: k(4.0),
            since: u32::MAX / 2,
            refractory: (0.25 * sr) as u32,
            pending: false,
        }
    }

    #[inline]
    pub fn push(&mut self, x: f32) {
        let mut v = x;
        for z in &mut self.z {
            // forma direta transposta II
            let y = self.b[0] * v + z[0];
            z[0] = self.b[1] * v - self.b[3] * y + z[1];
            z[1] = self.b[2] * v - self.b[4] * y;
            v = y;
        }
        let e = v.abs();
        let a = if e > self.fast { self.a_att } else { self.a_rel };
        self.fast += (e - self.fast) * a;
        self.slow += (self.fast - self.slow) * self.a_slow;
        self.peak = self.fast.max(self.peak + (self.fast - self.peak) * self.a_peak);
        self.since = self.since.saturating_add(1);
        let floor = (self.peak * 0.25).max(0.01);
        if self.fast > self.slow * 1.5 && self.fast > floor && self.fast > self.prev && self.since > self.refractory {
            self.since = 0;
            self.pending = true;
        }
        self.prev = self.fast;
    }

    /// Devolve e limpa o "kick desde a última leitura".
    pub fn take(&mut self) -> bool {
        std::mem::take(&mut self.pending)
    }
}

/// Estado do `analyze()`.
pub struct Dsp {
    peak: [f32; 3],
    env: [f32; 3],
    avg_b: f32,
    prev_b: f32,
    last_beat: f64,
    avg_s: f32,
    prev_s: f32,
    last_sn: f64,
    intervals: [f32; 16],
    n_int: usize,
    drop: crate::drop::DropDetector,
    pub sig: Signals,
}

impl Default for Dsp {
    fn default() -> Self {
        Self {
            peak: [0.05; 3],
            env: [0.0; 3],
            avg_b: 0.0,
            prev_b: 0.0,
            last_beat: -10.0,
            avg_s: 0.0,
            prev_s: 0.0,
            last_sn: -10.0,
            intervals: [0.0; 16],
            n_int: 0,
            drop: crate::drop::DropDetector::default(),
            sig: Signals::default(),
        }
    }
}

impl Dsp {
    /// Um passo da análise com as bandas brutas `raw` (grave, médio, agudo, caixa).
    pub fn step(&mut self, raw: [f32; 4], dt: f32, t: f64, sens: [f32; 3]) {
        self.step_with_power(raw, -1.0, None, dt, t, sens)
    }

    /// Como `step`, com a potência linear do grave para o detector de drop
    /// (`bass_pow` < 0: sem espectro, como na demonstração, usa o grave bruto).
    /// `kick`: veredito do `KickDetector` neste passo (None = detector antigo,
    /// na escala em dB, como no web e na demonstração).
    pub fn step_with_power(&mut self, raw: [f32; 4], bass_pow: f32, kick: Option<bool>, dt: f32, t: f64, sens: [f32; 3]) {
        let bass_pow = if bass_pow < 0.0 { (raw[0] * 0.03).powi(2) } else { bass_pow };
        let s = &mut self.sig;
        s.t = t;
        s.raw = raw[0].max(raw[1]).max(raw[2]);
        let dec = 0.5f32.powf(dt / 4.0);
        let att = 1.0 - (-dt / 0.02).exp();
        let rel = 1.0 - (-dt / 0.18).exp();
        for i in 0..3 {
            self.peak[i] = raw[i].max(self.peak[i] * dec).max(0.04);
            let mut n = if raw[i] < 0.015 { 0.0 } else { (raw[i] / self.peak[i]).powf(1.6) * sens[i] };
            n = n.min(1.5);
            let k = if n > self.env[i] { att } else { rel };
            self.env[i] += (n - self.env[i]) * k;
        }
        s.bass = self.env[0];
        s.mid = self.env[1];
        s.high = self.env[2];

        // kick
        let beats_before = s.beat_count;
        let b = raw[0];
        self.avg_b += (b - self.avg_b) * (1.0 - (-dt / 0.45).exp());
        let hit = match kick {
            Some(k) => k,
            None => b > self.avg_b * 1.3 + 0.02 && b > 0.08 && b > self.prev_b,
        };
        if hit && t - self.last_beat > 0.24 {
            let iv = (t - self.last_beat) as f32;
            if iv > 0.28 && iv < 1.1 {
                if self.n_int < 16 {
                    self.intervals[self.n_int] = iv;
                    self.n_int += 1;
                } else {
                    self.intervals.copy_within(1.., 0);
                    self.intervals[15] = iv;
                }
            }
            self.last_beat = t;
            s.last_beat_t = t;
            s.beat = 1.0;
            s.beat_count = s.beat_count.wrapping_add(1);
            if kick.is_some() {
                // o FFT só enxerga o kick ~20 ms depois (janela de 2048
                // amostras); o detector rápido já dá o soco no grave agora
                self.env[0] = self.env[0].max(0.85 * sens[0].min(1.5));
                s.bass = self.env[0];
            }
            if self.n_int >= 4 {
                let mut tmp = [0f32; 16];
                tmp[..self.n_int].copy_from_slice(&self.intervals[..self.n_int]);
                let v = &mut tmp[..self.n_int];
                v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                s.bpm = 60.0 / v[self.n_int >> 1];
            }
        }
        self.prev_b = b;

        // caixa
        let sn = raw[3];
        self.avg_s += (sn - self.avg_s) * (1.0 - (-dt / 0.35).exp());
        if sn > self.avg_s * 1.35 + 0.015 && sn > 0.05 && sn > self.prev_s && t - self.last_sn > 0.12 {
            self.last_sn = t;
            s.sn = 1.0;
            s.sn_count = s.sn_count.wrapping_add(1);
        }
        self.prev_s = sn;

        s.beat *= (-dt / 0.12).exp();
        s.sn *= (-dt / 0.1).exp();

        // build-up e drop
        let kicked = s.beat_count != beats_before;
        self.drop.step(raw, bass_pow, dt, kicked, s.sn_count);
        s.tension = self.drop.tension;
        s.drops = self.drop.drops;
    }
}

/// `demoRaw(t)` do web: batida simulada a 126 BPM.
pub fn demo_raw(t: f64, rng: &mut u64) -> [f32; 4] {
    let bl = 60.0 / 126.0;
    let ph = ((t % bl) / bl) as f32;
    let bi = ((t / bl).floor() as i64).rem_euclid(4);
    let kick = (-ph * 6.0).exp();
    let hat = (-((ph + 0.5) % 1.0) * 10.0).exp();
    let sn = if bi == 1 || bi == 3 { (-ph * 8.0).exp() } else { 0.0 };
    let tf = t as f32;
    // xorshift no lugar do Math.random
    *rng ^= *rng << 13;
    *rng ^= *rng >> 7;
    *rng ^= *rng << 17;
    let rnd = (*rng >> 40) as f32 / (1u64 << 24) as f32;
    [
        kick * 0.9,
        0.35 + 0.25 * (tf * 0.9).sin() + 0.15 * (tf * 2.3).sin() + sn * 0.2,
        hat * 0.75 + 0.08 * rnd,
        sn * 0.8 + hat * 0.15,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48000.0;

    fn run(samples: impl Iterator<Item = f32>) -> (Spectrum, Dsp, Vec<Signals>) {
        let mut sp = Spectrum::new(SR);
        let mut dsp = Dsp::default();
        let mut kd = KickDetector::new(SR);
        let mut hist = Vec::new();
        let dt = HOP as f32 / SR;
        let mut n = 0u64;
        for s in samples {
            n += 1;
            kd.push(s);
            if sp.push(s) {
                dsp.step_with_power(sp.raw4(), sp.bass_power(), Some(kd.take()), dt, n as f64 / SR as f64, [1.0; 3]);
                hist.push(dsp.sig);
            }
        }
        (sp, dsp, hist)
    }

    fn sine(f: f32, amp: f32, secs: f32) -> impl Iterator<Item = f32> {
        (0..(secs * SR) as usize).map(move |i| amp * (std::f32::consts::TAU * f * i as f32 / SR).sin())
    }

    #[test]
    fn seno_grave_acende_so_o_grave() {
        let (sp, dsp, _) = run(sine(80.0, 0.5, 2.0));
        let r = sp.raw4();
        assert!(r[0] > 0.3, "grave bruto {r:?}");
        assert!(r[2] < 0.05, "agudo bruto {r:?}");
        assert!(dsp.sig.bass > 0.8, "envelope do grave {}", dsp.sig.bass);
        assert!(dsp.sig.high < 0.1);
    }

    #[test]
    fn chiado_agudo_acende_so_o_agudo() {
        // 40 senos entre 3 e 12 kHz, como um hi-hat
        let it = (0..SR as usize).map(|i| {
            let t = i as f32 / SR;
            (0..40).map(|k| 0.02 * (std::f32::consts::TAU * (3000.0 + k as f32 * 231.0) * t).sin()).sum::<f32>()
        });
        let (sp, dsp, _) = run(it);
        let r = sp.raw4();
        assert!(r[2] > 0.25 && r[2] > 3.0 * r[0] && r[2] > r[1], "{r:?}");
        assert!(dsp.sig.high > 0.8 && dsp.sig.bass < 0.2);
    }

    #[test]
    fn silencio_da_zero() {
        let (_, dsp, _) = run(std::iter::repeat(0.0).take(SR as usize));
        assert_eq!(dsp.sig.bass, 0.0);
        assert_eq!(dsp.sig.beat_count, 0);
    }

    fn kicks(bpm: f32, secs: f32) -> impl Iterator<Item = f32> {
        let period = 60.0 / bpm;
        (0..(secs * SR) as usize).map(move |i| {
            let t = i as f32 / SR;
            let ph = t % period;
            // kick: senoide caindo de 110 para 50 Hz com envelope rápido
            let f = 50.0 + 60.0 * (-ph * 30.0).exp();
            0.8 * (-ph * 9.0).exp() * (std::f32::consts::TAU * f * ph).sin()
        })
    }

    #[test]
    fn kicks_a_126_dao_126_bpm() {
        let (_, dsp, _) = run(kicks(126.0, 12.0));
        let bpm = dsp.sig.bpm;
        assert!((bpm - 126.0).abs() < 1.5, "bpm {bpm}");
        // 12 s a 126 BPM = 25 kicks; aceita perder o primeiro
        assert!((24..=26).contains(&dsp.sig.beat_count), "kicks {}", dsp.sig.beat_count);
    }

    #[test]
    fn kicks_a_174_dao_174_bpm() {
        let (_, dsp, _) = run(kicks(174.0, 12.0));
        assert!((dsp.sig.bpm - 174.0).abs() < 2.5, "bpm {}", dsp.sig.bpm);
    }

    #[test]
    fn latencia_do_kick_e_curta() {
        // kick único em 1,0 s; mede quando a análise acusa
        let start = SR as usize;
        let it = (0..(2.0 * SR) as usize).map(move |i| {
            if i < start {
                return 0.0;
            }
            let ph = (i - start) as f32 / SR;
            let f = 50.0 + 60.0 * (-ph * 30.0).exp();
            0.8 * (-ph * 9.0).exp() * (std::f32::consts::TAU * f * ph).sin()
        });
        let (_, _, hist) = run(it);
        let first = hist.iter().find(|s| s.beat_count > 0).expect("nenhum kick");
        let lat = (first.t - 1.0) * 1000.0;
        eprintln!("latência da detecção do kick: {lat:.1} ms");
        assert!(lat < 20.0, "latência da detecção {lat:.1} ms");
    }

    /// Kicks a 128 BPM em cima de um baixo contínuo e hats (música de verdade
    /// nunca tem silêncio antes do kick): mede quanto depois do início de cada
    /// kick a análise acusa a batida e quando o grave chega à metade do pico.
    #[test]
    fn latencia_com_baixo_continuo() {
        let period = 60.0 / 128.0;
        let mut rng = 0x9e37_79b9_7f4a_7c15u64;
        let it = (0..(12.0 * SR) as usize).map(move |i| {
            let t = i as f32 / SR;
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            let noise = (rng >> 40) as f32 / (1u64 << 23) as f32 - 1.0;
            let ph = t % period;
            let kick = 0.7 * (-ph * 9.0).exp() * (std::f32::consts::TAU * (50.0 + 60.0 * (-ph * 30.0).exp()) * ph).sin();
            let bass = 0.04 * (std::f32::consts::TAU * 65.0 * t).sin() * (0.6 + 0.4 * ((t / period * 2.0) % 1.0));
            let hat = 0.12 * (-((t + period / 2.0) % period) * 40.0).exp() * noise;
            kick + bass + hat
        });
        let (_, _, hist) = run(it);
        let mut lats = Vec::new();
        let mut env_lats = Vec::new();
        for k in 8..24 {
            let onset = k as f64 * period as f64;
            let before = hist.iter().rev().find(|s| s.t < onset).map(|s| s.beat_count).unwrap_or(0);
            if let Some(s) = hist.iter().find(|s| s.t >= onset && s.t < onset + 0.2 && s.beat_count != before) {
                lats.push((s.t - onset) * 1000.0);
            }
            let win: Vec<_> = hist.iter().filter(|s| s.t >= onset && s.t < onset + period as f64 * 0.5).collect();
            let peak = win.iter().map(|s| s.bass).fold(0.0f32, f32::max);
            let base = hist.iter().filter(|s| s.t >= onset - 0.03 && s.t < onset).map(|s| s.bass).fold(f32::MAX, f32::min);
            if let Some(s) = win.iter().find(|s| s.bass >= base + (peak - base) * 0.5) {
                env_lats.push((s.t - onset) * 1000.0);
            }
        }
        let avg = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
        eprintln!("kick: {} de 16 acusados, atraso médio {:.1} ms; grave a meio caminho: {:.1} ms", lats.len(), avg(&lats), avg(&env_lats));
        assert!(lats.len() >= 14, "kicks acusados: {}", lats.len());
        assert!(avg(&lats) < 25.0, "atraso do kick {:.1} ms", avg(&lats));
    }

    /// Faixa sintética: kick + hat, breakdown com riser e rolo de caixa, drop.
    fn faixa_com_drop() -> impl Iterator<Item = f32> {
        let mut rng = 0x1234_5678_9abc_def0u64;
        let period = 60.0 / 128.0;
        (0..(30.0 * SR) as usize).map(move |i| {
            let t = i as f32 / SR;
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            let noise = (rng >> 40) as f32 / (1u64 << 23) as f32 - 1.0;
            let ph = t % period;
            let kick_env = 0.8 * (-ph * 9.0).exp();
            let kick = kick_env * (std::f32::consts::TAU * (50.0 + 60.0 * (-ph * 30.0).exp()) * ph).sin();
            let hat_ph = (t + period / 2.0) % period;
            let hat = 0.15 * (-hat_ph * 40.0).exp() * noise;
            let breakdown = (16.0..24.0).contains(&t);
            if breakdown {
                let k = (t - 16.0) / 8.0;
                let roll_period = period / (1.0 + 3.0 * k).floor().max(1.0); // caixa acelerando
                let sn = 0.3 * (-(t % roll_period) * 25.0).exp() * noise;
                0.05 * (1.0 + 5.0 * k) * noise + sn + hat
            } else {
                kick + hat
            }
        })
    }

    #[test]
    #[ignore]
    fn diag_bandas_da_faixa() {
        let mut sp = Spectrum::new(SR);
        let mut acc = [[0f32; 4]; 4];
        let mut n = [0f32; 4];
        for (i, s) in faixa_com_drop().enumerate() {
            if sp.push(s) {
                let t = i as f32 / SR;
                let seg = if t < 16.0 { 0 } else if t < 20.0 { 1 } else if t < 24.0 { 2 } else { 3 };
                let r = sp.raw4();
                for k in 0..4 {
                    acc[seg][k] += r[k];
                }
                n[seg] += 1.0;
            }
        }
        for s in 0..4 {
            eprintln!("segmento {s}: {:?}", acc[s].map(|x| x / n[s]));
        }
    }

    #[test]
    fn drop_de_ponta_a_ponta_pelo_fft() {
        let (_, dsp, hist) = run(faixa_com_drop());
        assert_eq!(dsp.sig.drops, 1, "um drop só");
        let first = hist.iter().find(|s| s.drops > 0).unwrap();
        eprintln!("drop acusado {:.0} ms depois do kick voltar; tensão máxima {:.2}", (first.t - 24.0) * 1000.0, hist.iter().map(|s| s.tension).fold(0.0, f32::max));
        assert!(first.t >= 24.0 && first.t < 24.25, "drop em {:.3} s (kick volta em 24 s)", first.t);
        let peak = hist.iter().filter(|s| s.t > 16.0 && s.t < 24.0).map(|s| s.tension).fold(0.0, f32::max);
        assert!(peak > 0.5, "tensão máxima no build-up {peak}");
        let before = hist.iter().filter(|s| s.t < 16.0).map(|s| s.tension).fold(0.0, f32::max);
        assert!(before < 0.05, "sem tensão antes do breakdown ({before})");
    }

    #[test]
    fn demo_bate_a_126() {
        let mut sp_dsp = Dsp::default();
        let mut rng = 0x9e3779b97f4a7c15u64;
        let dt = 1.0 / 200.0;
        for i in 0..(200 * 10) {
            let t = i as f64 * dt as f64;
            sp_dsp.step(demo_raw(t, &mut rng), dt, t, [1.0; 3]);
        }
        assert!((sp_dsp.sig.bpm - 126.0).abs() < 2.0, "bpm {}", sp_dsp.sig.bpm);
    }
}
