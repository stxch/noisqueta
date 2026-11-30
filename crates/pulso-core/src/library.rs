//! Playlist do set: biblioteca importada do XML do Rekordbox (só leitura),
//! preferências do DJ por faixa e por playlist, e sugestões de próxima faixa
//! com o porquê.
//!
//! O que vem do Rekordbox é só ponto de partida: gênero, energia e tema
//! definidos pelo DJ sempre ganham (faixa > playlist > Rekordbox).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Default)]
pub struct Track {
    pub id: String,
    pub name: String,
    pub artist: String,
    pub genre: String,
    pub bpm: f32,
    /// Tom original do Rekordbox (Abm, 4A, 1d…).
    pub key: String,
    pub secs: f32,
    pub location: String,
    pub plays: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Playlist {
    pub name: String,
    pub tracks: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Library {
    pub tracks: HashMap<String, Track>,
    pub playlists: Vec<Playlist>,
    /// Análise dos arquivos (energia 1–10 relativa à biblioteca, tom estimado).
    pub auto: HashMap<String, (u8, String)>,
}

impl Library {
    /// Tom da faixa: o do Rekordbox; sem ele, o estimado pela análise.
    pub fn key_of(&self, id: &str) -> Option<(u8, bool)> {
        let t = self.tracks.get(id)?;
        camelot(&t.key).or_else(|| self.auto.get(id).and_then(|a| camelot(&a.1)))
    }
    /// Energia: a do DJ (faixa > playlist); sem ela, a da análise; senão 5.
    pub fn energy(&self, id: &str, prefs: &HashMap<String, Pref>, pl: Option<&Pref>) -> f32 {
        let e = pref_of(id, prefs, pl).energy;
        if e > 0 {
            return e as f32;
        }
        self.auto.get(id).map(|a| a.0 as f32).filter(|e| *e > 0.0).unwrap_or(5.0)
    }
}

/// Preferências do DJ (por faixa ou por playlist).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pref {
    pub genre: String,
    /// 1–10; 0 = não definida.
    pub energy: u8,
    /// Chave do tema ("" = não muda).
    pub theme: String,
    /// Memória visual: o visual ajustado ao vivo nesta faixa (só por faixa).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory: Option<Memory>,
}

/// Visual guardado de uma faixa: tema, ajustes do tema e estilo do set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    pub theme: String,
    pub params: crate::params::ThemeParams,
    pub style: crate::params::StyleConfig,
}

fn attr(tag: &str, name: &str) -> String {
    let pat = format!(" {name}=\"");
    let Some(i) = tag.find(&pat) else { return String::new() };
    let rest = &tag[i + pat.len()..];
    let v = rest.split('"').next().unwrap_or("");
    unescape(v)
}

fn unescape(s: &str) -> String {
    s.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'")
}

fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Lê o XML exportado pelo Rekordbox (Arquivo → Exportar coleção em XML).
/// Leitor simples de tags: o formato é plano (TRACK e NODE/TRACK Key).
pub fn parse_rekordbox_xml(xml: &str) -> Result<Library, String> {
    if !xml.contains("<DJ_PLAYLISTS") {
        return Err("não parece um XML do Rekordbox (falta DJ_PLAYLISTS)".into());
    }
    let mut lib = Library::default();
    let (coll, pls) = match xml.split_once("<PLAYLISTS>") {
        Some((a, b)) => (a, b),
        None => (xml, ""),
    };
    let mut rest = coll;
    while let Some(i) = rest.find("<TRACK ") {
        let tail = &rest[i..];
        let end = tail.find('>').unwrap_or(tail.len());
        let tag = &tail[..end];
        let id = attr(tag, "TrackID");
        if !id.is_empty() {
            let loc = url_decode(&attr(tag, "Location").replace("file://localhost/", ""));
            lib.tracks.insert(
                id.clone(),
                Track {
                    id,
                    name: attr(tag, "Name"),
                    artist: attr(tag, "Artist"),
                    genre: attr(tag, "Genre"),
                    bpm: attr(tag, "AverageBpm").parse().unwrap_or(0.0),
                    key: attr(tag, "Tonality"),
                    secs: attr(tag, "TotalTime").parse().unwrap_or(0.0),
                    location: loc,
                    plays: attr(tag, "PlayCount").parse().unwrap_or(0),
                },
            );
        }
        rest = &tail[end.max(1)..];
    }
    // playlists: NODE Type="1" com TRACK Key="id" dentro
    let mut rest = pls;
    while let Some(i) = rest.find("<NODE ") {
        let tail = &rest[i..];
        let end = tail.find('>').unwrap_or(tail.len());
        let tag = &tail[..end];
        let self_closing = tag.ends_with('/');
        let body_start = end + 1;
        if attr(tag, "Type") == "1" && !self_closing {
            let close = tail[body_start.min(tail.len())..].find("</NODE>").map(|c| c + body_start).unwrap_or(tail.len());
            let body = &tail[body_start.min(close)..close];
            let mut ids = Vec::new();
            let mut b = body;
            while let Some(j) = b.find("<TRACK ") {
                let t2 = &b[j..];
                let e2 = t2.find('>').unwrap_or(t2.len());
                let k = attr(&t2[..e2], "Key");
                if !k.is_empty() {
                    ids.push(k);
                }
                b = &t2[e2.max(1)..];
            }
            lib.playlists.push(Playlist { name: attr(tag, "Name"), tracks: ids });
            rest = &tail[close.min(tail.len())..];
        } else {
            rest = &tail[end.max(1)..];
        }
    }
    Ok(lib)
}

/// Tom em Camelot (número 1–12, `true` = menor/A). Aceita Camelot (8A),
/// Open Key (1d/1m) e nome (Am, Abm, F#, Db…).
pub fn camelot(key: &str) -> Option<(u8, bool)> {
    let k = key.trim();
    if k.is_empty() {
        return None;
    }
    let (num, suf) = k.split_at(k.find(|c: char| !c.is_ascii_digit()).unwrap_or(k.len()));
    if let Ok(n) = num.parse::<u8>() {
        if (1..=12).contains(&n) {
            return match suf.to_ascii_lowercase().as_str() {
                "a" => Some((n, true)),
                "b" => Some((n, false)),
                // Open Key: 1d = Dó maior = 8B; 1m = Lá menor = 8A
                "d" => Some(((n + 6) % 12 + 1, false)),
                "m" => Some(((n + 6) % 12 + 1, true)),
                _ => None,
            };
        }
    }
    let minor = k.ends_with('m') && !k.ends_with("maj");
    let note = if minor { &k[..k.len() - 1] } else { k };
    let pc = match note {
        "C" => 0,
        "C#" | "Db" => 1,
        "D" => 2,
        "D#" | "Eb" => 3,
        "E" => 4,
        "F" => 5,
        "F#" | "Gb" => 6,
        "G" => 7,
        "G#" | "Ab" => 8,
        "A" => 9,
        "A#" | "Bb" => 10,
        "B" => 11,
        _ => return None,
    };
    // maiores: C=8B, G=9B…; menores: Am=8A, Em=9A…
    let base = if minor { (pc + 3) % 12 } else { pc };
    let n = ((base * 7) % 12 + 7) % 12 + 1;
    Some((n as u8, minor))
}

fn key_dist(a: (u8, bool), b: (u8, bool)) -> u8 {
    let d = (a.0 as i32 - b.0 as i32).rem_euclid(12);
    let d = d.min(12 - d) as u8;
    d + (a.1 != b.1) as u8
}

/// Diferença de BPM em %, aceitando metade e dobro (140 ↔ 70, 87 ↔ 174).
pub fn bpm_diff(a: f32, b: f32) -> f32 {
    if a <= 0.0 || b <= 0.0 {
        return 1.0;
    }
    [b, b * 2.0, b / 2.0].iter().map(|x| ((a - x) / a).abs()).fold(f32::MAX, f32::min)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    Manter,
    Subir,
    Baixar,
}

