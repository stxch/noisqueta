//! Resolução interna dinâmica com histerese (T7).
//!
//! Olha o tempo de GPU dos últimos ~2,5 s. Se o p95 passa de 85% do
//! orçamento do quadro, desce um degrau (no máximo um a cada 2,5 s). Se fica
//! abaixo de 55% por 10 s seguidos, sobe um degrau. Degraus fixos para não
//! recriar texturas toda hora. Mexe só no render interno: o arquivo gravado
//! continua na resolução escolhida (a gravação escala o quadro).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub const STEPS: [f32; 5] = [1.0, 0.85, 0.75, 0.67, 0.5];

pub struct DynRes {
    step: usize,
    samples: VecDeque<(Instant, f32)>,
    last_change: Instant,
    calm_since: Option<Instant>,
}

impl DynRes {
    pub fn new(now: Instant) -> Self {
        Self { step: 0, samples: VecDeque::with_capacity(256), last_change: now, calm_since: None }
    }

    pub fn scale(&self) -> f32 {
        STEPS[self.step]
    }

    pub fn reset(&mut self, now: Instant) {
        self.step = 0;
        self.samples.clear();
        self.last_change = now;
        self.calm_since = None;
    }

    /// Um tempo de GPU (ms) com o orçamento do quadro (ms). Devolve `true`
    /// quando o degrau mudou.
    pub fn feed(&mut self, now: Instant, gpu_ms: f32, budget_ms: f32) -> bool {
        self.samples.push_back((now, gpu_ms));
        while self.samples.front().is_some_and(|(t, _)| now.duration_since(*t) > Duration::from_millis(2500)) {
            self.samples.pop_front();
        }
        if self.samples.len() < 8 {
            return false;
        }
        let mut v: Vec<f32> = self.samples.iter().map(|s| s.1).collect();
        let i = ((v.len() - 1) as f32 * 0.95).round() as usize;
        v.select_nth_unstable_by(i, |a, b| a.total_cmp(b));
        let p95 = v[i];
        let since_change = now.duration_since(self.last_change);
        if p95 > budget_ms * 0.85 {
            self.calm_since = None;
            if since_change >= Duration::from_millis(2500) && self.step + 1 < STEPS.len() {
                self.step += 1;
                self.last_change = now;
                self.samples.clear();
                return true;
            }
        } else if p95 < budget_ms * 0.55 {
            let calm = *self.calm_since.get_or_insert(now);
            if now.duration_since(calm) >= Duration::from_secs(10) && since_change >= Duration::from_secs(10) && self.step > 0 {
                self.step -= 1;
                self.last_change = now;
                self.calm_since = None;
                self.samples.clear();
                return true;
            }
        } else {
            self.calm_since = None;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desce_rapido_sobe_devagar_sem_pingue_pongue() {
        let t0 = Instant::now();
        let mut d = DynRes::new(t0);
        let budget = 33.3;
        let mut t = t0;
        let mut changes = 0;
        // 10 s pesados (30 ms): desce degraus, no máximo um a cada 2,5 s
        for _ in 0..300 {
            t += Duration::from_millis(33);
            if d.feed(t, 30.0, budget) {
                changes += 1;
            }
        }
        assert!(d.scale() < 1.0 && changes <= 4, "{} {}", d.scale(), changes);
        // carga média (60% do orçamento): depois que a janela esvazia do pico, fica parado
        for _ in 0..100 {
            t += Duration::from_millis(33);
            d.feed(t, 20.0, budget);
        }
        let low = d.scale();
        for _ in 0..600 {
            t += Duration::from_millis(33);
            assert!(!d.feed(t, 20.0, budget));
        }
        assert_eq!(d.scale(), low);
        // leve por 15 s (a janela leva 2,5 s para esvaziar, depois 10 s calmo): sobe um degrau só
        let mut ups = 0;
        for _ in 0..455 {
            t += Duration::from_millis(33);
            if d.feed(t, 8.0, budget) {
                ups += 1;
            }
        }
        assert_eq!(ups, 1);
        assert!(d.scale() > low);
    }
}
