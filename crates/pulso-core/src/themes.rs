//! Definições dos temas (objeto `T` do index.html).

use crate::params::ThemeParams;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThemeId {
    Xerox,
    Simas,
    Analog,
    Psy,
    Noite,
    Esfera,
    Recorte,
    Vhs,
    Cyber,
    Found,
    Pressao,
    Reticula,
    Fosforo,
    Subsolo,
    Estilhaco,
    Sangria,
    Spectral,
}

impl ThemeId {
    pub fn key(self) -> &'static str {
        match self {
            ThemeId::Xerox => "xerox",
            ThemeId::Simas => "simas",
            ThemeId::Analog => "analog",
            ThemeId::Psy => "psy",
            ThemeId::Noite => "noite",
            ThemeId::Esfera => "esfera",
            ThemeId::Recorte => "recorte",
            ThemeId::Vhs => "vhs",
            ThemeId::Cyber => "cyber",
            ThemeId::Found => "found",
            ThemeId::Pressao => "pressao",
            ThemeId::Reticula => "reticula",
            ThemeId::Fosforo => "fosforo",
            ThemeId::Subsolo => "subsolo",
            ThemeId::Estilhaco => "estilhaco",
            ThemeId::Sangria => "sangria",
            ThemeId::Spectral => "spectral",
        }
    }
    pub fn from_key(k: &str) -> Option<Self> {
        ORDER.iter().copied().find(|t| t.key() == k)
    }
    /// Família Câmera: processa a imagem real do set (webcam, celular, vídeo).
    pub fn is_camera(self) -> bool {
        matches!(self, ThemeId::Noite | ThemeId::Esfera | ThemeId::Recorte | ThemeId::Vhs | ThemeId::Cyber | ThemeId::Found | ThemeId::Spectral)
    }
    pub fn def(self) -> &'static ThemeDef {
        &THEMES[self as usize]
    }
}

/// Ordem dos temas: teclas 1–9 e 0 para os dez primeiros (os 4 primeiros vêm
/// do index.html; 5–0 é a família Câmera); os seguintes só pelo painel.
pub const ORDER: [ThemeId; 17] = [
    ThemeId::Xerox,
    ThemeId::Simas,
    ThemeId::Analog,
    ThemeId::Psy,
    ThemeId::Noite,
    ThemeId::Esfera,
    ThemeId::Recorte,
    ThemeId::Vhs,
    ThemeId::Cyber,
    ThemeId::Found,
    ThemeId::Pressao,
    ThemeId::Reticula,
    ThemeId::Fosforo,
    ThemeId::Subsolo,
    ThemeId::Estilhaco,
    ThemeId::Sangria,
    ThemeId::Spectral,
];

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