impl Intent {
    pub fn label(self) -> &'static str {
        match self {
            Intent::Manter => "manter",
            Intent::Subir => "subir",
            Intent::Baixar => "baixar",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Suggestion {
    pub id: String,
    pub intent: Intent,
    pub score: f32,
    pub why: String,
}

/// Preferência efetiva de uma faixa (faixa > playlist).
pub fn pref_of<'a>(id: &str, track: &'a HashMap<String, Pref>, pl: Option<&'a Pref>) -> Pref {
    let t = track.get(id).cloned().unwrap_or_default();
    let p = pl.cloned().unwrap_or_default();
    Pref {
        genre: if t.genre.is_empty() { p.genre } else { t.genre },
        energy: if t.energy == 0 { p.energy } else { t.energy },
        theme: if t.theme.is_empty() { p.theme } else { t.theme },
        memory: t.memory,
    }
}

/// Até uma sugestão por intenção (manter, subir, baixar) entre `cands`,
/// pulando as já tocadas. Justificativa montada das parcelas que pesaram.
pub fn suggest(lib: &Library, cur: &str, cands: &[String], played: &[String], prefs: &HashMap<String, Pref>, pl: Option<&Pref>) -> Vec<Suggestion> {
    let Some(c) = lib.tracks.get(cur) else { return vec![] };
    let cp = pref_of(cur, prefs, pl);
    let ce = lib.energy(cur, prefs, pl);
    let ck = lib.key_of(cur);
    let _ = c;
    let mut out = Vec::new();
    for intent in [Intent::Manter, Intent::Subir, Intent::Baixar] {
        let target = match intent {
            Intent::Manter => ce,
            Intent::Subir => (ce + 2.0).min(10.0),
            Intent::Baixar => (ce - 2.0).max(1.0),
        };
        let mut best: Option<Suggestion> = None;
        for id in cands {
            if id == cur || played.contains(id) || out.iter().any(|s: &Suggestion| &s.id == id) {
                continue;
            }
            let Some(t) = lib.tracks.get(id) else { continue };
            let tp = pref_of(id, prefs, pl);
            let te = lib.energy(id, prefs, pl);
            let bd = bpm_diff(c.bpm, t.bpm);
            let s_bpm = (1.0 - bd / 0.08).clamp(0.0, 1.0);
            let kd = match (ck, lib.key_of(id)) {
                (Some(a), Some(b)) => Some(key_dist(a, b)),
                _ => None,
            };
            let s_key = kd.map(|d| match d {
                0 => 1.0,
                1 => 0.85,
                2 => 0.4,
                _ => 0.1,
            });
            let s_en = (1.0 - (te - target).abs() / 4.0).clamp(0.0, 1.0);
            let s_gen = if !cp.genre.is_empty() && cp.genre.eq_ignore_ascii_case(&tp.genre) { 1.0 } else { 0.5 };
            let score = 0.3 * s_bpm + 0.2 * s_key.unwrap_or(0.5) + 0.35 * s_en + 0.15 * s_gen;
            if best.as_ref().is_none_or(|b| score > b.score) {
                let mut why = Vec::new();
                why.push(if bd < 0.01 {
                    "mesmo BPM".to_string()
                } else if bd < 0.04 {
                    format!("BPM perto ({:.0})", t.bpm)
                } else {
                    format!("BPM {:.0}, pede transição planejada", t.bpm)
                });
                match kd {
                    Some(0) => why.push("mesmo tom".into()),
                    Some(1) => why.push("tom vizinho na roda".into()),
                    Some(_) => why.push("tom distante".into()),
                    None => why.push("sem tom (analise no Rekordbox)".into()),
                }
                why.push(if (te - ce).abs() < 0.5 { format!("energia {te:.0} como a atual") } else { format!("energia {ce:.0} → {te:.0}") });
                if s_gen >= 1.0 {
                    why.push(format!("mesmo gênero ({})", tp.genre));
                }
                best = Some(Suggestion { id: id.clone(), intent, score, why: why.join(" · ") });
            }
        }
        if let Some(b) = best {
            out.push(b);
        }
    }
    out
}

/// Curva de energia para ordenar a playlist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    /// Cresce aos poucos do começo ao fim.
    Progressiva,
    /// Sobe, chega num clímax, respira e volta (três ondas).
    Ondas,
    /// Alta o tempo todo, com pequenas variações.
    PeakTime,
}

