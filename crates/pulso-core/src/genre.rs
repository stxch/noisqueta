//! Perfis de gênero: mudam como o visual interpreta a música (peso do kick e
//! da caixa, suavidade, velocidade, rastro, ritmo dos cortes de câmera,
//! half-time, swing), independente do tema. Qualquer tema combina com
//! qualquer perfil. Não impõem padrão rítmico: só pesam o que o áudio já traz.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Profile {
    pub key: &'static str,
    pub name: &'static str,
    /// Força do pulso do kick no visual.
    pub kick: f32,
    /// Força da reação à caixa.
    pub snare: f32,
    /// Velocidade dos movimentos.
    pub speed: f32,
    /// Força das deformações.
    pub intensity: f32,
    /// Rastro extra (memória da imagem).
    pub trail: f32,
    /// Multiplica o intervalo entre cortes de câmera (2 = metade dos cortes).
    pub cut_pace: f32,
    /// Half-time: o pulso forte só a cada 2 kicks (140, dubstep).
    pub half_time: bool,
    /// Swing: empurrão lateral alternado nos contratempos (UKG, funk).
    pub swing: f32,
    /// Palavras que identificam o gênero no nome da playlist/faixa.
    pub words: &'static [&'static str],
}

const fn p(
    key: &'static str,
    name: &'static str,
    kick: f32,
    snare: f32,
    speed: f32,
    intensity: f32,
    trail: f32,
    cut_pace: f32,
    half_time: bool,
    swing: f32,
    words: &'static [&'static str],
) -> Profile {
    Profile { key, name, kick, snare, speed, intensity, trail, cut_pace, half_time, swing, words }
}

pub const PROFILES: [Profile; 12] = [
    p("", "Neutro", 1.0, 1.0, 1.0, 1.0, 0.0, 1.0, false, 0.0, &[]),
    p("minimal", "Minimal / Rominimal", 0.6, 0.6, 0.6, 0.6, 0.25, 2.0, false, 0.0, &["minimal", "rominimal", "romin", "micro"]),
    p("deeptech", "Deeptech", 0.8, 0.7, 0.75, 0.8, 0.2, 1.5, false, 0.0, &["deeptech", "deep tech", "deep", "minimal deep"]),
    p("ukg", "UK Garage", 0.9, 1.1, 1.0, 0.9, 0.1, 1.0, false, 0.6, &["ukg", "garage", "2step", "2-step", "speed garage"]),
    p("140", "Dubstep / 140", 1.2, 1.3, 0.8, 1.3, 0.15, 1.5, true, 0.0, &["140", "dubstep", "riddim", "dub"]),
    p("grime", "Grime", 1.1, 1.2, 1.0, 1.1, 0.0, 0.8, false, 0.2, &["grime", "drill", "rap"]),
    p("jungle", "Jungle", 1.0, 1.3, 1.3, 1.1, 0.3, 1.0, false, 0.0, &["jungle", "breakbeat", "breaks", "massive"]),
    p("dnb", "DnB", 0.9, 1.0, 1.4, 1.0, 0.1, 1.2, false, 0.0, &["dnb", "drum and bass", "drum & bass", "neuro"]),
    p("liquid", "Liquid DnB", 0.7, 0.7, 1.0, 0.7, 0.45, 2.0, false, 0.0, &["liquid"]),
    p("techno", "Techno", 1.0, 0.8, 0.9, 1.0, 0.05, 1.0, false, 0.0, &["techno", "melodic", "warehouse"]),
    p("hard", "Hard Techno", 1.4, 1.0, 1.2, 1.5, 0.0, 0.7, false, 0.0, &["hard techno", "hard", "schranz", "industrial", "rave"]),
    p("funk", "Funk / Baile", 1.2, 1.2, 1.1, 1.2, 0.0, 0.8, false, 0.5, &["funk", "baile", "mandela", "tamborzao", "brazil", "cachorrada"]),
];

pub fn by_key(k: &str) -> &'static Profile {
    PROFILES.iter().find(|p| p.key == k).unwrap_or(&PROFILES[0])
}

/// Perfil que melhor combina com um texto (gênero ou nome da playlist).
/// Palavras mais longas ganham das curtas ("liquid" antes de "dnb").
pub fn guess(text: &str) -> Option<&'static Profile> {
    let t = text.to_lowercase();
    let mut best: Option<(&'static Profile, usize)> = None;
    for p in PROFILES.iter().skip(1) {
        for w in p.words {
            if t.contains(w) && best.is_none_or(|(_, l)| w.len() > l) {
                best = Some((p, w.len()));
            }
        }
    }
    best.map(|b| b.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adivinha_pelo_nome_da_playlist() {
        assert_eq!(guess("jungle massive 3").unwrap().key, "jungle");
        assert_eq!(guess("ukg").unwrap().key, "ukg");
        assert_eq!(guess("Hard techno").unwrap().key, "hard");
        assert_eq!(guess("liquid dnb").unwrap().key, "liquid");
        assert_eq!(guess("deeeeeep"), None);
        assert_eq!(by_key("nada").key, "");
    }
}
