//! Direção de câmeras: decide em qual câmera cortar, sempre no tempo da música.
//!
//! Cada câmera tem um papel (principal, controladora, público, secundária). A
//! direção olha o momento da música (groove, build-up, drop, breakdown) e:
//! - no groove corta a cada 16 ou 32 batidas, no tempo 1, alternando com peso
//!   pelo papel (a principal aparece mais);
//! - no build-up aproxima: prefere a controladora e a principal e corta mais
//!   rápido conforme a tensão sobe (8 → 4 batidas);
//! - no drop corta na hora para o plano mais aberto (público) e segura 8
//!   batidas;
//! - no breakdown fica num plano só, lento (32 batidas);
//! - nunca repete a mesma câmera seguida quando há outra; HOLD trava tudo.
//!
//! Determinística (sementes pela contagem de batidas), testável sem GPU.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// Plano geral do DJ (a câmera "de verdade" do set).
    #[default]
    Principal,
    /// Mãos na controladora.
    Ddj,
    /// Pista, de frente para o público.
    Publico,
    /// Detalhes, outros ângulos.
    Secundaria,
}

impl Role {
    pub const ALL: [Role; 4] = [Role::Principal, Role::Ddj, Role::Publico, Role::Secundaria];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            Role::Principal => "Principal",
            Role::Ddj => "Controladora",
            Role::Publico => "Público",
            Role::Secundaria => "Secundária",
        }
    }
}

/// Momento da música, como a direção enxerga.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Moment {
    #[default]
    Groove,
    BuildUp,
    /// Logo depois do drop (segura o plano aberto).
    Drop,
    Breakdown,
}

/// O que a direção sabe de cada câmera.
#[derive(Clone, Copy, Debug)]
pub struct CamInfo {
    pub role: Role,
    /// Mandando imagem agora.
    pub alive: bool,
}

pub struct Director {
    pub cur: usize,
    beats_since_cut: u32,
    next_cut: u32,
    drop_hold: u32,
    seed: u64,
    pub moment: Moment,
    /// Multiplica o intervalo entre cortes (perfil de gênero × ritmo do DJ).
    pub pace: f32,
    /// Plano do DJ: em que momentos cada papel pode entrar (papel × momento).
    pub plan: [[bool; 4]; 4],
}

impl Moment {
    pub const ALL: [Moment; 4] = [Moment::Groove, Moment::BuildUp, Moment::Drop, Moment::Breakdown];
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn label(self) -> &'static str {
        match self {
            Moment::Groove => "groove",
            Moment::BuildUp => "build-up",
            Moment::Drop => "drop",
            Moment::Breakdown => "breakdown",
        }
    }
}

impl Default for Director {
    fn default() -> Self {
        Self { cur: 0, beats_since_cut: 0, next_cut: 8, drop_hold: 0, seed: 0x5eed, moment: Moment::Groove, pace: 1.0, plan: [[true; 4]; 4] }
    }
}

fn mix(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51afd7ed558ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ceb9fe1a85ec53);
    x ^ (x >> 33)
}

impl Director {
    /// Momento da música a partir da tensão (0..1) e de quantas batidas se
    /// passaram desde o último drop.
    pub fn moment_of(tension: f32, beats_since_drop: u32) -> Moment {
        if beats_since_drop < 8 {
            Moment::Drop
        } else if tension > 0.35 {
            Moment::BuildUp
        } else if tension > 0.12 {
            Moment::Breakdown
        } else {
            Moment::Groove
        }
    }

    fn weight(role: Role, m: Moment) -> f32 {
        use Role::*;
        match (m, role) {
            (Moment::Groove, Principal) => 0.45,
            (Moment::Groove, Ddj) => 0.3,
            (Moment::Groove, Publico) => 0.15,
            (Moment::Groove, Secundaria) => 0.1,
            (Moment::BuildUp, Principal) => 0.35,
            (Moment::BuildUp, Ddj) => 0.5,
            (Moment::BuildUp, Publico) => 0.05,
            (Moment::BuildUp, Secundaria) => 0.1,
            (Moment::Drop, Publico) => 1.0,
            (Moment::Drop, Principal) => 0.6,
            (Moment::Drop, _) => 0.1,
            (Moment::Breakdown, Principal) => 0.7,
            (Moment::Breakdown, Secundaria) => 0.2,
            (Moment::Breakdown, _) => 0.05,
        }
    }

    /// Escolhe a próxima câmera (nunca a atual se houver outra viva).
    fn pick(&mut self, cams: &[CamInfo], m: Moment, beat: u64) -> Option<usize> {
        let alive: Vec<usize> = (0..cams.len()).filter(|&i| cams[i].alive).collect();
        if alive.is_empty() {
            return None;
        }
        let cands: Vec<usize> = if alive.len() > 1 { alive.iter().copied().filter(|&i| i != self.cur).collect() } else { alive.clone() };
        // plano do DJ: papel fora deste momento não entra (se ninguém puder, vale o peso normal)
        let allowed: Vec<usize> = cands.iter().copied().filter(|&i| self.plan[cams[i].role.index()][m.index()]).collect();
        let cands = if allowed.is_empty() { cands } else { allowed };
        let total: f32 = cands.iter().map(|&i| Self::weight(cams[i].role, m)).sum();
        let r = (mix(self.seed ^ beat.wrapping_mul(0x9e3779b97f4a7c15)) >> 11) as f32 / (1u64 << 53) as f32 * total;
        let mut acc = 0.0;
        for &i in &cands {
            acc += Self::weight(cams[i].role, m);
            if r <= acc {
                return Some(i);
            }
        }
        cands.last().copied()
    }

