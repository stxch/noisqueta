//! Performance Guard (T9): quando o quadro não cabe no tempo mesmo com a
//! resolução no mínimo, corta o que é secundário, em degraus, antes de a
//! gravação perder quadros ou o computador engasgar (o Rekordbox vem primeiro).
//!
//! Níveis:
//! 0. Normal.
//! 1. Otimização: painel a 10 fps, preview no celular pausado.
//! 2. Proteção: transição com o tema antigo congelado, sem caleidoscópio,
//!    sem movimento de câmera entre cortes.
//! 3. Emergência: troca de tema vira corte seco, painel a 5 fps.
//!
//! Sobe um nível por janela de 5 s ruim; desce um nível depois de 30 s bons.

use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default)]
pub struct Window {
    /// p95 do intervalo entre quadros (ms).
    pub interval_p95: f32,
    /// Orçamento do quadro (ms).
    pub budget: f32,
    /// Quadros da gravação descartados nesta janela.
    pub rec_dropped: u64,
    /// Quadros que a gravação deveria ter recebido nesta janela.
    pub rec_expected: u64,
    /// A resolução dinâmica já está no mínimo (ou desligada).
    pub res_at_floor: bool,
}

pub struct Guard {
    pub level: u8,
    good_since: Option<Instant>,
}

impl Default for Guard {
    fn default() -> Self {
        Self { level: 0, good_since: None }
    }
}

impl Guard {
    pub fn label(&self) -> &'static str {
        match self.level {
            0 => "normal",
            1 => "otimização",
            2 => "proteção",
            _ => "emergência",
        }
    }

    /// Uma janela de 5 s. Devolve `true` se o nível mudou.
    pub fn feed(&mut self, now: Instant, w: Window) -> bool {
        let late = w.interval_p95 > w.budget * 1.25;
        let drop_rate = if w.rec_expected > 0 { w.rec_dropped as f32 / w.rec_expected as f32 } else { 0.0 };
        let bad = (late && w.res_at_floor) || drop_rate > 0.02;
        if bad {
            self.good_since = None;
            if self.level < 3 {
                self.level += 1;
                return true;
            }
        } else {
            let g = *self.good_since.get_or_insert(now);
            if self.level > 0 && now.duration_since(g) >= Duration::from_secs(30) {
                self.level -= 1;
                self.good_since = Some(now);
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sobe_com_atraso_e_desce_devagar() {
        let mut g = Guard::default();
        let t0 = Instant::now();
        let bad = Window { interval_p95: 50.0, budget: 33.3, res_at_floor: true, ..Default::default() };
        let ok = Window { interval_p95: 33.4, budget: 33.3, res_at_floor: false, ..Default::default() };
        // atrasado mas a resolução ainda pode descer: o Guard espera
        assert!(!g.feed(t0, Window { res_at_floor: false, ..bad }));
        assert!(g.feed(t0, bad));
        assert!(g.feed(t0 + Duration::from_secs(5), bad));
        assert_eq!(g.level, 2);
        // gravação perdendo quadros também sobe
        assert!(g.feed(t0 + Duration::from_secs(10), Window { rec_dropped: 10, rec_expected: 150, ..ok }));
        assert_eq!(g.level, 3);
        // 30 s bons para descer um nível
        let mut t = t0 + Duration::from_secs(15);
        let mut downs = 0;
        for _ in 0..7 {
            t += Duration::from_secs(5);
            if g.feed(t, ok) {
                downs += 1;
            }
        }
        assert_eq!(downs, 1);
        assert_eq!(g.level, 2);
    }
}