impl Curve {
    pub const ALL: [Curve; 3] = [Curve::Progressiva, Curve::Ondas, Curve::PeakTime];
    pub fn label(self) -> &'static str {
        match self {
            Curve::Progressiva => "Progressiva",
            Curve::Ondas => "Ondas",
            Curve::PeakTime => "Peak time",
        }
    }
    /// Energia-alvo (1–10) na posição `x` (0..1) do set.
    pub fn target(self, x: f32) -> f32 {
        match self {
            Curve::Progressiva => 3.0 + 6.0 * x,
            Curve::Ondas => 5.5 + 3.5 * (x * std::f32::consts::TAU * 1.5 - std::f32::consts::FRAC_PI_2).sin() * (0.6 + 0.4 * x),
            Curve::PeakTime => 8.5 + 0.8 * (x * std::f32::consts::TAU * 3.0).sin(),
        }
    }
}


/// Custo de tocar `b` depois de `a`: BPM (com metade/dobro) e tom.
fn link_cost(lib: &Library, a: &str, b: &str) -> f32 {
    let (Some(ta), Some(tb)) = (lib.tracks.get(a), lib.tracks.get(b)) else { return 1.0 };
    let bpm = (bpm_diff(ta.bpm, tb.bpm) / 0.08).min(1.0);
    let key = match (lib.key_of(a), lib.key_of(b)) {
        (Some(x), Some(y)) => match key_dist(x, y) {
            0 => 0.0,
            1 => 0.15,
            2 => 0.6,
            _ => 0.9,
        },
        _ => 0.5,
    };
    0.6 * bpm + 0.4 * key
}

/// Custo total de uma ordem: transições + distância da energia à curva.
fn order_cost(lib: &Library, ids: &[String], prefs: &HashMap<String, Pref>, pl: Option<&Pref>, curve: Curve) -> f32 {
    let n = ids.len().max(2) as f32 - 1.0;
    let mut c = 0.0;
    for (i, id) in ids.iter().enumerate() {
        let x = i as f32 / n;
        c += (lib.energy(id, prefs, pl) - curve.target(x)).abs() / 9.0;
        if i > 0 {
            c += link_cost(lib, &ids[i - 1], id);
        }
    }
    c
}

