//! Presets por tema: ajustes com nome (cores, reações, efeitos) que dá para
//! salvar, chamar no set e levar para outro computador (`pulso-presets.json`).

use crate::params::{Params, ThemeParams};
use crate::themes::{ThemeId, ORDER};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NamedPreset {
    pub name: String,
    #[serde(flatten)]
    pub p: ThemeParams,
}

/// Presets de todos os temas: chave do tema -> lista em ordem de criação.
pub type PresetMap = BTreeMap<String, Vec<NamedPreset>>;

fn clean_name(name: &str) -> Option<String> {
    let n = name.trim();
    (!n.is_empty()).then(|| n.chars().take(40).collect())
}

/// Salva os ajustes atuais do tema atual com um nome (substitui se já existir).
pub fn save_current(p: &mut Params, name: &str) -> Option<String> {
    let name = clean_name(name)?;
    let key = p.theme_id().key().to_string();
    let cur = p.cur.clone();
    let list = p.presets.entry(key).or_default();
    match list.iter_mut().find(|x| x.name == name) {
        Some(x) => x.p = cur,
        None => list.push(NamedPreset { name: name.clone(), p: cur }),
    }
    Some(name)
}

/// Aplica um preset do tema atual (os ajustes passam a valer e ficam salvos no tema).
pub fn apply(p: &mut Params, name: &str) -> bool {
    let key = p.theme_id().key();
    let Some(np) = p.presets.get(key).and_then(|l| l.iter().find(|x| x.name == name)).cloned() else { return false };
    p.cur = np.p;
    true
}

pub fn delete(p: &mut Params, name: &str) {
    let key = p.theme_id().key().to_string();
    if let Some(l) = p.presets.get_mut(&key) {
        l.retain(|x| x.name != name);
        if l.is_empty() {
            p.presets.remove(&key);
        }
    }
}

pub fn names(p: &Params, t: ThemeId) -> Vec<String> {
    p.presets.get(t.key()).map(|l| l.iter().map(|x| x.name.clone()).collect()).unwrap_or_default()
}

#[derive(Serialize, Deserialize)]
struct File {
    formato: String,
    versao: u32,
    temas: PresetMap,
}

pub fn export_json(p: &Params) -> String {
    serde_json::to_string_pretty(&File { formato: "pulso-presets".into(), versao: 1, temas: p.presets.clone() }).unwrap_or_default()
}

/// Junta os presets de um `pulso-presets.json` aos atuais (mesmo nome = substitui).
/// Devolve quantos entraram.
pub fn import_json(p: &mut Params, s: &str) -> Result<usize, String> {
    let f: File = serde_json::from_str(s).map_err(|e| format!("arquivo inválido: {e}"))?;
    if f.formato != "pulso-presets" {
        return Err("arquivo de outro formato".into());
    }
    let mut n = 0;
    for (key, list) in f.temas {
        if !ORDER.iter().any(|t| t.key() == key) {
            continue; // tema que não existe nesta versão
        }
        let dst = p.presets.entry(key).or_default();
        for np in list {
            let Some(name) = clean_name(&np.name) else { continue };
            match dst.iter_mut().find(|x| x.name == name) {
                Some(x) => x.p = np.p,
                None => dst.push(NamedPreset { name, p: np.p }),
            }
            n += 1;
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn salvar_aplicar_apagar() {
        let mut p = Params::default();
        p.cur.zoom = 1.4;
        p.cur.c_m = "#00ff00".into();
        assert_eq!(save_current(&mut p, "  hard techno  ").as_deref(), Some("hard techno"));
        p.cur.zoom = 0.1;
        assert!(apply(&mut p, "hard techno"));
        assert_eq!(p.cur.zoom, 1.4);
        assert_eq!(p.cur.c_m, "#00ff00");
        assert_eq!(names(&p, ThemeId::Xerox), vec!["hard techno"]);
        assert!(names(&p, ThemeId::Psy).is_empty(), "preset é do tema");
        delete(&mut p, "hard techno");
        assert!(p.presets.is_empty());
        assert!(save_current(&mut p, "   ").is_none());
    }

    #[test]
    fn mesmo_nome_substitui() {
        let mut p = Params::default();
        save_current(&mut p, "a");
        p.cur.glitch = 0.9;
        save_current(&mut p, "a");
        assert_eq!(p.presets["xerox"].len(), 1);
        assert_eq!(p.presets["xerox"][0].p.glitch, 0.9);
    }

    #[test]
    fn exportar_importar() {
        let mut a = Params::default();
        save_current(&mut a, "minimal");
        a.apply_theme(ThemeId::Simas);
        a.cur.solar = 0.8;
        save_current(&mut a, "chapado");
        let json = export_json(&a);
        assert!(json.contains("\"pulso-presets\"") && json.contains("\"cB\""), "mesmas chaves do web nos ajustes");
        let mut b = Params::default();
        assert_eq!(import_json(&mut b, &json), Ok(2));
        b.apply_theme(ThemeId::Simas);
        assert!(apply(&mut b, "chapado"));
        assert_eq!(b.cur.solar, 0.8);
        assert!(import_json(&mut b, r#"{"formato":"outro","versao":1,"temas":{}}"#).is_err());
    }

    #[test]
    fn presets_sobrevivem_na_config() {
        let mut p = Params::default();
        save_current(&mut p, "x");
        let s = serde_json::to_string(&p).unwrap();
        let q: Params = serde_json::from_str(&s).unwrap();
        assert_eq!(q.presets, p.presets);
    }
}
