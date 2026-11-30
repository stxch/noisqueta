//! Estilo do set: poucos controles que valem para qualquer tema (clima,
//! paleta, velocidade, intensidade, densidade, flash). Aplicados por cima dos
//! uniforms de cada quadro, sem mexer nos ajustes guardados de cada tema.

use pulso_core::hex_rgb;
use pulso_core::params::StyleConfig;
use pulso_render::{OutUniforms, ThemeUniforms};

/// Paletas globais: nome e as três cores (sombra, meio, brilho).
pub const PALETTES: [(&str, [&str; 3]); 9] = [
    ("Lilás NQT", ["#0a120c", "#6e4f7a", "#ecc8f2"]),
    ("Galpão", ["#060606", "#5a5a5a", "#f0f0f0"]),
    ("Sódio", ["#080503", "#8a4a10", "#ffb347"]),
    ("Fósforo", ["#020803", "#1e7a34", "#9dff8a"]),
    ("Ultravioleta", ["#05020c", "#4a1f9e", "#c9a6ff"]),
    ("Gelo", ["#03060a", "#2f5f86", "#cfe9ff"]),
    ("Darkroom", ["#070202", "#6b1a1a", "#e8b0a8"]),
    ("Ácido", ["#030502", "#3d6b0c", "#d8ff3a"]),
    ("Concreto", ["#0b0b0a", "#7a7468", "#e6dfcf"]),
];

/// Estilos prontos.
pub fn presets() -> Vec<(&'static str, StyleConfig)> {
    let s = |clima: f32, palette: &str, speed: f32, intensity: f32, density: f32, flash: f32| StyleConfig {
        clima,
        palette: palette.into(),
        speed,
        intensity,
        density,
        flash,
    };
    vec![
        ("Neutro", StyleConfig::default()),
        ("Galpão", s(-0.8, "Galpão", 0.7, 1.0, 0.6, 0.4)),
        ("Hipnótico", s(-0.4, "Ultravioleta", 0.5, 0.7, 0.5, 0.2)),
        ("Pressão", s(-0.5, "Sódio", 1.0, 1.4, 0.9, 0.6)),
        ("Baile", s(0.8, "", 1.4, 1.3, 1.3, 1.0)),
        ("Xerox P&B", s(-1.0, "Galpão", 1.0, 1.2, 1.2, 0.8)),
        ("Lilás NQT", s(-0.3, "Lilás NQT", 0.9, 1.0, 1.0, 0.6)),
    ]
}

fn sat(c: [f32; 4], k: f32, bright: f32) -> [f32; 4] {
    let l = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
    let f = |x: f32| ((l + (x - l) * k) * bright).clamp(0.0, 1.0);
    [f(c[0]), f(c[1]), f(c[2]), c[3]]
}

/// Aplica o estilo aos uniforms do quadro.
pub fn apply(s: &StyleConfig, tu: &mut ThemeUniforms, ou: &mut OutUniforms) {
    if let Some((_, cols)) = PALETTES.iter().find(|(n, _)| *n == s.palette) {
        let c = |h: &str| {
            let v = hex_rgb(h);
            [v[0], v[1], v[2], 1.0]
        };
        tu.cb = c(cols[0]);
        tu.cm = c(cols[1]);
        tu.ch = c(cols[2]);
    }
    // clima: dark tira saturação e afunda as sombras; colorido satura e abre
    let cl = s.clima.clamp(-1.0, 1.0);
    let k = 1.0 + cl * 0.6;
    tu.cb = sat(tu.cb, k, 1.0 + cl.min(0.0) * 0.6);
    tu.cm = sat(tu.cm, k, 1.0 + cl * 0.15);
    tu.ch = sat(tu.ch, k, 1.0);
    ou.con += -cl.min(0.0) * 0.15;
    ou.tint = sat(ou.tint, k, 1.0);
    // intensidade: força das deformações e dos impactos
    let i = s.intensity.clamp(0.0, 2.0);
    tu.zoom *= i;
    tu.warp *= i;
    ou.boom *= i.min(1.5);
    // densidade: agudo, grão e glitch
    let d = s.density.clamp(0.0, 2.0);
    tu.rgb *= d;
    tu.glitch = (tu.glitch * d).min(1.0);
    ou.gr *= d;
    // flash: só abaixo do que já existe (o limitador de segurança segue por cima)
    let f = s.flash.clamp(0.0, 1.0);
    ou.flash *= f;
    ou.boom *= 0.5 + 0.5 * f;
}
