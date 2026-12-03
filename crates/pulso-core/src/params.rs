//! Parâmetros (objeto `P` do index.html). As chaves do JSON são as mesmas do
//! `localStorage['pulso-v2']`, para dá pra migrar o estado do web.

use crate::themes::{ThemeId, ORDER};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Ajustes que ficam salvos por tema (`TKEYS`). Chave faltando no JSON usa o
/// padrão, em vez de descartar a config inteira.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeParams {
    #[serde(rename = "cB")]
    pub c_b: String,
    #[serde(rename = "cM")]
    pub c_m: String,
    #[serde(rename = "cH")]
    pub c_h: String,
    pub zoom: f32,
    pub warp: f32,
    pub rgb: f32,
    pub glitch: f32,
    pub solar: f32,
    pub mix: f32,
    pub trail: f32,
    pub spin: f32,
    pub flash: f32,
    pub kal: f32,
    pub grain: f32,
    pub contrast: f32,
}

impl Default for ThemeParams {
    fn default() -> Self {
        (ThemeId::Xerox.def().d)()
    }
}

impl ThemeParams {
    /// Acesso por nome, para os sliders genéricos.
    pub fn get_mut(&mut self, k: &str) -> Option<&mut f32> {
        Some(match k {
            "zoom" => &mut self.zoom,
            "warp" => &mut self.warp,
            "rgb" => &mut self.rgb,
            "glitch" => &mut self.glitch,
            "solar" => &mut self.solar,
            "mix" => &mut self.mix,
            "trail" => &mut self.trail,
            "spin" => &mut self.spin,
            "flash" => &mut self.flash,
            "kal" => &mut self.kal,
            "grain" => &mut self.grain,
            "contrast" => &mut self.contrast,
            _ => return None,
        })
    }
}

/// Configuração de áudio do app nativo (não existe no web).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioConfig {
    /// "auto", "loopback", "input" ou "demo" (a demonstração não volta ao
    /// reabrir: qualquer valor fora de loopback/input abre em automático).
    pub kind: String,
    /// Nome do dispositivo escolhido.
    pub device: String,
}

/// Configuração da janela de saída.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OutputConfig {
    /// Nome do monitor da saída (vazio = o primeiro que não é o do painel).
    pub monitor: String,
    /// Resolução desse monitor, para reencontrá-lo se o Windows trocar o nome.
    pub size: Option<[u32; 2]>,
    pub fullscreen: bool,
    /// Impede o Windows de apagar a tela/suspender enquanto o Pulso está aberto.
    pub keep_awake: bool,
    /// Limite de quadros por segundo da saída (0 = o da tela). 60 estável vale
    /// mais que oscilar entre 60 e 144, e alivia notebooks com vídeo integrado.
    pub max_fps: u32,
    /// Já passou pela troca do padrão para 60 fps (versões antigas usavam 0).
    pub fps60: bool,
    /// Sem projetor: "flutuante" (miniatura sempre por cima, ex.: sobre o
    /// Rekordbox), "janela" ou "escondida" (só o preview do painel; o visual
    /// e a gravação continuam em segundo plano).
    pub window_mode: String,
}

impl Default for OutputConfig {
    fn default() -> Self {
        Self { monitor: String::new(), size: None, fullscreen: true, keep_awake: true, max_fps: 60, fps60: true, window_mode: "flutuante".into() }
    }
}

/// Ableton Link (não existe no web).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LinkConfig {
    pub enabled: bool,
    /// Quanto à frente olhar na batida do Link (render + projetor), em ms.
    pub latency_ms: f32,
}

impl Default for LinkConfig {
    fn default() -> Self {
        Self { enabled: true, latency_ms: 20.0 }
    }
}

/// Gravação do set (não existe no web).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecConfig {
    /// Altura: 720, 1080 ou 2160 (largura em 16:9).
    pub height: u32,
    pub fps: u32,
    /// "h264" ou "hevc".
    pub codec: String,
    /// Pasta (vazio = Vídeos\Pulso).
    pub folder: String,
    /// Webcam em picture-in-picture só na gravação.
    pub pip: bool,
    /// Atraso do áudio no MP4 final (ms).
    pub sync_ms: f32,
    /// Além do MP4, guardar <nome> - video.mp4 e <nome> - audio.wav.
    pub tracks: bool,
    /// Ao parar, gerar cortes 9:16 dos drops com legenda e hashtags.
    pub clips: bool,
    /// Duração de cada corte (s).
    pub clip_secs: f32,
    /// Hashtags fixas do DJ.
    pub tags: String,
}

