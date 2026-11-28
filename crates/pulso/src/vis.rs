//! Estado visual por quadro (partes do `analyze()`/`frame()` do web que dependem
//! dos parâmetros) e montagem dos uniforms, igual ao `drawTheme`/`render` do web.

use pulso_core::{hex_rgb, Signals, ThemeParams};
use pulso_render::{OutUniforms, ThemeUniforms};

#[derive(Clone, Copy, Debug, Default)]
pub struct Vis {
    /// `visT` do web: tempo dos visuais (acelera com o TEMPO da FLX4 na fase 4).
    pub t: f32,
    pub hue: f32,
    pub rot: f32,
    pub(crate) last_beat_count: u32,
    pub(crate) started: bool,
}

impl Vis {
    /// Avança um quadro; devolve quantos kicks novos chegaram desde o último.
    pub fn update(&mut self, dt: f32, s: &Signals, p: &ThemeParams) -> u32 {
        if !self.started {
            self.started = true;
            self.last_beat_count = s.beat_count;
        }
        // onBeat: S.hue += .05*(.3+P.solar) a cada kick
        let new_beats = s.beat_count.wrapping_sub(self.last_beat_count).min(8);
        self.last_beat_count = s.beat_count;
        self.hue += new_beats as f32 * 0.05 * (0.3 + p.solar);
        self.hue += dt * (0.02 + 0.12 * s.mid);
        self.rot += dt * p.spin * (0.15 + 0.9 * s.mid);
        self.t += dt; // * MS.timeScale (fase 4)
        // mantém os acumuladores pequenos para não perder precisão em sets longos
        self.hue = self.hue.rem_euclid(1.0);
        self.rot = self.rot.rem_euclid(6283.18);
        self.t = self.t.rem_euclid(3600.0 * 24.0);
        new_beats
    }

    pub fn theme_uniforms(&self, s: &Signals, p: &ThemeParams, mirror_cam: bool) -> ThemeUniforms {
        let c = |h: &str| {
            let v = hex_rgb(h);
            [v[0], v[1], v[2], 1.0]
        };
        ThemeUniforms {
            mir: if mirror_cam { 1.0 } else { 0.0 },
            t: self.t % 3600.0,
            b: s.bass,
            m: s.mid,
            h: s.high,
            beat: s.beat,
            sn: s.sn,
            sc: (s.sn_count % 997) as f32,
            bc: (s.beat_count % 1000) as f32,
            hue: self.hue % 1.0,
            rot: self.rot % 6283.18,
            zoom: p.zoom,
            warp: p.warp,
            rgb: p.rgb,
            glitch: p.glitch,
            solar: p.solar,
            mix: p.mix,
            trail: p.trail.min(0.97), // + MS.trailB (fase 4)
            kal: p.kal,
            cb: c(&p.c_b),
            cm: c(&p.c_m),
            ch: c(&p.c_h),
            ..Default::default()
        }
    }

    pub fn out_uniforms(&self, s: &Signals, p: &ThemeParams) -> OutUniforms {
        let (cb, cm, ch) = (hex_rgb(&p.c_b), hex_rgb(&p.c_m), hex_rgb(&p.c_h));
        let sum = s.bass + s.mid + s.high + 1e-3;
        let tint = [0, 1, 2].map(|i| (cb[i] * s.bass + cm[i] * s.mid + ch[i] * s.high) / sum);
        let bps = if s.bpm > 0.0 { s.bpm } else { 126.0 } / 60.0;
        OutUniforms {
            // flash limitado (fotossensibilidade): no máximo 0,6 × 0,6 do branco
            flash: p.flash.min(0.6) * s.beat * 0.6,
            con: p.contrast.max(-0.6),
            gr: p.grain,
            b2: s.bass.min(1.0),
            h2: s.high.min(1.0),
            t2: self.t % 3600.0,
            rate: (bps / 1.0).clamp(0.25, 8.0),
            tint: [tint[0], tint[1], tint[2], 1.0],
            ..Default::default()
        }
    }
}
