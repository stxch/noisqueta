//! Perfis e códigos para compartilhar.
//!
//! Um **perfil** é o "jeito" do DJ: tema e ajustes, estilo do set, efeitos dos
//! pads/Beat FX, plano das câmeras, blocos, gênero e transições. Fica salvo
//! com nome em `%APPDATA%\NOISQUETA\perfis\<nome>.json` e vira um código de
//! texto (`NQT1:…`) para colar no Discord/WhatsApp. Não leva o que é da
//! máquina (áudio, monitor, webcams, playlist, pastas).
//!
//! Um preset de tema também vira código (`NQT1P:…`).

use crate::fxmap::FxMap;
use crate::params::{BlocksConfig, Params, StyleConfig, ThemeParams};
use crate::presets::NamedPreset;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub nome: String,
    pub theme: String,
    pub ajustes: ThemeParams,
    pub style: StyleConfig,
    pub fxmap: FxMap,
    pub cam_plan: [[bool; 4]; 4],
    pub cam_pace: f32,
    pub spin_secondary: bool,
    pub blocks: BlocksConfig,
    pub genre: String,
    pub tr_mode: String,
    pub tr_dur: u32,
    pub tr_auto: u32,
}

impl Default for Profile {
    fn default() -> Self {
        Profile::from_params(&Params::default(), "")
    }
}

impl Profile {
    pub fn from_params(p: &Params, nome: &str) -> Self {
        Self {
            nome: nome.trim().chars().take(40).collect(),
            theme: p.theme.clone(),
            ajustes: p.cur.clone(),
            style: p.style.clone(),
            fxmap: p.fxmap.clone(),
            cam_plan: p.cams.plan,
            cam_pace: p.cams.pace,
            spin_secondary: p.cams.spin_secondary,
            blocks: p.blocks.clone(),
            genre: p.genre.clone(),
            tr_mode: p.tr_mode.clone(),
            tr_dur: p.tr_dur,
            tr_auto: p.tr_auto,
        }
    }

    /// Aplica por cima da config (o que é da máquina fica).
    pub fn apply(&self, p: &mut Params) {
        if crate::themes::ThemeId::from_key(&self.theme).is_some() {
            p.theme = self.theme.clone();
            p.store.insert(self.theme.clone(), self.ajustes.clone());
            p.cur = self.ajustes.clone();
        }
        p.style = self.style.clone();
        p.fxmap = self.fxmap.clone();
        p.cams.plan = self.cam_plan;
        p.cams.pace = self.cam_pace;
        p.cams.spin_secondary = self.spin_secondary;
        p.blocks = self.blocks.clone();
        p.genre = self.genre.clone();
        p.tr_mode = self.tr_mode.clone();
        p.tr_dur = self.tr_dur;
        p.tr_auto = self.tr_auto;
    }

    pub fn to_code(&self) -> String {
        format!("NQT1:{}", b64_encode(serde_json::to_string(self).unwrap_or_default().as_bytes()))
    }

    pub fn from_code(s: &str) -> Result<Self, String> {
        let body = s.trim().strip_prefix("NQT1:").ok_or("não é um código de perfil (começa com NQT1:)")?;
        let bytes = b64_decode(body).ok_or("código incompleto ou corrompido")?;
        serde_json::from_slice(&bytes).map_err(|e| format!("código inválido: {e}"))
    }
}

/// Preset de um tema como código.
#[derive(Serialize, Deserialize)]
struct PresetCode {
    tema: String,
    #[serde(flatten)]
    p: NamedPreset,
}

pub fn preset_code(theme: &str, p: &NamedPreset) -> String {
    let c = PresetCode { tema: theme.into(), p: p.clone() };
    format!("NQT1P:{}", b64_encode(serde_json::to_string(&c).unwrap_or_default().as_bytes()))
}

/// Cola um código de preset: entra na lista do tema dele. Devolve (tema, nome).
pub fn import_preset_code(p: &mut Params, s: &str) -> Result<(String, String), String> {
    let body = s.trim().strip_prefix("NQT1P:").ok_or("não é um código de preset (começa com NQT1P:)")?;
    let bytes = b64_decode(body).ok_or("código incompleto ou corrompido")?;
    let c: PresetCode = serde_json::from_slice(&bytes).map_err(|e| format!("código inválido: {e}"))?;
    if crate::themes::ThemeId::from_key(&c.tema).is_none() {
        return Err(format!("tema {} não existe nesta versão", c.tema));
    }
    let list = p.presets.entry(c.tema.clone()).or_default();
    let name = c.p.name.clone();
    match list.iter_mut().find(|x| x.name == name) {
        Some(x) => *x = c.p,
        None => list.push(c.p),
    }
    Ok((c.tema, name))
}

// ---- perfis em disco ----

pub fn profiles_dir() -> PathBuf {
    Params::config_path().parent().map(|d| d.join("perfis")).unwrap_or_else(|| PathBuf::from("perfis"))
}

fn file_name(nome: &str) -> String {
    let s: String = nome.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
    format!("{}.json", s.trim())
}

pub fn save_profile(pr: &Profile) -> Result<(), String> {
    if pr.nome.trim().is_empty() {
        return Err("dê um nome ao perfil".into());
    }
    let d = profiles_dir();
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(pr).map_err(|e| e.to_string())?;
    std::fs::write(d.join(file_name(&pr.nome)), json).map_err(|e| e.to_string())
}

pub fn list_profiles() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(profiles_dir())
        .map(|r| r.filter_map(|e| e.ok()).filter_map(|e| e.path().file_stem().map(|s| s.to_string_lossy().to_string())).collect())
        .unwrap_or_default();
    v.sort();
    v
}

pub fn load_profile(nome: &str) -> Result<Profile, String> {
    let s = std::fs::read_to_string(profiles_dir().join(file_name(nome))).map_err(|e| e.to_string())?;
    serde_json::from_str(&s).map_err(|e| e.to_string())
}

pub fn delete_profile(nome: &str) {
    let _ = std::fs::remove_file(profiles_dir().join(file_name(nome)));
}

// ---- base64 url-safe sem enchimento ----

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn b64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len() * 4 / 3 + 4);
    for ch in data.chunks(3) {
        let n = (ch[0] as u32) << 16 | (*ch.get(1).unwrap_or(&0) as u32) << 8 | *ch.get(2).unwrap_or(&0) as u32;
        for i in 0..=ch.len() {
            out.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes().filter(|c| !c.is_ascii_whitespace()) {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            b'=' => continue,
            _ => return None,
        } as u32;
        acc = (acc << 6 | v) & 0xFFFF;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codigo_do_perfil_vai_e_volta() {
        let mut p = Params::default();
        p.style.clima = -0.7;
        p.cams.plan[2][0] = false;
        p.cams.pace = 0.6;
        let pr = Profile::from_params(&p, "galpão escuro");
        let code = pr.to_code();
        assert!(code.starts_with("NQT1:"));
        let back = Profile::from_code(&code).unwrap();
        assert_eq!(back, pr);
        let mut q = Params::default();
        back.apply(&mut q);
        assert_eq!(q.style.clima, -0.7);
        assert!(!q.cams.plan[2][0]);
        for n in 0..10 {
            let d: Vec<u8> = (0..n).map(|i| (i * 37) as u8).collect();
            assert_eq!(b64_decode(&b64_encode(&d)).unwrap(), d);
        }
    }
}