pub static THEMES: [ThemeDef; 17] = [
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
    ThemeDef {
        id: ThemeId::Esfera,
        name: "Espelho 360",
        genres: "drops pesados: dubstep, 140, DnB, hard techno",
        extra: "Planeta sempre",
        desc: "Lente convexa de câmera 360. No groove é uma bolha suave com o centro intacto, para o DJ e a controladora continuarem legíveis; o build-up vai fechando a imagem e no drop o planeta abre inteiro por uns 2 segundos e volta. Médio gira o planeta.",
        d: || tp("#08100a", "#5e4a70", "#e6c8f0", 0.8, 0.6, 0.6, 0.3, 0.15, 0.85, 0.25, 0.0, 0.05, 0.0, 0.08, 0.15),
    },
    ThemeDef {
        id: ThemeId::Recorte,
        name: "Recorte",
        genres: "minimal, rominimal, breakdowns",
        extra: "Borda macia",
        desc: "Limiar duro: só as luzes do set sobram como manchas lilás no preto esverdeado. O grave abre o corte e mostra mais da cena no kick, o agudo espalha pontinhos, o breakdown fecha quase tudo e o drop abre de uma vez.",
        d: || tp("#071009", "#8a6b98", "#ecd2f4", 0.8, 0.6, 0.7, 0.3, 0.2, 1.0, 0.3, 0.0, 0.04, 0.0, 0.0, 0.1),
    },
    ThemeDef {
        id: ThemeId::Vhs,
        name: "VHS",
        genres: "jungle, UK garage, grime, breakbeat",
        extra: "Fita gasta",
        desc: "Fita de filmadora: cor lavada com o croma vazando, linhas de tracking passando, chiado no rodapé e o carimbo PLAY com hora e data. O kick dá um tranco no tracking e a caixa um salto vertical curto.",
        d: || tp("#0c0a10", "#6a5878", "#e8dcef", 0.8, 0.5, 0.7, 0.45, 0.4, 0.35, 0.2, 0.0, 0.04, 0.0, 0.05, 0.1),
    },
    ThemeDef {
        id: ThemeId::Cyber,
        name: "Cybershot",
        genres: "funk, baile, grime, festa",
        extra: "Compressão JPEG",
        desc: "Câmera digital compacta dos anos 2000 com flash na cara: centro estourado, fundo afundando no preto, blocos de JPEG no escuro, ruído colorido e a data laranja no canto. O kick dispara o flash (o limitador de segurança segura a frequência).",
        d: || tp("#0a0a0d", "#5a4a68", "#f2e6f4", 0.7, 0.5, 0.6, 0.3, 0.35, 0.2, 0.15, 0.0, 0.05, 0.0, 0.0, 0.15),
    },
    ThemeDef {
        id: ThemeId::Found,
        name: "Found Footage",
        genres: "techno sombrio, hard techno, after",
        extra: "Tremida",
        desc: "Câmera na mão de alguém no meio da pista: tremida que cresce com a tensão, obturador rolando, foco que respira, REC piscando e tempo de gravação. A caixa congela um quadro por um instante.",
        d: || tp("#060807", "#4e5a52", "#dfe8e2", 0.7, 0.5, 0.6, 0.4, 0.3, 0.5, 0.15, 0.0, 0.03, 0.0, 0.0, 0.15),
    },
    ThemeDef {
        id: ThemeId::Pressao,
        name: "Pressão",
        genres: "dubstep, 140, grime, DnB",
        extra: "Anéis da membrana",
        desc: "Membrana de sound system: anéis concêntricos e massas escuras. O subgrave deforma a membrana, o kick dá um impulso que amortece, o médio ondula a superfície, a caixa racha em raios, o build-up contrai para o centro e o drop solta uma onda de pressão.",
        d: || tp("#050505", "#6b4a1c", "#ffb347", 0.9, 0.6, 0.5, 0.4, 0.3, 0.85, 0.25, 0.0, 0.05, 0.0, 0.08, 0.2),
    },
    ThemeDef {
        id: ThemeId::Reticula,
        name: "Retícula",
        genres: "grime, UKG, techno, qualquer",
        extra: "Tamanho da célula",
        desc: "Impressão offset e serigrafia: a imagem é refeita com pontos, linhas ou quadrados (a caixa troca o padrão). O grave engorda os pontos, o médio gira a retícula, o agudo muda a resolução, o build-up abstrai e o drop revela a imagem por trás.",
        d: || tp("#060606", "#8a8a8a", "#f2f2f2", 0.8, 0.5, 0.6, 0.3, 0.3, 1.0, 0.1, 0.0, 0.04, 0.0, 0.0, 0.1),
    },
    ThemeDef {
        id: ThemeId::Fosforo,
        name: "Fósforo",
        genres: "minimal, techno, garage",
        extra: "Poucos níveis de brilho",
        desc: "Monitor CRT monocromático: curvatura de tubo, linhas de varredura, máscara de fósforo e persistência. O grave entorta o tubo, o médio desloca o feixe, o agudo interfere nas linhas, a caixa perde o sincronismo, o kick engrossa o traço e o drop sincroniza de novo.",
        d: || tp("#010603", "#1a7a2a", "#9dff8a", 0.8, 0.6, 0.6, 0.4, 0.3, 1.0, 0.4, 0.0, 0.04, 0.0, 0.0, 0.1),
    },
    ThemeDef {
        id: ThemeId::Subsolo,
        name: "Subsolo",
        genres: "techno sombrio, minimal, hard techno",
        extra: "Fumaça",
        desc: "Porão de festa: escuro quase total, um tubo de LED de uma cor varrendo a cena e fumaça baixa. A imagem só aparece onde a luz bate. O kick acende o tubo, a caixa pisca o fundo, o build-up abaixa o teto e o drop acende tudo.",
        d: || tp("#030304", "#3a1550", "#c86bff", 0.9, 0.5, 0.5, 0.5, 0.3, 0.9, 0.3, 0.0, 0.05, 0.0, 0.05, 0.15),
    },
    ThemeDef {
        id: ThemeId::Estilhaco,
        name: "Estilhaço",
        genres: "DnB, jungle, hard techno, dubstep",
        extra: "Tamanho dos cacos",
        desc: "Vidro quebrado por cima da imagem: cacos deslocam e giram a cena. O kick trinca, a caixa troca o padrão, o build-up junta os cacos e o drop explode tudo para fora.",
        d: || tp("#050507", "#5c6670", "#e8eef2", 0.8, 0.6, 0.6, 0.5, 0.4, 0.8, 0.2, 0.0, 0.04, 0.0, 0.0, 0.15),
    },
    ThemeDef {
        id: ThemeId::Sangria,
        name: "Sangria",
        genres: "grime, 140, UKG, funk",
        extra: "Escorrido (menos viscoso)",
        desc: "Tinta escorrendo: a imagem vira impressão de uma cor que sangra para baixo. O grave aumenta o escorrido, o kick pinga gotas, a caixa borra de lado, o build-up deixa tudo escorrer e o drop lava a imagem de volta.",
        d: || tp("#0a0404", "#8a0f14", "#efe6dc", 0.8, 0.5, 0.5, 0.5, 0.3, 0.85, 0.3, 0.0, 0.04, 0.0, 0.0, 0.1),
    },
    ThemeDef {
        id: ThemeId::Spectral,
        name: "Spectral",
        genres: "techno, minimal, experimental, deeptech",
        extra: "Recheio colorido",
        desc: "A filmagem lida por uma máquina: fundo preto, corpos em lilás com miolo branco, caixas tremidas com rótulo (DJ, dancer) e esqueleto quando a detecção está ligada. Dentro das caixas o recheio troca a cada 8 batidas (contorno, espelho cinza, fluido colorido); o drop solta o fluido, o build-up acende mais caixas, o breakdown deixa só os contornos.",
        d: || tp("#000000", "#2a2aff", "#8a8aff", 0.7, 0.5, 0.5, 0.35, 0.3, 0.9, 0.15, 0.0, 0.04, 0.0, 0.0, 0.0),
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
