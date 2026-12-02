//! Room Choreography e Dual Director (Fase 3 do Room Mapping).
//!
//! Coreografia: um ganho 0..1 por superfície, calculado dos sinais musicais
//! que já existem (kick, caixa, contagem de batidas, tensão do build-up,
//! drop), sem shader novo: o mapper só multiplica o brilho de cada
//! superfície. O piso (`floor`) mantém a sala acesa como atmosfera.
//!
//! Dual Director: decide o foco da gravação entre o DJ (câmeras) e o mapping
//! (o visual sem câmera), pelo momento da música. Com o mapping desligado,
//! sempre devolve `Dj` (o comportamento de sempre).

use crate::director::Moment;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChoreoMode {
    /// Sem coreografia: brilho fixo de cada superfície.
    #[default]
    Livre,
    /// Todas respondem juntas ao kick.
    Unissono,
    /// A ação percorre as superfícies na ordem, uma por batida.
    Cascata,
    /// Superfícies pares no kick, ímpares na caixa.
    ChamadaResposta,
    /// Uma protagonista por vez (troca a cada 8 batidas, sem repetir), as outras quase apagadas.
    Holofote,
    /// Build-up acende uma a uma; drop acende todas; breakdown volta a uma.
    Expandir,
    /// Build-up sobe tudo aos poucos; drop toma a sala inteira.
    TomarSala,
}

impl ChoreoMode {
    pub const ALL: [ChoreoMode; 7] = [
        ChoreoMode::Livre,
        ChoreoMode::Unissono,
        ChoreoMode::Cascata,
        ChoreoMode::ChamadaResposta,
        ChoreoMode::Holofote,
        ChoreoMode::Expandir,
        ChoreoMode::TomarSala,
    ];
    pub fn label(self) -> &'static str {
        match self {
            ChoreoMode::Livre => "livre",
            ChoreoMode::Unissono => "uníssono",
            ChoreoMode::Cascata => "cascata",
            ChoreoMode::ChamadaResposta => "chamada e resposta",
            ChoreoMode::Holofote => "holofote",
            ChoreoMode::Expandir => "expandir / recolher",
            ChoreoMode::TomarSala => "tomar a sala",
        }
    }
}

/// O que a coreografia lê da música a cada quadro.
#[derive(Clone, Copy, Debug, Default)]
pub struct MusicIn {
    /// Pulso do kick e da caixa (0..1+).
    pub kick: f32,
    pub snare: f32,
    /// Batidas inteiras desde o começo (Link ou kicks).
    pub beat: u64,
    pub tension: f32,
    pub moment: Moment,
}

pub struct Choreo {
    gains: Vec<f32>,
    spot: usize,
    spot_since: u64,
    seed: u64,
}

impl Default for Choreo {
    fn default() -> Self {
        Self { gains: Vec::new(), spot: 0, spot_since: 0, seed: 0x9e37 }
    }
}

