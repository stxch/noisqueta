//! Análise de arquivos antes do set (nada disso roda ao vivo).
//!
//! O ffmpeg decodifica a faixa em mono 22 050 Hz; daqui saem medidas
//! explicáveis — volume (RMS), densidade de ataques (fluxo espectral), peso do
//! grave, brilho (centroide) — e o tom, pelo perfil de notas (Krumhansl). A
//! energia final (1–10) é relativa à biblioteca do DJ: masterizações
//! diferentes não viram energias diferentes à toa.

use anyhow::{anyhow, Context, Result};
use realfft::RealFftPlanner;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

pub const SR: f32 = 22050.0;
const N: usize = 4096;
const HOP: usize = 512;

/// Medidas brutas de uma faixa.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Measures {
    /// RMS do trecho central em dBFS.
    pub rms_db: f32,
    /// Ataques por segundo (picos do fluxo espectral).
    pub onsets: f32,
    /// Fração da energia abaixo de 150 Hz.
    pub bass: f32,
    /// Centroide espectral (Hz).
    pub centroid: f32,
}

impl Measures {
    /// Pontuação bruta de energia (0..1), antes de ficar relativa à biblioteca.
    pub fn raw(&self, bpm: f32) -> f32 {
        let l = ((self.rms_db + 20.0) / 14.0).clamp(0.0, 1.0);
        let o = ((self.onsets - 1.0) / 7.0).clamp(0.0, 1.0);
        let b = ((self.bass - 0.5) / 0.35).clamp(0.0, 1.0);
        let c = ((self.centroid - 800.0) / 2500.0).clamp(0.0, 1.0);
        let t = if bpm > 0.0 { ((bpm.min(180.0) - 90.0) / 90.0).clamp(0.0, 1.0) } else { 0.5 };
        0.3 * l + 0.3 * o + 0.15 * b + 0.1 * c + 0.15 * t
    }
}

const MAJOR: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
const MINOR: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
const HARM: f32 = 0.15;
const NOTES: [&str; 12] = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];

fn corr(a: &[f32; 12], b: &[f32; 12]) -> f32 {
    let ma = a.iter().sum::<f32>() / 12.0;
    let mb = b.iter().sum::<f32>() / 12.0;
    let (mut n, mut da, mut db) = (0.0, 0.0, 0.0);
    for i in 0..12 {
        n += (a[i] - ma) * (b[i] - mb);
        da += (a[i] - ma).powi(2);
        db += (b[i] - mb).powi(2);
    }
    n / (da * db).sqrt().max(1e-9)
}

/// Tom a partir do croma (soma por classe de nota, C = 0). Devolve "Am", "F#"…
pub fn key_from_chroma(ch_in: &[f32; 12]) -> String {
    // o 3º harmônico de cada nota cai uma quinta acima: tira parte dele
    let mut ch = *ch_in;
    for k in 0..12 {
        ch[(k + 7) % 12] -= HARM * ch_in[k];
    }
    let ch = &ch;
    let mut best = (f32::MIN, 0usize, false);
    for root in 0..12 {
        let rot: [f32; 12] = std::array::from_fn(|i| ch[(i + root) % 12]);
        for (prof, minor) in [(&MAJOR, false), (&MINOR, true)] {
            let c = corr(&rot, prof);
            if c > best.0 {
                best = (c, root, minor);
            }
        }
    }
    format!("{}{}", NOTES[best.1], if best.2 { "m" } else { "" })
}

/// Mede amostras mono a `SR`: (medidas, croma).
pub fn measure(x: &[f32]) -> (Measures, [f32; 12]) {
    let mut planner = RealFftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(N);
    let win: Vec<f32> = (0..N).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos()).collect();
    let mut inb = fft.make_input_vec();
    let mut out = fft.make_output_vec();
    let mut prev = vec![0f32; N / 2 + 1];
    let mut chroma = [0f32; 12];
    let (mut low, mut total, mut cnum, mut cden) = (0f64, 0f64, 0f64, 0f64);
    let mut flux = Vec::new();
    let bin_hz = SR / N as f32;
    // trecho central (onde a música está cheia): 20%–80%
    let (a, b) = ((x.len() as f32 * 0.2) as usize, (x.len() as f32 * 0.8) as usize);
    let mid = &x[a.min(x.len())..b.max(a).min(x.len())];
    let rms = (mid.iter().map(|v| v * v).sum::<f32>() / mid.len().max(1) as f32).sqrt();
    let mut i = 0;
    while i + N <= mid.len() {
        for k in 0..N {
            inb[k] = mid[i + k] * win[k];
        }
        if fft.process(&mut inb, &mut out).is_err() {
            break;
        }
        let mut f = 0f32;
        for (k, c) in out.iter().enumerate() {
            let m = c.norm();
            let hz = k as f32 * bin_hz;
            let e = (m * m) as f64;
            total += e;
            if hz < 150.0 {
                low += e;
            }
            cnum += hz as f64 * m as f64;
            cden += m as f64;
            f += (m - prev[k]).max(0.0);
            prev[k] = m;
            if (70.0..1600.0).contains(&hz) {
                // só o miolo de cada nota conta (vazamento entre bins fica de fora)
                let midi = 69.0 + 12.0 * (hz / 440.0).log2();
                let w = (1.0 - (midi - midi.round()).abs() * 2.5).max(0.0);
                let pc = (midi.round() as i32).rem_euclid(12) as usize;
                chroma[pc] += m * w;
            }
        }
        flux.push(f);
        i += HOP;
    }
    // ataques: picos do fluxo acima da média móvel
    let mut onsets = 0;
    for j in 1..flux.len().saturating_sub(1) {
        let lo = j.saturating_sub(20);
        let hi = (j + 20).min(flux.len());
        let avg = flux[lo..hi].iter().sum::<f32>() / (hi - lo) as f32;
        if flux[j] > avg * 1.5 && flux[j] > flux[j - 1] && flux[j] >= flux[j + 1] {
            onsets += 1;
        }
    }
    let secs = mid.len() as f32 / SR;
    let m = Measures {
        rms_db: 20.0 * rms.max(1e-6).log10(),
        onsets: onsets as f32 / secs.max(1.0),
        bass: (low / total.max(1e-12)) as f32,
        centroid: (cnum / cden.max(1e-12)) as f32,
    };
    (m, chroma)
}