/// Ordena a playlist pela curva: escolha gulosa (a faixa que melhor emenda e
/// mais se aproxima da energia-alvo da posição) e depois busca local trocando
/// pares enquanto o custo total cai. Faixas sem energia definida contam como 5.
pub fn order(lib: &Library, ids: &[String], prefs: &HashMap<String, Pref>, pl: Option<&Pref>, curve: Curve) -> Vec<String> {
    let n = ids.len();
    if n < 3 {
        return ids.to_vec();
    }
    let mut left: Vec<String> = ids.to_vec();
    let mut out: Vec<String> = Vec::with_capacity(n);
    let span = (n - 1) as f32;
    // começa pela faixa mais perto da energia inicial
    let first = (0..left.len())
        .min_by(|&a, &b| {
            let fa = (lib.energy(&left[a], prefs, pl) - curve.target(0.0)).abs();
            let fb = (lib.energy(&left[b], prefs, pl) - curve.target(0.0)).abs();
            fa.total_cmp(&fb)
        })
        .unwrap_or(0);
    out.push(left.swap_remove(first));
    while !left.is_empty() {
        let x = out.len() as f32 / span;
        let prev = out.last().cloned().unwrap_or_default();
        let best = (0..left.len())
            .min_by(|&a, &b| {
                let ca = link_cost(lib, &prev, &left[a]) + (lib.energy(&left[a], prefs, pl) - curve.target(x)).abs() / 9.0 * 1.5;
                let cb = link_cost(lib, &prev, &left[b]) + (lib.energy(&left[b], prefs, pl) - curve.target(x)).abs() / 9.0 * 1.5;
                ca.total_cmp(&cb)
            })
            .unwrap_or(0);
        out.push(left.swap_remove(best));
    }
    // busca local: troca pares enquanto melhora (limitado para playlists grandes)
    let mut cost = order_cost(lib, &out, prefs, pl, curve);
    let mut improved = true;
    let mut rounds = 0;
    let max_rounds = if n > 200 { 0 } else if n > 120 { 3 } else { 20 };
    while improved && rounds < max_rounds {
        improved = false;
        rounds += 1;
        for i in 0..n {
            for j in i + 1..n {
                out.swap(i, j);
                let c = order_cost(lib, &out, prefs, pl, curve);
                if c + 1e-4 < cost {
                    cost = c;
                    improved = true;
                } else {
                    out.swap(i, j);
                }
            }
        }
    }
    out
}