impl Choreo {
    /// Ganhos (0..1) das `n` superfícies não-máscara. `intensity` 0..1 mistura
    /// entre brilho fixo (0) e a coreografia inteira (1); `floor` é o mínimo.
    pub fn update(&mut self, mode: ChoreoMode, n: usize, m: MusicIn, intensity: f32, floor: f32, dt: f32) -> &[f32] {
        self.gains.resize(n, 1.0);
        if n == 0 {
            return &self.gains;
        }
        let k = m.kick.clamp(0.0, 1.0);
        let s = m.snare.clamp(0.0, 1.0);
        let mut target = vec![1.0f32; n];
        match mode {
            ChoreoMode::Livre => {}
            ChoreoMode::Unissono => target.iter_mut().for_each(|t| *t = 0.45 + 0.55 * k),
            ChoreoMode::Cascata => {
                let cur = (m.beat % n as u64) as usize;
                for (i, t) in target.iter_mut().enumerate() {
                    *t = if i == cur { 0.6 + 0.4 * k } else { 0.0 };
                }
            }
            ChoreoMode::ChamadaResposta => {
                for (i, t) in target.iter_mut().enumerate() {
                    *t = 0.3 + 0.7 * if i % 2 == 0 { k } else { s };
                }
            }
            ChoreoMode::Holofote => {
                if m.beat >= self.spot_since + 8 || self.spot >= n {
                    // próxima protagonista, sem repetir a atual
                    self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    let mut next = (self.seed >> 33) as usize % n;
                    if n > 1 && next == self.spot {
                        next = (next + 1) % n;
                    }
                    self.spot = next;
                    self.spot_since = m.beat;
                }
                for (i, t) in target.iter_mut().enumerate() {
                    *t = if i == self.spot { 0.75 + 0.25 * k } else { 0.08 };
                }
            }
            ChoreoMode::Expandir => {
                let lit = match m.moment {
                    Moment::Drop => n,
                    Moment::Breakdown => 1,
                    Moment::BuildUp => 1 + ((n - 1) as f32 * m.tension.clamp(0.0, 1.0)).round() as usize,
                    Moment::Groove => n.div_ceil(2),
                };
                for (i, t) in target.iter_mut().enumerate() {
                    *t = if i < lit { 0.6 + 0.4 * k } else { 0.0 };
                }
            }
            ChoreoMode::TomarSala => {
                let base = match m.moment {
                    Moment::Drop => 1.0,
                    Moment::BuildUp => 0.4 + 0.6 * m.tension.clamp(0.0, 1.0),
                    Moment::Breakdown => 0.3,
                    Moment::Groove => 0.5,
                };
                target.iter_mut().for_each(|t| *t = (base + 0.3 * k).min(1.0));
            }
        }
        // ataque rápido, soltura suave (sem piscar seco; o limitador da projeção segue valendo)
        let i = intensity.clamp(0.0, 1.0);
        for (g, t) in self.gains.iter_mut().zip(target) {
            let want = floor + (1.0 - floor) * (1.0 - i + i * t);
            let tau = if want > *g { 0.03 } else { 0.25 };
            *g += (want - *g) * (1.0 - (-dt / tau).exp());
        }
        &self.gains
    }
}

/// Foco da gravação.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Focus {
    /// O DJ e as câmeras (como sempre).
    #[default]
    Dj,
    /// Câmeras e mapping juntos.
    Equilibrio,
    /// O visual do mapping ocupa o vídeo (sem câmera).
    Mapping,
}

/// Escolha do DJ no painel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FocusMode {
    #[default]
    Auto,
    Dj,
    Equilibrio,
    Mapping,
}

#[derive(Default)]
pub struct DualDirector {
    pub focus: Focus,
    last_drop_mapping: bool,
    in_drop: bool,
}

impl DualDirector {
    /// Foco para este quadro. Com o mapping desligado, sempre `Dj`.
    pub fn update(&mut self, mode: FocusMode, mapping_on: bool, moment: Moment, hold: bool) -> Focus {
        if !mapping_on {
            self.focus = Focus::Dj;
            return self.focus;
        }
        let f = match mode {
            FocusMode::Dj => Focus::Dj,
            FocusMode::Equilibrio => Focus::Equilibrio,
            FocusMode::Mapping => Focus::Mapping,
            FocusMode::Auto if hold => self.focus,
            FocusMode::Auto => match moment {
                Moment::Groove => Focus::Dj,
                Moment::BuildUp => Focus::Equilibrio,
                Moment::Breakdown => Focus::Mapping,
                Moment::Drop => {
                    // alterna entre drops: não destaca sempre a mesma fonte
                    if !self.in_drop {
                        self.last_drop_mapping = !self.last_drop_mapping;
                    }
                    if self.last_drop_mapping { Focus::Mapping } else { Focus::Dj }
                }
            },
        };
        self.in_drop = moment == Moment::Drop;
        self.focus = f;
        f
    }
}