/// Decodifica com o ffmpeg (até `max_secs`) e mede.
pub fn analyze_file(path: &Path, max_secs: f32) -> Result<(Measures, String)> {
    let ff = std::env::var_os("NOISQUETA_FFMPEG").map(std::path::PathBuf::from).or_else(find_ffmpeg).ok_or_else(|| anyhow!("ffmpeg não encontrado"))?;
    let mut c = Command::new(ff);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let mut child = c
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-t", &format!("{max_secs:.0}"), "-i"])
        .arg(path)
        .args(["-vn", "-ac", "1", "-ar", "22050", "-f", "f32le", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("rodar ffmpeg")?;
    let mut bytes = Vec::new();
    child.stdout.take().ok_or_else(|| anyhow!("sem saída"))?.read_to_end(&mut bytes)?;
    let _ = child.wait();
    if bytes.len() < (SR as usize) * 4 * 10 {
        return Err(anyhow!("áudio curto demais ou ilegível"));
    }
    let x: Vec<f32> = bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    let (m, ch) = measure(&x);
    Ok((m, key_from_chroma(&ch)))
}

fn find_ffmpeg() -> Option<std::path::PathBuf> {
    // mesmo lugar que o resto do app procura: ao lado do exe, PATH, winget
    let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let side = exe_dir.join("ffmpeg.exe");
    if side.exists() {
        return Some(side);
    }
    if let Some(p) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&p) {
            let f = d.join("ffmpeg.exe");
            if f.exists() {
                return Some(f);
            }
        }
    }
    let base = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from)?.join("Microsoft").join("WinGet").join("Packages");
    for e in std::fs::read_dir(base).ok()?.flatten() {
        if e.file_name().to_string_lossy().starts_with("Gyan.FFmpeg") {
            for f in walk(&e.path(), 3) {
                if f.file_name().is_some_and(|n| n == "ffmpeg.exe") {
                    return Some(f);
                }
            }
        }
    }
    None
}

fn walk(d: &Path, depth: u32) -> Vec<std::path::PathBuf> {
    let mut v = Vec::new();
    if let Ok(rd) = std::fs::read_dir(d) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() && depth > 0 {
                v.extend(walk(&p, depth - 1));
            } else {
                v.push(p);
            }
        }
    }
    v
}

/// Transforma pontuações brutas em energias 1–10 pela posição (percentil) de
/// cada uma na biblioteca analisada.
pub fn relative_energy(raw: &[f32]) -> Vec<u8> {
    let n = raw.len();
    if n == 0 {
        return vec![];
    }
    let mut idx: Vec<usize> = (0..n).collect();
    idx.sort_by(|&a, &b| raw[a].total_cmp(&raw[b]));
    let mut out = vec![5u8; n];
    for (rank, &i) in idx.iter().enumerate() {
        let pct = if n == 1 { 0.5 } else { rank as f32 / (n - 1) as f32 };
        out[i] = (1.0 + pct * 9.0).round() as u8;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(freqs: &[f32], secs: f32) -> Vec<f32> {
        (0..(secs * SR) as usize)
            .map(|i| {
                let t = i as f32 / SR;
                freqs.iter().map(|f| (std::f32::consts::TAU * f * t).sin()).sum::<f32>() * 0.2
            })
            .collect()
    }

    #[test]
    fn acorde_de_la_menor_vira_am() {
        // A, C, E em várias oitavas
        let x = tone(&[110.0, 220.0, 261.63, 329.63, 440.0, 523.25, 659.25], 20.0);
        let (_, ch) = measure(&x);
        assert_eq!(key_from_chroma(&ch), "Am");
    }

    #[test]
    fn acorde_de_sol_maior_vira_g() {
        let x = tone(&[98.0, 196.0, 246.94, 293.66, 392.0, 493.88, 587.33], 20.0);
        let (_, ch) = measure(&x);
        assert_eq!(key_from_chroma(&ch), "G");
    }

    #[test]
    fn batida_densa_tem_mais_energia_que_drone() {
        let drone = tone(&[110.0], 30.0);
        let mut beat = vec![0f32; (30.0 * SR) as usize];
        let step = (SR * 0.125) as usize; // 8 ataques por segundo
        for (k, v) in beat.iter_mut().enumerate() {
            let ph = (k % step) as f32 / SR;
            *v = 0.8 * (-ph * 30.0).exp() * (std::f32::consts::TAU * 60.0 * ph).sin() + 0.1 * (-ph * 60.0).exp() * ((k * 7919 % 1000) as f32 / 500.0 - 1.0);
        }
        let (md, _) = measure(&drone);
        let (mb, _) = measure(&beat);
        assert!(mb.onsets > md.onsets + 3.0, "ataques {} vs {}", mb.onsets, md.onsets);
        assert!(mb.raw(140.0) > md.raw(140.0));
    }

    #[test]
    fn energia_relativa_espalha_de_1_a_10() {
        let e = relative_energy(&[0.1, 0.9, 0.5, 0.3]);
        assert_eq!(e, vec![1, 10, 7, 4]);
    }
}
