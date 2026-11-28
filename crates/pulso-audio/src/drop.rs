//! Detecção de drop por áudio (substitui a informação de frases do Rekordbox).
//!
//! Heurística, por passo de análise:
//! - o grave é medido como **potência linear** da faixa 30–160 Hz em dB (na escala
//!   do AnalyserNode um riser de ruído "parece" grave; em potência linear o kick
//!   se destaca de um ruído espalhado pelo espectro todo);
//! - `ref_db`: o grave "normal" da faixa (média lenta, só fora do breakdown);
//! - breakdown: grave de curto prazo mais de 12 dB abaixo da referência;
//! - tensão: cresce com o tempo de breakdown (depois de 2 s) e mais rápido quando
//!   médio/agudo sobem (riser) ou a caixa acelera (rolo de build-up);
//! - drop: kick voltando a menos de 6 dB da referência depois de pelo menos 3 s
//!   de breakdown. Breaks curtos (um compasso sem kick) não contam.

#[derive(Clone, Debug)]
pub struct DropDetector {
    fast_p: f32,
    slow_p: f32,
    ref_db: f32,
    fast_hm: f32,
    slow_hm: f32,
    in_break: bool,
    break_t: f32,
    build: f32,
    sn_rate: f32,
    last_sn_count: u32,
    pub tension: f32,
    pub drops: u32,
    warm: f32,
}

impl Default for DropDetector {
    fn default() -> Self {
        Self {
            fast_p: 0.0,
            slow_p: 0.0,
            ref_db: -200.0,
            fast_hm: 0.0,
            slow_hm: 0.0,
            in_break: false,
            break_t: 0.0,
            build: 0.0,
            sn_rate: 0.0,
            last_sn_count: 0,
            tension: 0.0,
            drops: 0,
            warm: 0.0,
        }
    }
}

const MIN_BREAK: f32 = 3.0;
const BREAK_DB: f32 = 12.0;
const BACK_DB: f32 = 6.0;
/// Abaixo disso não há grave para servir de referência (silêncio, intro).
const MIN_REF_DB: f32 = -75.0;

fn db(p: f32) -> f32 {
    10.0 * (p + 1e-20).log10()
}

impl DropDetector {
    /// `raw`: bandas brutas (grave, médio, agudo, caixa); `bass_pow`: potência linear
    /// do grave; `kick`: houve kick neste passo.
    pub fn step(&mut self, raw: [f32; 4], bass_pow: f32, dt: f32, kick: bool, sn_count: u32) {
        let ema = |v: &mut f32, x: f32, tau: f32| *v += (x - *v) * (1.0 - (-dt / tau).exp());
        let hm = raw[1] + raw[2];
        ema(&mut self.fast_p, bass_pow, 0.35);
        ema(&mut self.slow_p, bass_pow, 6.0);
        ema(&mut self.fast_hm, hm, 0.5);
        ema(&mut self.slow_hm, hm, 6.0);
        self.warm += dt;
        let new_sn = sn_count.wrapping_sub(self.last_sn_count).min(8);
        self.last_sn_count = sn_count;
        self.sn_rate *= (-dt / 1.5).exp();
        self.sn_rate += new_sn as f32 / 1.5;

        let (fast_db, slow_db, inst_db) = (db(self.fast_p), db(self.slow_p), db(bass_pow));
        if !self.in_break {
            // referência só com música "cheia"; sobe rápido, desce devagar
            let tau = if slow_db > self.ref_db { 1.0 } else { 20.0 };
            if self.ref_db < -150.0 {
                self.ref_db = slow_db;
            } else {
                ema(&mut self.ref_db, slow_db, tau);
            }
        }
        let has_ref = self.warm > 4.0 && self.ref_db > MIN_REF_DB;
        // o grave voltando forte encerra o breakdown na hora (não espera a média nem o
        // detector de kick, que se adapta ao ruído do breakdown e demora a reagir)
        let kick_back = self.in_break && inst_db > self.ref_db - BACK_DB && (kick || self.break_t >= MIN_BREAK);
        let low = has_ref && fast_db < self.ref_db - BREAK_DB && !kick_back;

        if low {
            if !self.in_break {
                self.in_break = true;
                self.break_t = 0.0;
                self.build = 0.0;
            }
            self.break_t += dt;
            if self.fast_hm > self.slow_hm * 1.08 {
                self.build += dt; // riser
            }
            if self.sn_rate > 3.0 {
                self.build += dt * 1.5; // rolo de caixa
            }
        } else if self.in_break {
            if kick_back || fast_db > self.ref_db - BACK_DB {
                if self.break_t >= MIN_BREAK {
                    self.drops = self.drops.wrapping_add(1);
                }
                self.in_break = false;
                self.break_t = 0.0;
                self.build = 0.0;
            } else if fast_db > self.ref_db - BREAK_DB && self.break_t < MIN_BREAK {
                // voltou sem força e o break foi curto: não era breakdown
                self.in_break = false;
                self.break_t = 0.0;
            }
        }

        let target = if self.in_break { ((self.break_t - 2.0) / 8.0 + self.build / 6.0).clamp(0.0, 1.0) } else { 0.0 };
        // tensão sobe devagar e cai rápido no drop
        let tau = if target > self.tension { 0.8 } else { 0.15 };
        ema(&mut self.tension, target, tau);
    }