/// Luz média (0..1) e fração de pixels estourados (> 95%) nas regiões da
/// imagem da câmera (RGBA ou NV12; vazio = a imagem inteira). Amostra uma
/// grade de no máximo ~4 mil pontos: barato o bastante para todo quadro novo.
pub fn region_stats(buf: &[u8], w: u32, h: u32, nv12: bool, regions: &[[f32; 4]]) -> (f32, f32) {
    let (w, h) = (w as usize, h as usize);
    if w == 0 || h == 0 || buf.len() < if nv12 { w * h } else { w * h * 4 } {
        return (0.0, 0.0);
    }
    let whole = [[0.0, 0.0, 1.0, 1.0]];
    let regs: &[[f32; 4]] = if regions.is_empty() { &whole } else { regions };
    let (mut sum, mut clip, mut n) = (0.0f32, 0u32, 0u32);
    for r in regs {
        let (x0, y0) = ((r[0].clamp(0.0, 1.0) * w as f32) as usize, (r[1].clamp(0.0, 1.0) * h as f32) as usize);
        let (x1, y1) = (((r[0] + r[2]).clamp(0.0, 1.0) * w as f32) as usize, ((r[1] + r[3]).clamp(0.0, 1.0) * h as f32) as usize);
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        let step = (((x1 - x0) * (y1 - y0)) as f32 / 1500.0).sqrt().max(1.0) as usize;
        for y in (y0..y1).step_by(step) {
            for x in (x0..x1).step_by(step) {
                let l = if nv12 {
                    ((buf[y * w + x] as f32 - 16.0) / 219.0).clamp(0.0, 1.0)
                } else {
                    let o = (y * w + x) * 4;
                    (0.299 * buf[o] as f32 + 0.587 * buf[o + 1] as f32 + 0.114 * buf[o + 2] as f32) / 255.0
                };
                sum += l;
                clip += (l > 0.95) as u32;
                n += 1;
            }
        }
    }
    if n == 0 {
        return (0.0, 0.0);
    }
    (sum / n as f32, clip as f32 / n as f32)
}

/// Brilho da projeção guiado pela câmera: se o rosto/mãos estouram no vídeo,
/// a projeção baixa devagar (até 40%); quando a imagem volta ao normal, sobe.
pub struct ExposureGuard {
    pub gain: f32,
}

impl Default for ExposureGuard {
    fn default() -> Self {
        Self { gain: 1.0 }
    }
}