impl Default for RecConfig {
    fn default() -> Self {
        Self { height: 1080, fps: 60, codec: "h264".into(), folder: String::new(), pip: false, sync_ms: 0.0, tracks: false, clips: true, clip_secs: 15.0, tags: String::new() }
    }
}

/// Detecção de drop por áudio (não existe no web).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DropConfig {
    pub enabled: bool,
    /// Força da tensão no build-up e da explosão no drop (0..1.5).
    pub strength: f32,
    /// No drop, troca para o próximo tema com queima de flash.
    pub theme_on_drop: bool,
}

impl Default for DropConfig {
    fn default() -> Self {
        Self { enabled: true, strength: 1.0, theme_on_drop: false }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    pub theme: String,
    #[serde(flatten)]
    pub cur: ThemeParams,
    #[serde(rename = "sB")]
    pub s_b: f32,
    #[serde(rename = "sM")]
    pub s_m: f32,
    #[serde(rename = "sH")]
    pub s_h: f32,
    /// Escala de resolução interna (0.5, 0.75, 1, 1.5).
    pub q: f32,
    #[serde(rename = "trMode")]
    pub tr_mode: String,
    #[serde(rename = "trDur")]
    pub tr_dur: u32,
    #[serde(rename = "trAuto")]
    pub tr_auto: u32,
    #[serde(rename = "trKick")]
    pub tr_kick: bool,
    pub mirror: bool,
    pub auto: u32,
    pub speed: bool,
    #[serde(rename = "xfThemes")]
    pub xf_themes: bool,
    #[serde(rename = "xfA")]
    pub xf_a: String,
    #[serde(rename = "xfB")]
    pub xf_b: String,
    /// Ajustes guardados dos outros temas.
    pub store: BTreeMap<String, ThemeParams>,
    /// Mapeamento aprendido da FLX4 etc. (preservado como veio; usado na fase 4).
    pub flx: serde_json::Value,
    pub audio: AudioConfig,
    pub output: OutputConfig,
    pub link: LinkConfig,
    #[serde(rename = "drop")]
    pub drop_fx: DropConfig,
    /// Última webcam usada (nome do DirectShow).
    pub camera: Option<String>,
    pub rec: RecConfig,
    /// Presets por tema (ver `presets.rs`).
    pub presets: crate::presets::PresetMap,
    /// Segurança visual (o limitador de flash está sempre ligado).
    pub safety: SafetyConfig,
    /// Câmeras do set e direção automática.
    pub cams: CamsConfig,
    /// Estilo do set, por cima de qualquer tema.
    pub style: StyleConfig,
    /// Playlist do set (XML do Rekordbox) e preferências do DJ.
    pub set: SetConfig,
    /// O que cada pad do Pad FX e cada Beat FX faz (efeito sonoro → visual).
    pub fxmap: crate::fxmap::FxMap,
    /// Blocos do set (Abertura → Construção → Pico → Encerramento).
    pub blocks: BlocksConfig,
    /// Perfil de gênero escolhido (chave de `genre::PROFILES`; vazio = neutro).
    pub genre: String,
    /// Com a playlist do set, o perfil vem do gênero da faixa/playlist.
    pub genre_auto: bool,
    /// Procura versão nova no GitHub ao abrir e instala ao fechar.
    pub auto_update: bool,
    /// Logo por cima do visual.
    pub overlay: OverlayConfig,
    /// Brilho, contraste e reação à luz do ambiente.
    pub look: LookConfig,
    /// Tema Spectral (visão computacional).
    pub spectral: SpectralConfig,
    /// Perfil de desempenho: "economy", "balanced", "performance" ou "" (manual).
    pub perf: String,
    /// Resolução pedida às webcams (altura: 360, 540 ou 720) e fps.
    pub cam_h: u32,
    pub cam_fps: u32,
    /// Baixa a resolução interna sozinho quando a placa de vídeo não dá conta.
    pub dyn_res: bool,
    /// Resultado do benchmark da primeira abertura (vazio = ainda não rodou).
    pub perf_bench: String,
    /// Room Mapping (projetor no quarto). Desligado por padrão.
    pub room: crate::room::RoomConfig,
}

/// Perfis de desempenho (metas a validar, não garantias).
pub struct PerfProfile {
    pub key: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    /// escala do render, fps máximo da saída, gravação (altura, fps), webcams (altura, fps)
    pub q: f32,
    pub fps: u32,
    pub rec: (u32, u32),
    pub cam: (u32, u32),
}

pub const PERF: [PerfProfile; 3] = [
    PerfProfile { key: "economy", name: "Economy", desc: "Notebook só com vídeo integrado: render a 67%, 30 fps, grava 720p30, webcams 540p a 24 fps.", q: 0.67, fps: 30, rec: (720, 30), cam: (540, 24) },
    PerfProfile { key: "balanced", name: "Balanced", desc: "Integrado mais forte (Iris Xe, Radeon recente): render a 85%, 30 fps, grava 1080p30, webcams 720p30.", q: 0.85, fps: 30, rec: (1080, 30), cam: (720, 30) },
    PerfProfile { key: "performance", name: "Performance", desc: "Placa de vídeo dedicada: render 100%, 60 fps, grava 1080p60, webcams 720p30.", q: 1.0, fps: 60, rec: (1080, 60), cam: (720, 30) },
];

impl Params {
    /// Aplica um perfil de desempenho.
    pub fn apply_perf(&mut self, key: &str) {
        if let Some(pp) = PERF.iter().find(|x| x.key == key) {
            self.perf = pp.key.into();
            self.q = pp.q;
            self.output.max_fps = pp.fps;
            self.rec.height = pp.rec.0;
            self.rec.fps = pp.rec.1;
            self.cam_h = pp.cam.0;
            self.cam_fps = pp.cam.1;
        }
    }
}

/// Tema Spectral. Nada disto roda com outro tema no ar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpectralConfig {
    /// "auto", "contorno" (sem IA), "caixas" (IA: pessoas), "pose" (IA: pessoas + esqueleto).
    pub nivel: String,
    /// Estilo pronto: "ghost", "vigilancia", "esqueleto", "blackout", "cromatico".
    pub preset: String,
    pub caixas: bool,
    pub esqueleto: bool,
    /// Quantas caixas aparecem (0..1); o build-up aumenta, o drop acende todas.
    pub densidade: f32,
    /// Apagar o que está fora das caixas: 0 nunca, 1 sempre; "auto" usa os momentos.
    pub isolar: f32,
    pub isolar_auto: bool,
    /// Constelação: pontos ligados por linhas dentro dos corpos (0 desliga).
    pub constelacao: f32,
    /// Quanto do corpo cheio fica com a constelação ligada (0 só a rede).
    pub corpo: f32,
    /// Inverte a luz da câmera: o escuro vira corpo, a parede clara vira fundo preto.
    #[serde(default = "yes")]
    pub inverter: bool,
    /// Cortes rápidos entre planos (só esqueleto, caixa vazia, fluido, preto...): 0 parado, 1 sempre cortando.
    #[serde(default = "cortes")]
    pub cortes: f32,
}
fn cortes() -> f32 { 0.7 }
fn yes() -> bool { false }

