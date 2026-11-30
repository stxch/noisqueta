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
    RevDelay,
    MtDelay,
    UpEcho,
    DownEcho,
    Pan,
    RevRoll,
    Robot,
    EnigmaJet,
    MobiusSaw,
    MobiusTri,
    LowCutEcho,
    /// Release FX (Pad FX do Rekordbox): só agem ao soltar o pad.
    RelEcho,
    RelBackspin,
    RelVinylBrake,
}

impl SoundFx {
    pub const ALL: [SoundFx; 31] = [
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
        SoundFx::RevDelay,
        SoundFx::MtDelay,
        SoundFx::UpEcho,
        SoundFx::DownEcho,
        SoundFx::Pan,
        SoundFx::RevRoll,
        SoundFx::Robot,
        SoundFx::EnigmaJet,
        SoundFx::MobiusSaw,
        SoundFx::MobiusTri,
        SoundFx::LowCutEcho,
        SoundFx::RelEcho,
        SoundFx::RelBackspin,
        SoundFx::RelVinylBrake,
    ];

    /// Release FX: o visual dispara quando o pad é solto (como no Rekordbox).
    pub fn is_release(self) -> bool {
        matches!(self, SoundFx::RelEcho | SoundFx::RelBackspin | SoundFx::RelVinylBrake)
    }

    /// Beat FX do Rekordbox liberados para a FLX4, na ordem do menu.
    pub const BEAT_UNLOCKED: [SoundFx; 22] = [
        SoundFx::Delay,
        SoundFx::Echo,
        SoundFx::Spiral,
        SoundFx::Reverb,
        SoundFx::RevDelay,
        SoundFx::MtDelay,
        SoundFx::UpEcho,
        SoundFx::DownEcho,
        SoundFx::Trans,
        SoundFx::Pan,
        SoundFx::Filter,
        SoundFx::Flanger,
        SoundFx::Phaser,
        SoundFx::SlipRoll,
        SoundFx::Roll,
        SoundFx::RevRoll,
        SoundFx::Robot,
        SoundFx::Pitch,
        SoundFx::EnigmaJet,
        SoundFx::MobiusSaw,
        SoundFx::MobiusTri,
        SoundFx::LowCutEcho,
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
            SoundFx::RevDelay => "Rev Delay",
            SoundFx::MtDelay => "MT Delay",
            SoundFx::UpEcho => "Up Echo",
            SoundFx::DownEcho => "Down Echo",
            SoundFx::Pan => "Pan",
            SoundFx::RevRoll => "Rev Roll",
            SoundFx::Robot => "Robot",
            SoundFx::EnigmaJet => "Enigma Jet",
            SoundFx::MobiusSaw => "Mobius Saw",
            SoundFx::MobiusTri => "Mobius Tri",
            SoundFx::LowCutEcho => "Low Cut Echo",
            SoundFx::RelEcho => "Release Echo",
            SoundFx::RelBackspin => "Release Backspin",
            SoundFx::RelVinylBrake => "Release Vinyl Brake",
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
            SoundFx::RevDelay => "rastro que volta ao contrário, girando de leve",
            SoundFx::MtDelay => "várias cópias em degraus no tempo",
            SoundFx::UpEcho => "eco que sobe de cor e clareia",
            SoundFx::DownEcho => "eco que desce e escurece",
            SoundFx::Pan => "a imagem balança de lado no ritmo",
            SoundFx::RevRoll => "repete no ritmo girando ao contrário",
            SoundFx::Robot => "blocos finos e cor metálica",
            SoundFx::EnigmaJet => "jato de cor que varre forte",
            SoundFx::MobiusSaw => "cor subindo sem parar (serra)",
            SoundFx::MobiusTri => "cor que sobe e desce (triângulo)",
            SoundFx::LowCutEcho => "eco só nos contornos, sem o peso",
            SoundFx::RelEcho => "ao soltar: a imagem congela em eco e some",
            SoundFx::RelBackspin => "ao soltar: gira para trás e volta ao zero",
            SoundFx::RelVinylBrake => "ao soltar: o movimento freia e apaga",
        }
    }

    /// Cauda depois de soltar (s), como no som: eco e reverb demoram a sumir.
    pub fn tail(self) -> f32 {
        match self {
            SoundFx::Echo | SoundFx::Delay | SoundFx::PingPong | SoundFx::RevDelay | SoundFx::MtDelay | SoundFx::UpEcho | SoundFx::DownEcho | SoundFx::LowCutEcho => 0.9,
            SoundFx::Reverb => 1.6,
            SoundFx::Spiral | SoundFx::Helix => 0.7,
            SoundFx::VinylBrake => 0.35,
            SoundFx::RelEcho => 1.4,
            SoundFx::RelBackspin => 0.6,
            SoundFx::RelVinylBrake => 0.8,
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
    /// Efeito do knob de filtro (Sound Color FX) de cada canal.
    pub color: ColorFx,
    /// O jog mexe na imagem (giro, empurrão). Desligado: só o som.
    pub jog: bool,
}

/// Sound Color FX do Rekordbox (knob CFX/filtro de cada canal).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ColorFx {
    #[default]
    Filter,
    Jet,
    Crush,
    Noise,
    Pitch,
    Space,
    DubEcho,
    Sweep,
    GateComp,
}

impl ColorFx {
    pub const ALL: [ColorFx; 9] = [ColorFx::Filter, ColorFx::Jet, ColorFx::Crush, ColorFx::Noise, ColorFx::Pitch, ColorFx::Space, ColorFx::DubEcho, ColorFx::Sweep, ColorFx::GateComp];

    pub fn label(self) -> &'static str {
        match self {
            ColorFx::Filter => "Filter",
            ColorFx::Jet => "Jet",
            ColorFx::Crush => "Crush",
            ColorFx::Noise => "Noise",
            ColorFx::Pitch => "Pitch",
            ColorFx::Space => "Space",
            ColorFx::DubEcho => "Dub Echo",
            ColorFx::Sweep => "Sweep",
            ColorFx::GateComp => "Gate/Comp",
        }
    }

    /// Efeito de Beat/Pad FX com o mesmo visual (Filter e Pitch são de dois lados).
    pub fn as_sound(self) -> SoundFx {
        match self {
            ColorFx::Filter => SoundFx::Filter,
            ColorFx::Jet => SoundFx::EnigmaJet,
            ColorFx::Crush => SoundFx::Crush,
            ColorFx::Noise => SoundFx::Noise,
            ColorFx::Pitch => SoundFx::Pitch,
            ColorFx::Space => SoundFx::Reverb,
            ColorFx::DubEcho => SoundFx::Echo,
            ColorFx::Sweep => SoundFx::Phaser,
            ColorFx::GateComp => SoundFx::Trans,
        }
    }
}

impl Default for FxMap {
    fn default() -> Self {
        use SoundFx::*;
        Self {
            pad1: [Echo, Delay, Reverb, Trans, Roll, Spiral, Flanger, VinylBrake],
            pad2: [Pitch, Phaser, Helix, Noise, Crush, Filter, PingPong, SlipRoll],
            beat: SoundFx::BEAT_UNLOCKED.to_vec(),
            beat_cur: 3,
            strength: 1.0,
            color: ColorFx::Filter,
            jog: false,
        }
    }
}
