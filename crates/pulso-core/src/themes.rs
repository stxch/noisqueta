//! Definições dos temas (objeto `T` do index.html).

use crate::params::ThemeParams;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThemeId {
    Xerox,
    Simas,
    Analog,
    Psy,
    Noite,
}

impl ThemeId {
    pub fn key(self) -> &'static str {
        match self {
            ThemeId::Xerox => "xerox",
            ThemeId::Simas => "simas",
            ThemeId::Analog => "analog",
            ThemeId::Psy => "psy",
            ThemeId::Noite => "noite",
        }
    }
    pub fn from_key(k: &str) -> Option<Self> {
        ORDER.iter().copied().find(|t| t.key() == k)
    }
    pub fn def(self) -> &'static ThemeDef {
        &THEMES[self as usize]
    }
}

/// Ordem das teclas 1–5 (os 4 primeiros vêm do index.html).
pub const ORDER: [ThemeId; 5] = [ThemeId::Xerox, ThemeId::Simas, ThemeId::Analog, ThemeId::Psy, ThemeId::Noite];

pub struct ThemeDef {
    pub id: ThemeId,
    pub name: &'static str,
    pub genres: &'static str,
    pub extra: &'static str,
    pub desc: &'static str,
    pub d: fn() -> ThemeParams,
}

#[allow(clippy::too_many_arguments)]
fn tp(cb: &str, cm: &str, ch: &str, zoom: f32, warp: f32, rgb: f32, glitch: f32, solar: f32, mix: f32, trail: f32, spin: f32, flash: f32, kal: f32, grain: f32, contrast: f32) -> ThemeParams {
    ThemeParams { c_b: cb.into(), c_m: cm.into(), c_h: ch.into(), zoom, warp, rgb, glitch, solar, mix, trail, spin, flash, kal, grain, contrast }
}

pub static THEMES: [ThemeDef; 5] = [
    ThemeDef {
        id: ThemeId::Xerox,
        name: "Xerox",
        genres: "techno, hard techno, dubstep, funk",
        extra: "Tamanho do grão",
        desc: "Duotone de xerox com grão, cor e preto. Grave: a cor invade a imagem e dá um soco de zoom. Médio: desloca o ponto de corte. Agudo: o grão ferve e aparecem pontos pretos. Caixa: tremida e rasgos. Força das cores: troca para a cor do agudo a cada 8 batidas.",
        d: || tp("#000000", "#ff0000", "#ffffff", 1.0, 0.7, 0.8, 0.4, 0.3, 0.0, 0.1, 0.0, 0.12, 0.0, 0.0, 0.0),
    },
    ThemeDef {
        id: ThemeId::Simas,
        name: "like simas",
        genres: "qualquer, estilo câmera no set",
        extra: "Chapado (solarização)",
        desc: "Olho de peixe com cores de calor: preto, vermelho, laranja, amarelo e branco estourado. Grave: a lente estufa e a imagem esquenta. Médio: as cores correm pelo degradê. Agudo: a cor quebra em faixas e o brilho espalha. Caixa: a lente balança. Chapado deixa as cores em ondas, confuso mas reconhecível.",
        d: || tp("#b30000", "#ff5200", "#ffd500", 1.0, 0.8, 0.7, 0.4, 0.4, 0.95, 0.4, 0.05, 0.12, 0.0, 0.1, 0.2),
    },
    ThemeDef {
        id: ThemeId::Analog,
        name: "Analógico",
        genres: "techno sombrio, minimal",
        extra: "Parede de TVs",
        desc: "Preto e branco granulado com brilho difuso, como foto analógica no escuro. Grave: zoom, rastro borrado e ondas saindo do centro no kick. Médio: ondulação concêntrica. Agudo: o grão ferve. Caixa: a imagem vira mosaico de interrogações (glitch controla quanto). Extra divide a tela numa parede de TVs de tubo que piscam.",
        d: || tp("#050505", "#e6ebf2", "#ffffff", 0.9, 0.7, 0.7, 0.4, 0.35, 0.6, 0.3, 0.0, 0.1, 0.0, 0.2, 0.3),
    },
    ThemeDef {
        id: ThemeId::Psy,
        name: "Psicodélico",
        genres: "livre, qualquer gênero",
        extra: "Ciclo de cores ácido",
        desc: "Grave: zoom e pulso. Médio: ondas líquidas e troca de cor. Agudo: separação RGB e glitch. Sombras, meios-tons e brilhos ganham a cor de cada faixa.",
        d: || tp("#ff2bd6", "#ffc21f", "#22e6ff", 0.8, 0.7, 0.6, 0.25, 0.35, 0.6, 0.5, 0.3, 0.25, 0.0, 0.0, 0.0),
    },
    ThemeDef {
        id: ThemeId::Noite,
        name: "Visão Noturna",
        genres: "qualquer, com câmera no set (minimal, 140, UKG, techno)",
        extra: "Tamanho do grão",
        desc: "Câmera de visão noturna sobre a imagem real do set: duotone lilás no preto esverdeado, grão de sensor pesado e luzes estourando, sem distorcer a cena. Grave e kick: a exposição abre e o brilho espalha. Médio: o ponto de corte do preto. Agudo: o grão ferve. Caixa: perda de sinal curta. Melhor com a webcam ou um vídeo do set como mídia.",
        d: || tp("#0a120c", "#6e4f7a", "#ecc8f2", 0.8, 0.5, 0.8, 0.35, 0.3, 1.0, 0.35, 0.0, 0.06, 0.0, 0.1, 0.15),
    },
];

/// Sliders genéricos (tabela `FX` do web): chave, rótulo, banda, mínimo, máximo, passo.
pub const FX: [(&str, &str, &str, f32, f32, f32); 12] = [
    ("zoom", "Reação ao grave", "grave", 0.0, 1.5, 0.01),
    ("warp", "Reação ao médio", "médio", 0.0, 1.5, 0.01),
    ("rgb", "Reação ao agudo", "agudo", 0.0, 1.5, 0.01),
    ("solar", "Extra do tema", "", 0.0, 1.0, 0.01),
    ("glitch", "Glitch e cortes", "batida", 0.0, 1.0, 0.01),
    ("mix", "Força das cores do tema", "", 0.0, 1.0, 0.01),
    ("spin", "Rotação", "médio", 0.0, 1.0, 0.01),
    ("trail", "Rastro", "", 0.0, 0.95, 0.01),
    ("flash", "Flash na batida", "batida", 0.0, 0.6, 0.01),
    ("contrast", "Contraste", "grave", 0.0, 1.0, 0.01),
    ("grain", "Grão de filme", "agudo", 0.0, 1.0, 0.01),
    ("kal", "Caleidoscópio (segmentos)", "", 0.0, 12.0, 1.0),
];