impl Default for SpectralConfig {
    fn default() -> Self {
        Self { nivel: "auto".into(), preset: "vigilancia".into(), caixas: true, esqueleto: true, densidade: 0.6, isolar: 0.0, isolar_auto: true, constelacao: 0.35, corpo: 0.55, inverter: false, cortes: 0.7 }
    }
}

/// Ajuste de imagem. O automático lê a luz do lugar pelas câmeras.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LookConfig {
    /// "auto" (pelas câmeras), "escuro", "claro" ou "neutro".
    pub ambiente: String,
    pub brilho: f32,
    pub contraste: f32,
    pub saturacao: f32,
    pub gama: f32,
    /// Exposição automática da câmera no ar (clareia imagem escura de festa).
    pub cam_expo: bool,
}

impl Default for LookConfig {
    fn default() -> Self {
        Self { ambiente: "auto".into(), brilho: 0.0, contraste: 1.0, saturacao: 1.0, gama: 1.0, cam_expo: true }
    }
}

impl LookConfig {
    /// Ajuste final [brilho, contraste, saturação, gama]. `room`: luz do lugar
    /// medida pelas câmeras (0 escuro … 1 claro), se houver.
    pub fn adj(&self, room: Option<f32>) -> [f32; 4] {
        let k = match self.ambiente.as_str() {
            "escuro" => Some(0.0),
            "claro" => Some(1.0),
            "auto" => room.map(|r| ((r - 0.12) / (0.5 - 0.12)).clamp(0.0, 1.0)),
            _ => None,
        };
        // escuro: tira o excesso de brilho (a tela não cega a pista);
        // claro: mais brilho, contraste e cor para vencer a luz ambiente
        let (b, c, s, g) = match k {
            Some(k) => (-0.06 + 0.16 * k, 0.95 + 0.3 * k, 1.0 + 0.2 * k, 0.95 + 0.15 * k),
            None => (0.0, 1.0, 1.0, 1.0),
        };
        [b + self.brilho, c * self.contraste, s * self.saturacao, g * self.gama]
    }
}