    fn interval(&self, m: Moment, tension: f32, beat: u64) -> u32 {
        match m {
            Moment::Groove => {
                if mix(beat ^ self.seed) % 3 == 0 {
                    32
                } else {
                    16
                }
            }
            Moment::BuildUp => {
                if tension > 0.6 {
                    4
                } else {
                    8
                }
            }
            Moment::Drop => 8,
            Moment::Breakdown => 32,
        }
    }

    /// Uma batida nova. `beat` = contagem total (do Link ou dos kicks); só
    /// corta no tempo 1 do compasso (beat múltiplo de 4), exceto no build-up
    /// avançado (2 batidas). Devolve a câmera nova quando corta.
    pub fn on_beat(&mut self, cams: &[CamInfo], tension: f32, beats_since_drop: u32, beat: u64, hold: bool) -> Option<usize> {
        self.moment = Self::moment_of(tension, beats_since_drop);
        self.beats_since_cut = self.beats_since_cut.saturating_add(1);
        // a câmera atual sumiu: corta já para outra viva
        if cams.get(self.cur).is_none_or(|c| !c.alive) {
            let n = self.pick(cams, self.moment, beat)?;
            return self.cut(n, beat, tension);
        }
        if hold {
            return None;
        }
        if self.drop_hold > 0 {
            self.drop_hold -= 1;
            return None;
        }
        let on_grid = beat % 4 == 0;
        if self.beats_since_cut >= self.next_cut && on_grid {
            let n = self.pick(cams, self.moment, beat)?;
            if n != self.cur {
                return self.cut(n, beat, tension);
            }
            self.beats_since_cut = 0;
        }
        None
    }

    /// Drop confirmado: corte seco para o plano mais aberto e segura 8 batidas.
    pub fn on_drop(&mut self, cams: &[CamInfo], beat: u64, hold: bool) -> Option<usize> {
        self.moment = Moment::Drop;
        if hold {
            return None;
        }
        let n = self.pick(cams, Moment::Drop, beat)?;
        self.drop_hold = 8;
        if n != self.cur {
            self.cur = n;
            self.beats_since_cut = 0;
            return Some(n);
        }
        None
    }

    /// Corte manual (tecla C ou botão): próxima câmera viva.
    pub fn manual_next(&mut self, cams: &[CamInfo]) -> Option<usize> {
        let n = cams.len();
        (1..=n).map(|k| (self.cur + k) % n).find(|&i| cams[i].alive).inspect(|&i| {
            self.cur = i;
            self.beats_since_cut = 0;
        })
    }

    pub fn set(&mut self, i: usize) {
        self.cur = i;
        self.beats_since_cut = 0;
    }

    fn cut(&mut self, n: usize, beat: u64, tension: f32) -> Option<usize> {
        self.cur = n;
        self.beats_since_cut = 0;
        self.next_cut = ((self.interval(self.moment, tension, beat) as f32 * self.pace.clamp(0.5, 3.0)).round() as u32).max(4);
        Some(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cams(roles: &[Role]) -> Vec<CamInfo> {
        roles.iter().map(|&role| CamInfo { role, alive: true }).collect()
    }

    #[test]
    fn groove_corta_so_no_tempo_1_e_nao_repete() {
        let c = cams(&[Role::Principal, Role::Ddj, Role::Publico]);
        let mut d = Director::default();
        let mut last = d.cur;
        let mut cuts = 0;
        for beat in 1..=256u64 {
            if let Some(n) = d.on_beat(&c, 0.0, 1000, beat, false) {
                assert_eq!(beat % 4, 0, "corte fora do tempo 1 (batida {beat})");
                assert_ne!(n, last, "repetiu a câmera");
                last = n;
                cuts += 1;
            }
        }
        // 256 batidas com cortes a cada 16 ou 32: entre 8 e 16 cortes
        assert!((7..=17).contains(&cuts), "cortes: {cuts}");
    }

    #[test]
    fn build_up_acelera_os_cortes() {
        let c = cams(&[Role::Principal, Role::Ddj]);
        let mut d = Director::default();
        let count = |d: &mut Director, t: f32| (1..=64u64).filter(|&b| d.on_beat(&c, t, 1000, b + 1000, false).is_some()).count();
        let calmo = count(&mut d, 0.0);
        let tenso = count(&mut d, 0.9);
        assert!(tenso > calmo * 2, "build-up {tenso} cortes vs groove {calmo}");
    }

    #[test]
    fn drop_vai_para_o_publico_e_segura() {
        let c = cams(&[Role::Principal, Role::Ddj, Role::Publico]);
        let mut d = Director::default();
        assert_eq!(d.on_drop(&c, 100, false), Some(2));
        for b in 101..109 {
            assert_eq!(d.on_beat(&c, 0.0, (b - 100) as u32, b, false), None, "segura depois do drop");
        }
    }

    #[test]
    fn hold_trava_e_camera_que_cai_e_trocada() {
        let mut c = cams(&[Role::Principal, Role::Ddj]);
        let mut d = Director::default();
        for b in 1..=64u64 {
            assert_eq!(d.on_beat(&c, 0.0, 1000, b, true), None);
        }
        c[0].alive = false;
        assert_eq!(d.on_beat(&c, 0.0, 1000, 65, true), Some(1), "câmera morta sai mesmo travado");
    }

    #[test]
    fn uma_camera_so_nunca_corta() {
        let c = cams(&[Role::Principal]);
        let mut d = Director::default();
        for b in 1..=64u64 {
            assert_eq!(d.on_beat(&c, 0.5, 1000, b, false), None);
        }
    }
}
