//! Efeitos sonoros do Rekordbox (Pad FX e Beat FX) e o que cada pad faz no
//! set de cada DJ. O visual de cada efeito imita o que se ouve: eco vira
//! rastro que repete no tempo, reverb vira brilho que espalha e demora a
//! sumir, roll repete a imagem, trans corta a luz no ritmo, vinyl brake freia
//! o movimento. O Pad FX do Rekordbox é configurável, então o DJ diz aqui o
//! que pôs em cada pad.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SoundFx {
    #[default]
    Nenhum,
    Echo,
    Delay,
    PingPong,
    Reverb,
    Spiral,
    Trans,
    Flanger,
    Phaser,
    Filter,
    Pitch,
    Roll,
    SlipRoll,
    VinylBrake,
    Helix,
    Noise,
    Crush,
}

impl SoundFx {
    pub const ALL: [SoundFx; 17] = [
        SoundFx::Nenhum,
        SoundFx::Echo,
        SoundFx::Delay,
        SoundFx::PingPong,
        SoundFx::Reverb,
        SoundFx::Spiral,
        SoundFx::Trans,
        SoundFx::Flanger,
        SoundFx::Phaser,
        SoundFx::Filter,
        SoundFx::Pitch,
        SoundFx::Roll,
        SoundFx::SlipRoll,
        SoundFx::VinylBrake,
        SoundFx::Helix,
        SoundFx::Noise,
        SoundFx::Crush,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SoundFx::Nenhum => "—",
            SoundFx::Echo => "Echo",
            SoundFx::Delay => "Delay",
            SoundFx::PingPong => "Ping Pong",
            SoundFx::Reverb => "Reverb",
            SoundFx::Spiral => "Spiral",
            SoundFx::Trans => "Trans",
            SoundFx::Flanger => "Flanger",
            SoundFx::Phaser => "Phaser",
            SoundFx::Filter => "Filter",
            SoundFx::Pitch => "Pitch",
            SoundFx::Roll => "Roll",
            SoundFx::SlipRoll => "Slip Roll",
            SoundFx::VinylBrake => "Vinyl Brake",
            SoundFx::Helix => "Helix",
            SoundFx::Noise => "Noise",
            SoundFx::Crush => "Crush",
        }
    }

    /// O que se vê (para a dica no painel).
    pub fn visual(self) -> &'static str {
        match self {
            SoundFx::Nenhum => "nada",
            SoundFx::Echo => "rastro que repete no tempo e some aos poucos",
            SoundFx::Delay => "cópias da imagem deslocadas a cada subdivisão",
            SoundFx::PingPong => "a imagem pula de um lado para o outro no tempo",
            SoundFx::Reverb => "brilho espalhado e rastro longo, cauda lenta",
            SoundFx::Spiral => "rastro girando em espiral",
            SoundFx::Trans => "a luz corta no ritmo (porta)",
            SoundFx::Flanger => "varredura de cor e separação RGB que vai e volta",
            SoundFx::Phaser => "ondulação suave de lado e de cor",
            SoundFx::Filter => "a imagem abafa (desfoca) como o som",
            SoundFx::Pitch => "o movimento acelera e aproxima",
            SoundFx::Roll => "a imagem repete no ritmo do roll",
            SoundFx::SlipRoll => "repete no ritmo e volta ao normal ao soltar",
            SoundFx::VinylBrake => "o movimento freia até parar e escurece",
            SoundFx::Helix => "giro com a cor subindo",
            SoundFx::Noise => "chiado e grão",
            SoundFx::Crush => "a imagem vira blocos (bitcrush)",
        }
    }

    /// Cauda depois de soltar (s), como no som: eco e reverb demoram a sumir.
    pub fn tail(self) -> f32 {
        match self {
            SoundFx::Echo | SoundFx::Delay | SoundFx::PingPong => 0.9,
            SoundFx::Reverb => 1.6,
            SoundFx::Spiral | SoundFx::Helix => 0.7,
            SoundFx::VinylBrake => 0.35,
            _ => 0.12,
        }
    }
}

/// O que cada pad dispara e a lista do Beat FX na ordem do seletor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FxMap {
    pub pad1: [SoundFx; 8],
    pub pad2: [SoundFx; 8],
    /// Beat FX na ordem do seletor da controladora.
    pub beat: Vec<SoundFx>,
    /// Efeito do Beat FX selecionado agora (índice em `beat`).
    pub beat_cur: usize,
    /// Força geral dos efeitos de pad e Beat FX (0–1,5).
    pub strength: f32,
}

impl Default for FxMap {
    fn default() -> Self {
        use SoundFx::*;
        Self {
            pad1: [Echo, Delay, Reverb, Trans, Roll, Spiral, Flanger, VinylBrake],
            pad2: [Pitch, Phaser, Helix, Noise, Crush, Filter, PingPong, SlipRoll],
            beat: vec![Delay, Echo, PingPong, Spiral, Reverb, Trans, Filter, Flanger, Phaser, Pitch, SlipRoll, Roll, VinylBrake, Helix],
            beat_cur: 0,
            strength: 1.0,
        }
    }
}