/// Logo por cima do visual (projetor e gravação).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayConfig {
    /// "nenhum", "escudo" ou "png".
    pub mode: String,
    /// PNG do DJ (com transparência).
    pub png: String,
    /// Canto: "se", "sd", "ie", "id" (superior/inferior, esquerdo/direito) ou "centro".
    pub corner: String,
    /// Altura do logo em fração da altura da tela.
    pub size: f32,
    pub opacity: f32,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self { mode: "nenhum".into(), png: String::new(), corner: "id".into(), size: 0.14, opacity: 0.85 }
    }
}

/// Um trecho do set com estilo e temas próprios.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Block {
    pub name: String,
    pub style: StyleConfig,
    /// Temas permitidos (chaves); a troca automática fica entre eles.
    pub themes: Vec<String>,
    /// Duração para o avanço por tempo (0 = só na mão).
    pub minutes: f32,
}

impl Default for Block {
    fn default() -> Self {
        Self { name: "Bloco".into(), style: StyleConfig::default(), themes: vec![], minutes: 0.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BlocksConfig {
    pub enabled: bool,
    pub list: Vec<Block>,
    pub cur: usize,
    /// Avança sozinho quando o tempo do bloco acaba (na virada da frase).
    pub by_time: bool,
}

impl Default for BlocksConfig {
    fn default() -> Self {
        let s = |clima: f32, palette: &str, speed: f32, intensity: f32, density: f32, flash: f32| StyleConfig {
            clima,
            palette: palette.into(),
            speed,
            intensity,
            density,
            flash,
        };
        let b = |name: &str, style: StyleConfig, themes: &[&str], minutes: f32| Block {
            name: name.into(),
            style,
            themes: themes.iter().map(|t| t.to_string()).collect(),
            minutes,
        };
        Self {
            enabled: false,
            list: vec![
                b("Abertura", s(-0.5, "Ultravioleta", 0.5, 0.6, 0.5, 0.2), &["noite", "fosforo", "recorte"], 20.0),
                b("Construção", s(-0.2, "Lilás NQT", 0.85, 0.9, 0.9, 0.5), &["vhs", "reticula", "found", "xerox"], 25.0),
                b("Pico", s(0.3, "", 1.2, 1.3, 1.2, 0.8), &["pressao", "esfera", "xerox", "cyber"], 25.0),
                b("Encerramento", s(-0.6, "Galpão", 0.6, 0.7, 0.6, 0.3), &["analog", "noite", "recorte"], 15.0),
            ],
            cur: 0,
            by_time: false,
        }
    }
}

/// Playlist do set: de onde veio, qual está ativa, faixa atual e o que o DJ
/// definiu (gênero, energia, tema) por faixa e por playlist.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SetConfig {
    pub xml: String,
    pub playlist: String,
    pub cur: usize,
    pub tracks: std::collections::HashMap<String, crate::library::Pref>,
    pub playlists: std::collections::HashMap<String, crate::library::Pref>,
    /// Ordem montada no NOISQUETA por playlist (sobrepõe a do Rekordbox).
    pub orders: std::collections::HashMap<String, Vec<String>>,
}

/// Estilo do set (ver `style.rs` no app): vale para todos os temas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StyleConfig {
    /// -1 dark … 0 neutro … 1 colorido.
    pub clima: f32,
    /// Paleta travada para todos os temas ("" = a de cada tema).
    pub palette: String,
    /// Velocidade do movimento (0,25 hipnótico … 2 frenético).
    pub speed: f32,
    /// Força das deformações e impactos (0–2).
    pub intensity: f32,
    /// Quantidade de grão, agudo e glitch (0–2).
    pub density: f32,
    /// Quanto o kick e o drop clareiam (0–1; o limitador segue valendo).
    pub flash: f32,
}

impl Default for StyleConfig {
    fn default() -> Self {
        Self { clima: 0.0, palette: String::new(), speed: 1.0, intensity: 1.0, density: 1.0, flash: 1.0 }
    }
}

/// Câmeras do set: webcams guardadas (reabertas ao iniciar), celular e direção.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CamsConfig {
    /// Direção automática: corta entre as câmeras no tempo da música.
    pub auto: bool,
    /// Webcams do notebook (nome do DirectShow) e o papel de cada uma.
    pub webcams: Vec<(String, crate::director::Role)>,
    /// Servidor da câmera do celular ligado na abertura.
    pub phone: bool,
    /// Picture-in-picture da segunda câmera na gravação.
    pub pip_second: bool,
    /// Câmeras que não são a principal podem girar (rotação, caleidoscópio, Spiral).
    /// A principal nunca gira: é o foco da gravação.
    pub spin_secondary: bool,
    /// Em que momentos cada papel entra: [papel][groove, build-up, drop, breakdown].
    pub plan: [[bool; 4]; 4],
    /// Ritmo dos cortes: 0,5 = corta o dobro, 2 = metade.
    pub pace: f32,
    /// Dinamismo: impulso no corte e movimento lento entre cortes (0..1).
    pub motion: f32,
    /// Visual de cada câmera, pelo nome: lente, intensidade e tema próprio.
    pub looks: BTreeMap<String, CamLook>,
}

