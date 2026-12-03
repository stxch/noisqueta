//! Tipos compartilhados do Pulso: temas, parâmetros (mesmas chaves do `index.html`),
//! barramento de sinais e configuração em JSON.

pub mod director;
pub mod fxmap;
pub mod genre;
pub mod library;
pub mod params;
pub mod presets;
pub mod room;
pub mod choreo;
pub mod wave;
pub mod share;
pub mod signals;
pub mod themes;
pub mod transition;

pub use params::{Params, ThemeParams};
pub use signals::Signals;
pub use themes::{ThemeDef, ThemeId, ORDER, THEMES};

/// Nome do produto (pasta de config, gravações, janelas). O código interno
/// continua `pulso-*`.
pub const APP_NAME: &str = "NOISQUETA";

/// Converte "#rrggbb" em RGB 0..1 (mesmo `hex()` do web). Cor inválida vira preto.
pub fn hex_rgb(h: &str) -> [f32; 3] {
    let b = h.as_bytes();
    if b.len() != 7 || b[0] != b'#' {
        return [0.0; 3];
    }
    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0) as f32 / 255.0;
    [c(1), c(3), c(5)]
}

/// RGB 0..1 para "#rrggbb".
pub fn rgb_hex(c: [f32; 3]) -> String {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", q(c[0]), q(c[1]), q(c[2]))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hex_roundtrip() {
        assert_eq!(hex_rgb("#ff0000"), [1.0, 0.0, 0.0]);
        assert_eq!(rgb_hex(hex_rgb("#b30000")), "#b30000");
        assert_eq!(hex_rgb("lixo"), [0.0; 3]);
    }
}