/// Playlist M3U8 (o Rekordbox importa como playlist nova; nada muda na coleção).
pub fn m3u8(lib: &Library, ids: &[String]) -> String {
    let mut s = String::from("#EXTM3U\n");
    for id in ids {
        if let Some(t) = lib.tracks.get(id) {
            s.push_str(&format!("#EXTINF:{:.0},{} - {}\n{}\n", t.secs, t.artist, t.name, t.location.replace('/', "\\")));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordem_progressiva_sobe_a_energia_e_m3u8_sai_certo() {
        let mut lib = Library::default();
        let mut prefs = HashMap::new();
        let ids: Vec<String> = (0..8).map(|i| format!("t{i}")).collect();
        // energias embaralhadas, BPMs iguais
        for (i, e) in [9u8, 2, 7, 4, 8, 3, 6, 5].iter().enumerate() {
            let id = format!("t{i}");
            lib.tracks.insert(id.clone(), Track { id: id.clone(), name: format!("F{i}"), artist: "X".into(), bpm: 140.0, key: "8A".into(), secs: 200.0, location: format!("C:/m/{i}.mp3"), ..Default::default() });
            prefs.insert(id, Pref { energy: *e, ..Default::default() });
        }
        let o = order(&lib, &ids, &prefs, None, Curve::Progressiva);
        let es: Vec<u8> = o.iter().map(|id| prefs[id].energy).collect();
        assert_eq!(o.len(), 8);
        assert!(es.windows(2).filter(|w| w[1] >= w[0]).count() >= 6, "energia subindo: {es:?}");
        let m = m3u8(&lib, &o);
        assert!(m.starts_with("#EXTM3U\n#EXTINF:200,X - F"));
        assert!(m.contains("C:\\m\\"), "{m}");
    }

    const XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<DJ_PLAYLISTS Version="1.0.0">
  <COLLECTION Entries="3">
    <TRACK TrackID="1" Name="Faixa A" Artist="X" Genre="Grime" AverageBpm="140.00" Tonality="8A" TotalTime="200" PlayCount="3"
           Location="file://localhost/C:/Music/a%20b.mp3"/>
    <TRACK TrackID="2" Name="Faixa B &amp; C" Artist="Y" Genre="" AverageBpm="70.00" Tonality="Em" TotalTime="180" PlayCount="0"
           Location="file://localhost/C:/Music/b.mp3">
      <TEMPO Inizio="0.025" Bpm="70.00" Metro="4/4" Battito="1"/>
    </TRACK>
    <TRACK TrackID="3" Name="Faixa D" Artist="Z" Genre="" AverageBpm="174.00" Tonality="1d" TotalTime="300" PlayCount="1"
           Location="file://localhost/C:/Music/d.mp3"/>
  </COLLECTION>
  <PLAYLISTS>
    <NODE Type="0" Name="ROOT" Count="1">
      <NODE Name="140" Type="1" KeyType="0" Entries="3">
        <TRACK Key="1"/>
        <TRACK Key="2"/>
        <TRACK Key="3"/>
      </NODE>
    </NODE>
  </PLAYLISTS>
</DJ_PLAYLISTS>"#;

    #[test]
    fn le_faixas_e_playlists() {
        let lib = parse_rekordbox_xml(XML).unwrap();
        assert_eq!(lib.tracks.len(), 3);
        assert_eq!(lib.tracks["2"].name, "Faixa B & C");
        assert_eq!(lib.tracks["1"].location, "C:/Music/a b.mp3");
        assert_eq!(lib.playlists.len(), 1);
        assert_eq!(lib.playlists[0].name, "140");
        assert_eq!(lib.playlists[0].tracks, vec!["1", "2", "3"]);
    }

    /// `NOISQUETA_XML=<caminho> cargo test -p pulso-core xml_real -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn xml_real() {
        let p = std::env::var("NOISQUETA_XML").expect("NOISQUETA_XML");
        let s = std::fs::read_to_string(p).unwrap();
        let t = std::time::Instant::now();
        let lib = parse_rekordbox_xml(&s).unwrap();
        let keyed = lib.tracks.values().filter(|t| camelot(&t.key).is_some()).count();
        let with_key = lib.tracks.values().filter(|t| !t.key.is_empty()).count();
        eprintln!("{} faixas, {} playlists em {:?}; tom reconhecido {keyed} de {with_key}", lib.tracks.len(), lib.playlists.len(), t.elapsed());
        assert_eq!(keyed, with_key, "todo tom preenchido vira Camelot");
    }

    #[test]
    fn tons_nas_tres_notacoes() {
        assert_eq!(camelot("8A"), Some((8, true)));
        assert_eq!(camelot("Am"), Some((8, true)));
        assert_eq!(camelot("Em"), Some((9, true)));
        assert_eq!(camelot("C"), Some((8, false)));
        assert_eq!(camelot("G"), Some((9, false)));
        assert_eq!(camelot("Abm"), Some((1, true)));
        assert_eq!(camelot("1d"), Some((8, false)));
        assert_eq!(camelot("1m"), Some((8, true)));
        assert_eq!(camelot(""), None);
    }

    #[test]
    fn half_time_conta_como_mesmo_bpm() {
        assert!(bpm_diff(140.0, 70.0) < 0.001);
        assert!(bpm_diff(87.0, 174.0) < 0.001);
        assert!(bpm_diff(128.0, 140.0) > 0.08);
    }

    #[test]
    fn sugestoes_por_intencao_com_porque() {
        let lib = parse_rekordbox_xml(XML).unwrap();
        let mut prefs = HashMap::new();
        prefs.insert("1".to_string(), Pref { energy: 6, ..Default::default() });
        prefs.insert("2".to_string(), Pref { energy: 6, ..Default::default() });
        prefs.insert("3".to_string(), Pref { energy: 9, ..Default::default() });
        let pl = Pref { genre: "Grime".into(), ..Default::default() };
        let ids: Vec<String> = vec!["1".into(), "2".into(), "3".into()];
        let s = suggest(&lib, "1", &ids, &[], &prefs, Some(&pl));
        assert_eq!(s[0].intent, Intent::Manter);
        assert_eq!(s[0].id, "2", "mesmo BPM (half-time), tom vizinho, mesma energia");
        assert!(s[0].why.contains("mesmo BPM") && s[0].why.contains("tom vizinho"), "{}", s[0].why);
        assert_eq!(s[1].intent, Intent::Subir);
        assert_eq!(s[1].id, "3");
        assert!(s[1].why.contains("6 → 9"), "{}", s[1].why);
    }
}