/// Visual próprio de uma câmera.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CamLook {
    /// 0 nenhuma, 1 olho de peixe, 2 câmera 360, 3 espelho de ônibus, 4 0.5x.
    pub lens: u8,
    pub amount: f32,
    /// Tema que entra junto com esta câmera ("" = o tema do momento).
    pub theme: String,
}

impl CamLook {
    pub const LENSES: [&'static str; 5] = ["sem lente", "olho de peixe", "câmera 360", "espelho de ônibus", "0.5x (ultra grande-angular)"];
}

impl Default for CamsConfig {
    fn default() -> Self {
        Self { auto: true, webcams: Vec::new(), phone: false, pip_second: true, spin_secondary: false, plan: [[true; 4]; 4], pace: 1.0, motion: 0.6, looks: BTreeMap::new() }
    }
}

/// Safe Mode: 2 flashes por segundo em vez de 3, flash e explosão bem mais
/// fracos e strobo do Beat FX desligado.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SafetyConfig {
    pub safe_mode: bool,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            theme: "xerox".into(),
            cur: ThemeParams::default(),
            s_b: 1.0,
            s_m: 1.0,
            s_h: 1.0,
            q: 1.0,
            tr_mode: "auto".into(),
            tr_dur: 2,
            tr_auto: 0,
            tr_kick: true,
            mirror: true,
            auto: 8,
            speed: true,
            xf_themes: true,
            xf_a: "xerox".into(),
            xf_b: "simas".into(),
            store: BTreeMap::new(),
            flx: serde_json::json!({ "learned": {} }),
            audio: AudioConfig { kind: "auto".into(), device: String::new() },
            output: OutputConfig::default(),
            link: LinkConfig::default(),
            drop_fx: DropConfig::default(),
            camera: None,
            rec: RecConfig::default(),
            presets: Default::default(),
            safety: Default::default(),
            cams: Default::default(),
            style: Default::default(),
            set: Default::default(),
            fxmap: Default::default(),
            blocks: Default::default(),
            genre: String::new(),
            genre_auto: true,
            auto_update: true,
            overlay: Default::default(),
            look: Default::default(),
            spectral: Default::default(),
            perf: String::new(),
            cam_h: 720,
            cam_fps: 30,
            dyn_res: true,
            perf_bench: String::new(),
            room: Default::default(),
        }
    }
}

impl Params {
    pub fn theme_id(&self) -> ThemeId {
        ThemeId::from_key(&self.theme).unwrap_or(ThemeId::Xerox)
    }

    /// `applyTheme` do web: guarda os ajustes do tema atual e carrega os do novo.
    pub fn apply_theme(&mut self, t: ThemeId) {
        let old = self.theme.clone();
        self.store.insert(old, self.cur.clone());
        self.theme = t.key().into();
        self.cur = self.store.get(t.key()).cloned().unwrap_or_else(t.def().d);
    }

    /// Ajustes de um tema qualquer (`paramsOf`).
    pub fn params_of(&self, t: ThemeId) -> ThemeParams {
        if t.key() == self.theme {
            self.cur.clone()
        } else {
            self.store.get(t.key()).cloned().unwrap_or_else(t.def().d)
        }
    }

    /// "Restaurar padrão do tema".
    pub fn reset_theme(&mut self) {
        let t = self.theme_id();
        self.cur = (t.def().d)();
        self.store.remove(t.key());
    }

