//! Waveform do master ao vivo (Deck Visualizer, fase 1).
//!
//! Guarda os últimos N quadros de grave/médio/agudo/kick já calculados pela
//! análise de áudio (nada é capturado de novo). Vira uma linha de textura
//! RGBA (N×1) que o shader do mapping desenha, ou uma imagem pequena pronta
//! para a sobreposição da gravação. Não representa os decks separados nem
//! mostra o futuro da faixa: é o som que está saindo agora.

use std::collections::VecDeque;

pub const LEN: usize = 512;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WaveStyle {
    /// Grave vermelho, médio verde, agudo azul (como a waveform RGB do Rekordbox).
    #[default]
    Rgb,
    /// Uma cor só (a do tema ou a escolhida).
    Mono,
    /// Linha fina brilhante de osciloscópio, verde fósforo.
    Fosforo,
}

pub struct WaveHistory {
    buf: VecDeque<[f32; 4]>,
}

impl Default for WaveHistory {
    fn default() -> Self {
        Self { buf: VecDeque::from(vec![[0.0; 4]; LEN]) }
    }
}

impl WaveHistory {
    /// Um quadro novo (grave, médio, agudo, kick), os mais novos à direita.
    pub fn push(&mut self, bass: f32, mid: f32, high: f32, kick: f32) {
        if self.buf.len() >= LEN {
            self.buf.pop_front();
        }
        self.buf.push_back([bass.clamp(0.0, 1.5) / 1.5, mid.clamp(0.0, 1.5) / 1.5, high.clamp(0.0, 1.5) / 1.5, kick.clamp(0.0, 1.0)]);
    }

    /// Linha RGBA8 de LEN pixels (R grave, G médio, B agudo, A kick).
    pub fn row(&self, out: &mut Vec<u8>) {
        out.clear();
        for v in &self.buf {
            out.extend(v.iter().map(|x| (x * 255.0) as u8));
        }
    }

    /// Imagem RGBA (w×h) para a sobreposição da gravação: barras simétricas
    /// em volta da linha do meio, fundo transparente.
    pub fn image(&self, w: u32, h: u32, style: WaveStyle, tint: [f32; 3], out: &mut Vec<u8>) {
        let (w, h) = (w as usize, h as usize);
        out.clear();
        out.resize(w * h * 4, 0);
        let mid = h as f32 * 0.5;
        let amp_at = |x: usize| {
            let v = self.buf[(x * self.buf.len() / w).min(self.buf.len() - 1)];
            (v[0] * 0.55 + v[1] * 0.3 + v[2] * 0.15).min(1.0)
        };
        for x in 0..w {
            let prev_half = amp_at(x.saturating_sub(1)) * mid * 0.95;
            let v = self.buf[(x * self.buf.len() / w).min(self.buf.len() - 1)];
            let (b, m, hi, k) = (v[0], v[1], v[2], v[3]);
            let amp = (b * 0.55 + m * 0.3 + hi * 0.15).min(1.0);
            let half = amp * mid * 0.95;
            let col: [f32; 3] = match style {
                WaveStyle::Rgb => {
                    let s = (b + m + hi).max(1e-3);
                    [0.25 + 0.75 * b / s * 1.6, 0.25 + 0.75 * m / s * 1.6, 0.35 + 0.65 * hi / s * 1.6]
                }
                WaveStyle::Mono => tint,
                WaveStyle::Fosforo => [0.35, 1.0, 0.5],
            };
            for y in 0..h {
                let d = (y as f32 + 0.5 - mid).abs();
                let a = match style {
                    // linha contínua: do valor anterior até o atual (sem buracos nos saltos)
                    WaveStyle::Fosforo => {
                        let (lo, hi) = (half.min(prev_half) - 1.0, half.max(prev_half) + 1.0);
                        if d >= lo && d <= hi { 1.0 } else { 0.0 }
                    }
                    _ => {
                        if d <= half {
                            0.55 + 0.45 * (1.0 - d / half.max(1.0))
                        } else {
                            0.0
                        }
                    }
                };
                if a <= 0.0 {
                    continue;
                }
                let o = (y * w + x) * 4;
                let boost = 1.0 + 0.4 * k;
                out[o] = (col[0].min(1.0) * 255.0 * boost).min(255.0) as u8;
                out[o + 1] = (col[1].min(1.0) * 255.0 * boost).min(255.0) as u8;
                out[o + 2] = (col[2].min(1.0) * 255.0 * boost).min(255.0) as u8;
                out[o + 3] = (a * 255.0) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn historico_rola_e_desenha_barras() {
        let mut h = WaveHistory::default();
        for i in 0..LEN {
            let b = if i >= LEN - 16 { 1.5 } else { 0.0 };
            h.push(b, 0.0, 0.0, 0.0);
        }
        let mut row = Vec::new();
        h.row(&mut row);
        assert_eq!(row.len(), LEN * 4);
        assert_eq!(row[(LEN - 1) * 4], 255, "o mais novo fica na direita");
        assert_eq!(row[0], 0);
        let mut img = Vec::new();
        h.image(64, 32, WaveStyle::Rgb, [1.0; 3], &mut img);
        // última coluna (som forte) tem pixel aceso no meio; primeira não
        let at = |x: usize, y: usize| img[(y * 64 + x) * 4 + 3];
        assert!(at(63, 16) > 0 && at(0, 16) == 0);
    }
}