    pub fn in_breakdown(&self) -> bool {
        self.in_break && self.break_t >= MIN_BREAK
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Simula a 200 passos/s: kicks a 128 BPM (ou só um grave residual), médio/agudo e caixa.
    fn sim(d: &mut DropDetector, secs: f32, kicks: bool, hm_ramp: (f32, f32), snare_hz: f32) -> Vec<(f32, u32)> {
        let dt = 1.0 / 200.0;
        let period = 60.0 / 128.0;
        let mut out = vec![];
        let mut sn = d.last_sn_count;
        let mut next_sn = 0.0;
        let n = (secs / dt) as usize;
        for i in 0..n {
            let t = i as f32 * dt;
            let ph = t % period;
            let kick = kicks && ph < dt;
            // potência do grave: kick ~1e-3 no pico, residual 30 dB abaixo
            let p = if kicks { 1e-3 * (0.2 + (-ph * 8.0).exp()) } else { 1e-6 };
            let hm = hm_ramp.0 + (hm_ramp.1 - hm_ramp.0) * (t / secs);
            if snare_hz > 0.0 && t >= next_sn {
                sn += 1;
                next_sn = t + 1.0 / snare_hz;
            }
            d.step([0.5, hm * 0.5, hm * 0.5, 0.1], p, dt, kick, sn);
            out.push((d.tension, d.drops));
        }
        out
    }

    #[test]
    fn breakdown_com_buildup_e_drop() {
        let mut d = DropDetector::default();
        sim(&mut d, 16.0, true, (0.4, 0.4), 2.0);
        assert_eq!(d.drops, 0);
        let br = sim(&mut d, 8.0, false, (0.3, 0.8), 6.0); // riser + rolo de caixa
        let peak = br.iter().map(|x| x.0).fold(0.0, f32::max);
        assert!(peak > 0.6, "tensão no build-up {peak}");
        assert!(d.in_breakdown());
        let after = sim(&mut d, 1.0, true, (0.5, 0.5), 2.0);
        let when = after.iter().position(|x| x.1 == 1).expect("drop não detectado");
        assert!(when as f32 / 200.0 < 0.05, "drop detectado {} ms depois do kick voltar", when * 5);
        assert!(d.tension < 0.2, "tensão cai no drop");
    }

    #[test]
    fn musica_continua_nao_tem_drop() {
        let mut d = DropDetector::default();
        let r = sim(&mut d, 60.0, true, (0.4, 0.6), 2.0);
        assert_eq!(d.drops, 0);
        assert!(r.iter().all(|x| x.0 < 0.05));
    }

    #[test]
    fn break_curto_nao_e_drop() {
        let mut d = DropDetector::default();
        sim(&mut d, 16.0, true, (0.4, 0.4), 2.0);
        sim(&mut d, 1.5, false, (0.4, 0.4), 2.0); // um compasso sem kick
        sim(&mut d, 4.0, true, (0.4, 0.4), 2.0);
        assert_eq!(d.drops, 0);
    }

    #[test]
    fn silencio_no_comeco_nao_e_drop() {
        let mut d = DropDetector::default();
        let dt = 1.0 / 200.0;
        for _ in 0..2000 {
            d.step([0.0; 4], 0.0, dt, false, 0); // 10 s de silêncio total
        }
        sim(&mut d, 4.0, true, (0.4, 0.4), 2.0);
        assert_eq!(d.drops, 0, "intro sem grave não tem referência");
    }
}