impl ExposureGuard {
    pub fn update(&mut self, clip: f32, mean: f32, dt: f32) -> f32 {
        let down = clip > 0.05 || mean > 0.82;
        let up = clip < 0.01 && mean < 0.7;
        if down {
            self.gain -= 0.6 * dt;
        } else if up {
            self.gain += 0.15 * dt;
        }
        self.gain = self.gain.clamp(0.4, 1.0);
        self.gain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regioes_medem_luz_e_estouro_e_a_guarda_reage() {
        // imagem RGBA 100×100: metade esquerda branca (estourada), direita cinza
        let (w, h) = (100u32, 100u32);
        let mut img = vec![0u8; (w * h * 4) as usize];
        for y in 0..h as usize {
            for x in 0..w as usize {
                let v = if x < 50 { 255 } else { 100 };
                let o = (y * 100 + x) * 4;
                img[o..o + 3].fill(v);
            }
        }
        let (m, c) = region_stats(&img, w, h, false, &[[0.0, 0.0, 0.4, 1.0]]);
        assert!(m > 0.95 && c > 0.9, "região branca: {m} {c}");
        let (m, c) = region_stats(&img, w, h, false, &[[0.6, 0.0, 0.4, 1.0]]);
        assert!((m - 0.39).abs() < 0.02 && c == 0.0, "região cinza: {m} {c}");
        // NV12: Y = 235 é branco
        let nv = vec![235u8; (w * h * 3 / 2) as usize];
        assert!(region_stats(&nv, w, h, true, &[]).1 > 0.9);
        // guarda: estourando, desce; normal, sobe devagar
        let mut g = ExposureGuard::default();
        for _ in 0..60 {
            g.update(0.5, 0.9, 1.0 / 30.0);
        }
        assert!(g.gain < 0.5, "{}", g.gain);
        for _ in 0..60 {
            g.update(0.0, 0.4, 1.0 / 30.0);
        }
        assert!(g.gain > 0.6 && g.gain < 1.0, "sobe devagar: {}", g.gain);
    }

    fn run(c: &mut Choreo, mode: ChoreoMode, n: usize, m: MusicIn) -> Vec<f32> {
        for _ in 0..60 {
            c.update(mode, n, m, 1.0, 0.1, 1.0 / 60.0);
        }
        c.update(mode, n, m, 1.0, 0.1, 1.0 / 60.0).to_vec()
    }

    #[test]
    fn coreografias_acendem_quem_deve() {
        let mut c = Choreo::default();
        // cascata: só a superfície da batida
        let g = run(&mut c, ChoreoMode::Cascata, 3, MusicIn { beat: 4, kick: 1.0, ..Default::default() });
        assert!(g[1] > 0.9 && g[0] < 0.2 && g[2] < 0.2, "{g:?}");
        // chamada e resposta: caixa acende as ímpares
        let g = run(&mut c, ChoreoMode::ChamadaResposta, 2, MusicIn { snare: 1.0, ..Default::default() });
        assert!(g[1] > g[0] + 0.4, "{g:?}");
        // expandir: no build-up pela metade, metade acesa; no drop, todas
        let g = run(&mut c, ChoreoMode::Expandir, 5, MusicIn { moment: Moment::BuildUp, tension: 0.5, ..Default::default() });
        assert_eq!(g.iter().filter(|&&x| x > 0.5).count(), 3, "{g:?}");
        let g = run(&mut c, ChoreoMode::Expandir, 5, MusicIn { moment: Moment::Drop, ..Default::default() });
        assert!(g.iter().all(|&x| x > 0.5), "{g:?}");
        // intensidade 0 = brilho fixo; piso sempre respeitado
        for _ in 0..60 {
            c.update(ChoreoMode::Cascata, 3, MusicIn::default(), 0.0, 0.1, 1.0 / 60.0);
        }
        assert!(c.update(ChoreoMode::Cascata, 3, MusicIn::default(), 0.0, 0.1, 1.0 / 60.0).iter().all(|&x| x > 0.95));
    }

    #[test]
    fn holofote_troca_a_cada_8_batidas_sem_repetir() {
        let mut c = Choreo::default();
        let mut prev = None;
        for b in (0..80).step_by(8) {
            let g = run(&mut c, ChoreoMode::Holofote, 4, MusicIn { beat: b, ..Default::default() });
            let on = g.iter().position(|&x| x > 0.5).unwrap();
            assert_eq!(g.iter().filter(|&&x| x > 0.5).count(), 1);
            assert_ne!(Some(on), prev);
            prev = Some(on);
        }
    }

    #[test]
    fn dual_director_alterna_drops_e_respeita_mapping_desligado() {
        let mut d = DualDirector::default();
        assert_eq!(d.update(FocusMode::Mapping, false, Moment::Drop, false), Focus::Dj, "sem mapping é sempre o DJ");
        assert_eq!(d.update(FocusMode::Auto, true, Moment::Breakdown, false), Focus::Mapping);
        let a = d.update(FocusMode::Auto, true, Moment::Drop, false);
        assert_eq!(d.update(FocusMode::Auto, true, Moment::Drop, false), a, "o mesmo drop segura o foco");
        d.update(FocusMode::Auto, true, Moment::Groove, false);
        let b = d.update(FocusMode::Auto, true, Moment::Drop, false);
        assert_ne!(a, b, "drops seguidos alternam");
        assert_eq!(d.update(FocusMode::Auto, true, Moment::Breakdown, true), b, "travado segura o foco");
    }
}
