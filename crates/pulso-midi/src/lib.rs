//! DDJ-FLX4 por MIDI: preset embutido, lógica (porte do módulo do web) e entrada midir.

pub mod input;
pub mod preset;
pub mod state;

pub use input::MidiIn;
pub use preset::{Ctl, Preset, Shape};
pub use state::{Controller, Effect, Ms};

/// Arquivo `pulso-ddj-flx4.json` (mesmo formato do web).
pub fn export_json(c: &Controller, xf_themes: bool, xf_a: &str, xf_b: &str) -> String {
    let v = serde_json::json!({
        "formato": "pulso-ddj-flx4",
        "versao": 1,
        "aprendidos": c.preset.learned_json(),
        "crossfaderTemas": xf_themes,
        "esquerda": xf_a,
        "direita": xf_b,
    });
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

/// Lê o `pulso-ddj-flx4.json`. Devolve (aprendidos, crossfaderTemas, esquerda, direita).
pub fn import_json(s: &str) -> Result<(serde_json::Value, Option<bool>, Option<String>, Option<String>), String> {
    let j: serde_json::Value = serde_json::from_str(s).map_err(|e| e.to_string())?;
    if j["formato"] != "pulso-ddj-flx4" {
        return Err("arquivo de outro formato".into());
    }
    Ok((
        j["aprendidos"].clone(),
        j["crossfaderTemas"].as_bool(),
        j["esquerda"].as_str().map(String::from),
        j["direita"].as_str().map(String::from),
    ))
}