    fn sanitize(&mut self) {
        // padrão novo: 60 fps (144 fps gastava CPU/GPU à toa ao lado do Rekordbox)
        if !self.output.fps60 {
            self.output.fps60 = true;
            if self.output.max_fps == 0 {
                self.output.max_fps = 60;
            }
        }
        // lista do Beat FX antiga (antes dos 22 do Rekordbox): troca pela nova, no Reverb
        if !self.fxmap.beat.contains(&crate::fxmap::SoundFx::Robot) {
            self.fxmap.beat = crate::fxmap::SoundFx::BEAT_UNLOCKED.to_vec();
            self.fxmap.beat_cur = 3;
        }
        self.fxmap.beat_cur = self.fxmap.beat_cur.min(self.fxmap.beat.len().saturating_sub(1));
        if !ORDER.iter().any(|t| t.key() == self.theme) {
            self.theme = "xerox".into();
        }
        for v in [&mut self.s_b, &mut self.s_m, &mut self.s_h] {
            *v = v.clamp(0.2, 3.0);
        }
        if !(0.25..=2.0).contains(&self.q) {
            self.q = 1.0;
        }
    }

    pub fn config_path() -> PathBuf {
        let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        let path = base.join(crate::APP_NAME).join("config.json");
        // o app se chamava Pulso: leva a config antiga na primeira abertura
        if !path.exists() {
            let old = base.join("Pulso").join("config.json");
            if old.exists() {
                if let Some(d) = path.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                let _ = std::fs::copy(&old, &path);
            }
        }
        path
    }

    pub fn load() -> Self {
        Self::load_from(&Self::config_path())
    }

    pub fn load_from(path: &std::path::Path) -> Self {
        let mut p = match std::fs::read_to_string(path) {
            Ok(s) => serde_json::from_str::<Params>(&s).unwrap_or_else(|e| {
                // guarda o arquivo ruim antes que o próximo save o sobrescreva
                let bak = path.with_extension("json.invalida");
                let _ = std::fs::copy(path, &bak);
                log::warn!("config inválida ({e}); cópia em {}; usando padrão", bak.display());
                Params::default()
            }),
            Err(_) => Params::default(),
        };
        p.sanitize();
        p
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match serde_json::to_string_pretty(self) {
            Ok(s) => {
                // grava num temporário e renomeia, para não corromper se cair no meio
                let tmp = path.with_extension("json.tmp");
                if std::fs::write(&tmp, s).is_ok() {
                    let _ = std::fs::rename(&tmp, &path);
                }
            }
            Err(e) => log::warn!("não salvei a config: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_estado_do_web() {
        // trecho no formato do localStorage 'pulso-v2'
        let web = r##"{"theme":"simas","flx":{"learned":{"masterCue":"150:99"}},"cB":"#b30000","cM":"#ff5200","cH":"#ffd500",
            "zoom":1,"warp":0.8,"rgb":0.7,"glitch":0.4,"solar":0.4,"mix":0.95,"trail":0.4,"spin":0.05,"flash":0.12,"kal":0,
            "grain":0.1,"contrast":0.2,"sB":1.3,"sM":1,"sH":1,"trMode":"auto","trDur":4,"trAuto":0,"trKick":true,"mirror":true,
            "auto":8,"speed":true,"q":1,"xfThemes":true,"xfA":"xerox","xfB":"simas","store":{}}"##;
        let p: Params = serde_json::from_str(web).unwrap();
        assert_eq!(p.theme_id(), ThemeId::Simas);
        assert_eq!(p.cur.c_b, "#b30000");
        assert_eq!(p.s_b, 1.3);
        assert_eq!(p.tr_dur, 4);
        assert_eq!(p.flx["learned"]["masterCue"], "150:99");
    }

    #[test]
    fn config_parcial_nao_e_descartada() {
        let p: Params = serde_json::from_str(r#"{"theme":"psy","trAuto":16,"zoom":0.5}"#).unwrap();
        assert_eq!(p.tr_auto, 16);
        assert_eq!(p.theme_id(), ThemeId::Psy);
        assert_eq!(p.cur.zoom, 0.5);
        assert_eq!(p.cur.c_m, "#ff0000");
    }

    #[test]
    fn troca_de_tema_guarda_ajustes() {
        let mut p = Params::default();
        p.cur.zoom = 0.33;
        p.apply_theme(ThemeId::Psy);
        assert_eq!(p.cur.c_b, "#ff2bd6");
        p.apply_theme(ThemeId::Xerox);
        assert_eq!(p.cur.zoom, 0.33);
    }
}
