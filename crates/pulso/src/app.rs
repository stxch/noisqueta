//! Duas janelas no mesmo device wgpu:
//! - controle (egui) no notebook, com preview pequeno, ~30 fps, sem esperar vsync;
//! - saída sem interface, em tela cheia no monitor escolhido, com vsync (Fifo).
//!
//! O visual é renderizado uma vez por quadro na resolução da saída e copiado
//! para a janela de saída e para o preview.

use crate::output;
use crate::recorder;
use crate::ui::{self, Action, MonInfo, Stats, UiCtx};
use crate::vis::Vis;
use anyhow::{Context, Result};
use pulso_audio::{AudioEngine, AudioStatus, DeviceInfo, DeviceKind, Source};
use pulso_core::transition::{next_theme, Transitions};
use pulso_link::{Link, LinkInfo};
use pulso_midi::{Controller, Effect, MidiIn};
use pulso_core::{hex_rgb, Params, Signals, ThemeId, ORDER};
use pulso_render::{Frame, Renderer, SafetyFrame, TrFrame};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};
use winit::window::{Fullscreen, Window, WindowId};

pub fn run() -> Result<()> {
    let el = EventLoop::new()?;
    el.set_control_flow(ControlFlow::Poll);
    let mut app = App::new();
    el.run_app(&mut app)?;
    app.p.save();
    crate::update::install_on_exit(&app.upd, app.upd_reopen);
    Ok(())
}

struct Surf {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

impl Surf {
    fn new(instance: &wgpu::Instance, adapter: &wgpu::Adapter, device: &wgpu::Device, window: Arc<Window>, vsync: bool) -> Result<Self> {
        let surface = instance.create_surface(window.clone())?;
        let caps = surface.get_capabilities(adapter);
        // formato sem sRGB: os valores do shader vão crus para a tela, como no WebGL
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb() && matches!(f, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm))
            .unwrap_or(caps.formats[0]);
        let present_mode = if vsync {
            wgpu::PresentMode::Fifo
        } else if caps.present_modes.contains(&wgpu::PresentMode::Mailbox) {
            wgpu::PresentMode::Mailbox
        } else if caps.present_modes.contains(&wgpu::PresentMode::Immediate) {
            wgpu::PresentMode::Immediate
        } else {
            wgpu::PresentMode::Fifo
        };
        let size = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode,
            // 1 quadro na fila: menos latência entre o som e a imagem
            desired_maximum_frame_latency: 1,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
        };
        surface.configure(device, &config);
        Ok(Self { window, surface, config })
    }

    fn resize(&mut self, device: &wgpu::Device) {
        let s = self.window.inner_size();
        if s.width == 0 || s.height == 0 {
            return;
        }
        if s.width != self.config.width || s.height != self.config.height {
            self.config.width = s.width;
            self.config.height = s.height;
            self.surface.configure(device, &self.config);
        }
    }

    fn acquire(&mut self, device: &wgpu::Device) -> Option<wgpu::SurfaceTexture> {
        let s = self.window.inner_size();
        if s.width == 0 || s.height == 0 {
            return None; // minimizada
        }
        self.resize(device);
        match self.surface.get_current_texture() {
            Ok(t) => Some(t),
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(device, &self.config);
                self.surface.get_current_texture().ok()
            }
            Err(e) => {
                log::debug!("surface: {e}");
                None
            }
        }
    }
}

struct Preview {
    tex: wgpu::Texture,
    raw: wgpu::TextureView,
    id: egui::TextureId,
    aspect: f32,
}

fn preview_texture(device: &wgpu::Device, aspect: f32) -> (wgpu::Texture, wgpu::TextureView, wgpu::TextureView) {
    let w = 640u32;
    let h = ((w as f32 / aspect.max(0.1)).round() as u32).clamp(64, 1280);
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("preview"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[wgpu::TextureFormat::Rgba8UnormSrgb],
    });
    let raw = tex.create_view(&Default::default());
    // o egui trata a textura como linear e converte de volta para gamma; lendo pela
    // view sRGB os valores voltam exatamente como o shader escreveu
    let srgb = tex.create_view(&wgpu::TextureViewDescriptor { format: Some(wgpu::TextureFormat::Rgba8UnormSrgb), ..Default::default() });
    (tex, raw, srgb)
}

struct Gpu {
    // mantidos vivos junto com as surfaces (e para recriar surfaces na fase 7)
    #[allow(dead_code)]
    instance: wgpu::Instance,
    #[allow(dead_code)]
    adapter: wgpu::Adapter,
    gpu_name: String,
    renderer: Renderer,
    ctrl: Surf,
    out: Surf,
    egui_ctx: egui::Context,
    egui_state: egui_winit::State,
    egui_rend: egui_wgpu::Renderer,
    preview: Preview,
}

enum MediaMsg {
    Item(pulso_media::Item),
    Error(String),
    /// Conteúdo de um `pulso-ddj-flx4.json` escolhido no diálogo.
    FlxImport(String),
    Info(String),
    /// Pasta das gravações escolhida no diálogo.
    RecFolder(String),
    /// Conteúdo de um `pulso-presets.json`.
    PresetImport(String),
}

/// Crossfader misturando dois temas (`XF` do web).
struct Xf {
    active: bool,
    v: f32,
    mode: u8,
    a: ThemeId,
    /// ajustes do tema da esquerda, copiados ao começar a mistura (sem clone por quadro)
    a_params: pulso_core::ThemeParams,
}

pub struct App {
    gpu: Option<Gpu>,
    pub p: Params,
    audio: AudioEngine,
    devices: Vec<DeviceInfo>,
    status: AudioStatus,
    vis: Vis,
    tr: Transitions,
    midi: MidiIn,
    link: Link,
    li: LinkInfo,
    last_link_beat: Option<i64>,
    last_drops: Option<u32>,
    ctl: Controller,
    xf: Xf,
    show_map: bool,
    sel_ctl: Option<usize>,
    sig: Signals,
    last: Instant,
    last_ctrl: Instant,
    /// Painel em foco: 30 fps; atrás do Rekordbox ou minimizado: 8 fps.
    ctrl_focused: bool,
    stats: Stats,
    acc: (u32, f32, f32, Instant), // quadros, soma ms, pior ms, início da janela
    monitors: Vec<MonInfo>,
    mons: Vec<output::Mon>,
    handles: Vec<winit::monitor::MonitorHandle>,
    out_on: Option<String>,
    /// Janela de saída escondida (sem projetor e modo "escondida").
    out_hidden: bool,
    mon_check: Instant,
    dirty: bool,
    last_save: Instant,
    media_tx: mpsc::Sender<MediaMsg>,
    media_rx: mpsc::Receiver<MediaMsg>,
    media: pulso_media::MediaList,
    /// Miniaturas das mídias já enviadas ao egui (id da mídia -> textura).
    thumbs: std::collections::HashMap<u64, egui::TextureHandle>,
    cameras: Vec<String>,
    ffmpeg_ok: bool,
    rec: Option<recorder::Recorder>,
    rec_finish: Arc<std::sync::Mutex<recorder::Finish>>,
    rec_started_ui: bool,
    preset_name: String,
    /// `--gravar N`: (segundos, já começou)
    auto_rec: Option<(f32, bool)>,
    /// Telemetria de desempenho (log a cada 5 s; CSV no modo --bench).
    tele: crate::telemetry::Telemetry,
    /// --bench N: fecha sozinho depois de N segundos; nome do cenário.
    bench: Option<(Instant, String)>,
    rec_scratch: Vec<u8>,
    rec_size: (u64, Instant),
    pip_stream: Option<pulso_media::ffmpeg::Stream>,
    partials: Vec<std::path::PathBuf>,
    sys: Arc<std::sync::Mutex<(Option<f32>, Option<(f32, f32)>)>>,
    sys_on: Arc<std::sync::atomic::AtomicBool>,
    /// Perfil por quadro (ms acumulados): mídia, espera da tela, envio, nº de quadros, painel.
    prof: [f32; 5],
    show_panel: bool,
    msg: String,
    msg_until: Instant,
    mods: ModifiersState,
    log_n: u32,
    /// Blackout pedido (B ou Pânico) e o nível atual, que desliza em ~0,4 s.
    blackout_on: bool,
    blackout: f32,
    /// HOLD: nada muda sozinho (troca automática de tema e de mídia, tema no
    /// drop); a reação ao som continua.
    hold: bool,
    t0: Instant,
    /// Início do último quadro (para o limite de fps).
    last_frame: Instant,
    /// Último drop detectado e último corte de câmera (temas da família Câmera).
    drop_at: Option<Instant>,
    cam_cut_at: Option<Instant>,
    cam_index: u32,
    /// Câmeras do set (webcams e celulares) e a direção automática.
    rig: pulso_cam::Rig,
    director: pulso_core::director::Director,
    /// Batidas contadas (para a direção) e desde o último drop.
    beat_n: u64,
    beats_since_drop: u32,
    /// Quadro da câmera precisa subir mesmo sem mudar (corte novo).
    cam_force: bool,
    drop_now: bool,
    qr: Option<egui::TextureHandle>,
    cams_started: bool,
    /// Momentos anotados na gravação (para os cortes curtos).
    rec_events: Vec<crate::clips::Event>,
    last_tension_hi: bool,
    /// Biblioteca do Rekordbox (XML) e faixas já tocadas nesta sessão.
    library: Option<pulso_core::library::Library>,
    played: Vec<String>,
    /// Faixas cujo arquivo não está no disco (calculado ao importar).
    missing: std::collections::HashSet<String>,
    /// Quando o bloco atual começou (avanço por tempo).
    block_at: Instant,
    /// Análise dos arquivos: cache (id → bruta, tom, tamanho do arquivo) e
    /// resultados chegando da thread de análise.
    analysis: std::collections::HashMap<String, (f32, String, u64)>,
    analysis_rx: Option<std::sync::mpsc::Receiver<(String, Option<(f32, String, u64)>)>>,
    analysis_prog: (usize, usize),
    /// Perfil de gênero vindo da faixa/playlist do set (chave).
    auto_genre: &'static str,
    /// A GPU caiu (callback do wgpu); recriar no próximo ciclo.
    gpu_lost: Arc<std::sync::atomic::AtomicBool>,
    /// Logo já carregado na GPU (modo + arquivo), para recarregar só quando muda.
    overlay_key: String,
    /// Atualização automática (thread de verificação/download).
    upd: crate::update::Shared,
    /// Fechar para atualizar e reabrir.
    upd_reopen: bool,
    quit: bool,
    /// Duração do último quadro (rastro independente do fps).
    frame_dt: f32,
    /// Última checagem de espaço em disco durante a gravação.
    disk_check: Instant,
    /// Performance Guard (T9) e quadros descartados na janela anterior.
    guard: crate::guard::Guard,
    guard_dropped: u64,
    /// Benchmark da primeira abertura rodando numa thread.
    first_bench: Option<std::sync::mpsc::Receiver<Result<(f32, f32, bool, String), String>>>,
    /// Resolução interna dinâmica (T7).
    dynres: crate::dynres::DynRes,
    /// Cópia pequena do visual para o preview no celular.
    grab: Option<crate::grab::Grab>,
    /// Room Mapping: só existe com o mapping ligado (desligado = nada alocado nem desenhado).
    mapper: Option<pulso_render::mapping::Mapper>,
    /// Editor do mapping: arrastar cantos na própria janela do projetor.
    map_edit: bool,
    map_sel: Option<usize>,
    /// Arrastando: (superfície, canto ou None = a superfície inteira, último ponto).
    map_drag: Option<(usize, Option<usize>, [f32; 2])>,
    out_cursor: [f32; 2],
    /// Ponto selecionado da superfície (ajuste fino pelo teclado).
    map_point: Option<usize>,
    /// Pontos colados ao ponto arrastado (canto 3D: a quina move as três faces).
    map_glue: Vec<(usize, usize)>,
    /// Waveform do master (Deck Visualizer): só alimentada quando alguém usa.
    wave: pulso_core::wave::WaveHistory,
    wave_buf: Vec<u8>,
    wave_n: u64,
    /// Captura de tela (fonte "tela", experimental): só existe com alguma superfície usando.
    screencap: Option<crate::screencap::ScreenCap>,
    screen_seq: u64,
    /// Tema Spectral: rastreador e detecções (só com o tema no ar).
    vision: crate::vision::Vision,
    vision_dets: Vec<crate::vision::Det>,
    vision_frame: u64,
    detector: Option<crate::detect::Detector>,
    vision_err: Option<String>,
    vision_seq: u64,
    vision_off_since: Option<Instant>,
    vision_install: std::sync::Arc<std::sync::Mutex<String>>,
    vision_installing: bool,
    vision_real: bool,
    /// Tema extra do mapping (um por vez, 640×360), criado só quando alguma superfície usa.
    extra: Option<(ThemeId, pulso_render::Renderer)>,
    extra_skip: bool,
    /// Coreografia das superfícies e Dual Director (só calculam com o mapping ligado).
    choreo: pulso_core::choreo::Choreo,
    dual: pulso_core::choreo::DualDirector,
    /// Brilho da projeção guiado pela câmera no ar (Fase 4) e último quadro medido.
    exp_guard: pulso_core::choreo::ExposureGuard,
    exp_frame: u64,
    /// Luz da câmera no ar: média rápida (exposição) e lenta (luz do lugar).
    cam_luma: f32,
    room_luma: Option<f32>,
    expo: f32,
}

fn source_of(p: &Params) -> Source {
    match p.audio.kind.as_str() {
        "loopback" => Source::Device { kind: DeviceKind::Loopback, name: p.audio.device.clone() },
        "input" => Source::Device { kind: DeviceKind::Input, name: p.audio.device.clone() },
        // automático; a demonstração também abre em automático
        _ => Source::Auto,
    }
}

impl App {
    fn new() -> Self {
        let p = Params::load();
        let p_auto_update = p.auto_update;
        let audio = AudioEngine::start(source_of(&p));
        audio.set_sens([p.s_b, p.s_m, p.s_h]);
        let (media_tx, media_rx) = mpsc::channel();
        let now = Instant::now();
        let mut ctl = Controller::new();
        ctl.preset.load_learned(&p.flx["learned"]);
        let rec_dir = if p.rec.folder.is_empty() { recorder::default_folder() } else { p.rec.folder.clone().into() };
        let partials = recorder::find_partials(&rec_dir);
        if !partials.is_empty() {
            log::warn!("{} gravação(ões) interrompida(s) em {}", partials.len(), rec_dir.display());
        }
        // arquivos na linha de comando (ou arrastados em cima do pulso.exe) entram na lista
        let args: Vec<String> = std::env::args().skip(1).collect();
        // --gravar N: grava N segundos sozinho, gera o MP4 e fecha (teste)
        let auto_rec = args.iter().position(|a| a == "--gravar").and_then(|i| args.get(i + 1)).and_then(|n| n.parse::<f32>().ok());
        // --bench N [--cenario X]: mede N segundos, grava CSV e fecha
        let bench_secs = args.iter().position(|a| a == "--bench").and_then(|i| args.get(i + 1)).and_then(|n| n.parse::<f32>().ok());
        let scenario = args.iter().position(|a| a == "--cenario").and_then(|i| args.get(i + 1)).cloned().unwrap_or_else(|| "livre".into());
        let files: Vec<std::path::PathBuf> = args
            .iter()
            .enumerate()
            .filter(|(i, a)| !a.starts_with("--") && !(*i > 0 && ["--gravar", "--bench", "--cenario"].contains(&args[i - 1].as_str())))
            .map(|(_, a)| a.into())
            .collect();
        if !files.is_empty() {
            load_media(files, media_tx.clone());
        }
        Self {
            gpu: None,
            p,
            audio,
            devices: pulso_audio::list_devices(),
            status: AudioStatus::default(),
            vis: Vis::default(),
            tr: Transitions::default(),
            midi: MidiIn::new(),
            link: Link::new(),
            li: LinkInfo::default(),
            last_link_beat: None,
            last_drops: None,
            ctl,
            xf: Xf { active: false, v: 0.5, mode: 0, a: ThemeId::Xerox, a_params: Default::default() },
            show_map: false,
            sel_ctl: None,
            sig: Signals::default(),
            last: now,
            last_ctrl: now,
            ctrl_focused: true,
            stats: Stats::default(),
            acc: (0, 0.0, 0.0, now),
            monitors: vec![],
            mons: vec![],
            handles: vec![],
            out_on: None,
            out_hidden: false,
            mon_check: now,
            dirty: false,
            last_save: now,
            media_tx,
            media_rx,
            media: Default::default(),
            thumbs: Default::default(),
            cameras: vec![],
            ffmpeg_ok: pulso_media::ffmpeg::ffmpeg_path().is_some(),
            rec: None,
            rec_finish: Arc::new(std::sync::Mutex::new(recorder::Finish::Working(String::new()))),
            rec_started_ui: false,
            preset_name: String::new(),
            auto_rec: auto_rec.map(|s| (s, false)),
            tele: crate::telemetry::Telemetry::new(bench_secs.is_some(), &scenario),
            bench: bench_secs.map(|s| (Instant::now() + Duration::from_secs_f32(s), scenario)),
            rec_scratch: Vec::new(),
            rec_size: (0, now),
            pip_stream: None,
            partials,
            sys: Default::default(),
            sys_on: Default::default(),
            prof: [0.0; 5],
            show_panel: true,
            msg: String::new(),
            msg_until: now,
            mods: ModifiersState::empty(),
            log_n: 0,
            blackout_on: false,
            blackout: 0.0,
            hold: false,
            t0: Instant::now(),
            last_frame: Instant::now(),
            drop_at: None,
            cam_cut_at: None,
            cam_index: 0,
            rig: pulso_cam::Rig::default(),
            director: Default::default(),
            beat_n: 0,
            beats_since_drop: 1000,
            cam_force: true,
            drop_now: false,
            qr: None,
            cams_started: false,
            rec_events: Vec::new(),
            last_tension_hi: false,
            library: None,
            played: Vec::new(),
            missing: Default::default(),
            block_at: Instant::now(),
            analysis: Default::default(),
            analysis_rx: None,
            analysis_prog: (0, 0),
            auto_genre: "",
            gpu_lost: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            overlay_key: String::new(),
            upd: crate::update::start(p_auto_update),
            upd_reopen: false,
            quit: false,
            frame_dt: 1.0 / 60.0,
            disk_check: Instant::now(),
            guard: Default::default(),
            guard_dropped: 0,
            first_bench: None,
            dynres: crate::dynres::DynRes::new(Instant::now()),
            grab: None,
            mapper: None,
            map_edit: false,
            map_sel: None,
            map_drag: None,
            out_cursor: [0.5, 0.5],
            map_point: None,
            map_glue: Vec::new(),
            wave: Default::default(),
            wave_buf: Vec::new(),
            wave_n: 0,
            screencap: None,
            screen_seq: 0,
            vision: Default::default(),
            vision_dets: Vec::new(),
            vision_frame: u64::MAX,
            detector: None,
            vision_err: None,
            vision_seq: 0,
            vision_off_since: None,
            vision_install: Default::default(),
            vision_installing: false,
            vision_real: false,
            extra: None,
            extra_skip: false,
            choreo: Default::default(),
            dual: Default::default(),
            exp_guard: Default::default(),
            exp_frame: u64::MAX,
            cam_luma: 0.4,
            room_luma: None,
            expo: 1.0,
        }
    }

    /// Caixas e esqueletos do tema Spectral para este quadro.
    fn spectral_vis(&mut self, vs: &pulso_core::Signals) -> [[f32; 4]; 128] {
        let sp = self.p.spectral.clone();
        self.vision_off_since = None;
        // IA: só com o nível pedindo, instalada, sem erro e sem a máquina apertada
        let dir = crate::detect::models_dir();
        let want_ai = sp.nivel != "contorno" && self.guard.level < 2 && self.vision_err.is_none() && !self.vision_installing && crate::detect::installed(&dir);
        if !want_ai {
            self.detector = None;
        } else if self.detector.is_none() {
            self.detector = Some(crate::detect::Detector::start(dir, 8.0, false));
        }
        if let Some(e) = self.detector.as_ref().and_then(|d| d.with_output(|o| o.err.clone())) {
            self.flash_msg(format!("Spectral: {e}"));
            self.vision_err = Some(e);
            self.detector = None;
        }
        let mut fresh = false;
        let cam = self.rig.cams.get(self.director.cur).filter(|c| c.alive());
        let new_frame = cam.is_some_and(|c| c.frames != self.vision_frame);
        self.vision_real = false;
        if let Some(d) = &self.detector {
            // proteção (Guard 1): metade da cadência
            *d.interval.lock().unwrap() = std::time::Duration::from_millis(if self.guard.level >= 1 { 333 } else { 166 });
            if let Some(c) = cam.filter(|_| new_frame) {
                if d.offer(&c.buf, c.w, c.h, c.nv12) {
                    self.vision_frame = c.frames;
                }
            }
            let pose = sp.nivel != "caixas";
            let seq = d.with_output(|o| {
                if o.backend.is_empty() {
                    return None;
                }
                Some((o.seq, o.dets.clone()))
            });
            if let Some((seq, dets)) = seq {
                self.vision_real = true;
                if seq != self.vision_seq {
                    self.vision_seq = seq;
                    self.vision_dets = dets;
                    if !pose {
                        for x in &mut self.vision_dets {
                            x.kp = None;
                        }
                    }
                    fresh = true;
                }
            }
        }
        if !self.vision_real {
            // sem IA (ou carregando): manchas claras do quadro novo
            if let Some(c) = cam.filter(|_| new_frame) {
                self.vision_frame = c.frames;
                self.vision.ornament(&c.buf, c.w, c.h, c.nv12, &mut self.vision_dets);
                fresh = true;
            }
        }
        let ttl = if self.vision_real { 0.45 } else { 0.8 };
        self.vision.update(&self.vision_dets, fresh, self.frame_dt, ttl);
        let drop = self.drop_at.map(|t| t.elapsed().as_secs_f32() < 4.0).unwrap_or(false);
        let mut density = (sp.densidade + vs.tension * 0.4).min(1.0);
        if drop {
            density = 1.0;
        }
        // isolar automático: um trecho de 4 batidas a cada 16, e no drop
        let isolate = if sp.isolar_auto { if drop || vs.beat_count % 16 >= 12 { 1.0 } else { sp.isolar } } else { sp.isolar };
        if sp.constelacao > 0.01 {
            let cam = self.rig.cams.get(self.director.cur).filter(|c| c.alive());
            self.vision.build_mask(cam.map(|c| (c.buf.as_slice(), c.w, c.h, c.nv12)));
        } else {
            self.vision.mask_ok = false;
        }
        let mut v = self.vision.pack(self.vision_real, density, sp.caixas, sp.esqueleto, isolate, vs.beat_count);
        v[63][1] = sp.constelacao;
        v[63][2] = sp.corpo;
        v[56][0] = if sp.inverter { 1.0 } else { 0.0 };
        v[56][1] = sp.cortes;
        v
    }

    fn flash_msg(&mut self, m: impl Into<String>) {
        self.msg = m.into();
        self.msg_until = Instant::now() + Duration::from_secs(4);
    }

    fn init_gpu(&mut self, el: &ActiveEventLoop) -> Result<()> {
        let ctrl_w = Arc::new(
            el.create_window(
                Window::default_attributes()
                    .with_title("NOISQUETA · controle")
                    .with_window_icon(app_icon())
                    .with_inner_size(winit::dpi::LogicalSize::new(1180.0, 760.0)),
            )?,
        );
        let out_w = Arc::new(
            el.create_window(
                Window::default_attributes().with_title("NOISQUETA · saída").with_window_icon(app_icon()).with_inner_size(winit::dpi::LogicalSize::new(960.0, 540.0)),
            )?,
        );
        let mut instance = pulso_render::instance();
        let probe = instance.create_surface(out_w.clone())?;
        let adapter = match pulso_render::request_adapter(Some(&probe), &instance) {
            Ok(a) => a,
            Err(e) => {
                log::warn!("DX12 indisponível ({e}); tentando outros backends");
                drop(probe);
                instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
                let probe = instance.create_surface(out_w.clone())?;
                pulso_render::request_adapter(Some(&probe), &instance).context("nenhuma GPU compatível")?
            }
        };
        let info = adapter.get_info();
        let gpu_name = format!("{} ({:?})", info.name, info.backend);
        log::info!("GPU: {gpu_name}");
        if self.p.perf_bench.is_empty() && self.p.perf.is_empty() && self.bench.is_none() {
            // primeira abertura: mede a placa de vídeo e escolhe o perfil sozinho
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::Builder::new()
                .name("noisqueta-benchmark".into())
                .spawn(move || {
                    let _ = tx.send(crate::snapshot::quick_bench().map_err(|e| e.to_string()));
                })
                .ok();
            self.first_bench = Some(rx);
        }
        {
            // teste real dos codificadores de vídeo (uma vez por placa/versão/tamanho)
            let o = self.rec_options();
            recorder::probe_in_background(info.name.clone(), o.w, o.h, o.fps, o.codec);
        }
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { label: Some("pulso"), required_features: pulso_render::timer::wanted_features(&adapter), ..Default::default() }))?;
        // erro da GPU vira log (não derruba o set); perda do dispositivo (driver
        // travou, placa trocou) pede para recriar tudo no próximo ciclo
        device.on_uncaptured_error(std::sync::Arc::new(|e| log::error!("erro da GPU: {e}")));
        let lost = self.gpu_lost.clone();
        device.set_device_lost_callback(move |reason, msg| {
            log::error!("GPU perdida ({reason:?}): {msg}");
            lost.store(true, std::sync::atomic::Ordering::Relaxed);
        });

        let out = Surf::new(&instance, &adapter, &device, out_w, true)?;
        let ctrl = Surf::new(&instance, &adapter, &device, ctrl_w.clone(), false)?;
        let (rw, rh) = self.render_size(out.config.width, out.config.height);
        let renderer = Renderer::new(device.clone(), queue, rw, rh)?;

        let egui_ctx = egui::Context::default();
        ui::style(&egui_ctx);
        let egui_state = egui_winit::State::new(
            egui_ctx.clone(),
            egui::ViewportId::ROOT,
            &ctrl_w,
            Some(ctrl_w.scale_factor() as f32),
            None,
            Some(device.limits().max_texture_dimension_2d as usize),
        );
        let mut egui_rend = egui_wgpu::Renderer::new(&device, ctrl.config.format, egui_wgpu::RendererOptions { dithering: false, ..Default::default() });
        let aspect = rw as f32 / rh as f32;
        let (tex, raw, srgb) = preview_texture(&device, aspect);
        let id = egui_rend.register_native_texture(&device, &srgb, wgpu::FilterMode::Linear);
        self.gpu = Some(Gpu {
            instance,
            adapter,
            gpu_name,
            renderer,
            ctrl,
            out,
            egui_ctx,
            egui_state,
            egui_rend,
            preview: Preview { tex, raw, id, aspect },
        });
        self.refresh_monitors(el);
        self.apply_output();
        output::keep_awake(self.p.output.keep_awake);
        Ok(())
    }

    /// Recria janelas, renderizador e painel depois que a GPU caiu. Uma
    /// gravação em andamento é fechada antes (o que foi gravado vira MP4).
    fn recover_gpu(&mut self, el: &ActiveEventLoop) {
        log::warn!("recriando a GPU");
        if self.rec.is_some() {
            self.rec_toggle();
        }
        self.gpu = None;
        self.thumbs.clear();
        self.qr = None;
        self.grab = None;
        self.overlay_key.clear();
        self.cam_force = true;
        self.media.reload();
        match self.init_gpu(el) {
            Ok(()) => self.flash_msg("A placa de vídeo reiniciou; o NOISQUETA voltou sozinho."),
            Err(e) => {
                log::error!("não consegui recriar a GPU: {e:#}");
                el.exit();
            }
        }
    }

    /// Carrega o logo na GPU quando o modo ou o arquivo mudam.
    fn overlay_sync(&mut self) {
        let o = &self.p.overlay;
        let key = format!("{}|{}", o.mode, if o.mode == "png" { o.png.as_str() } else { "" });
        if key == self.overlay_key {
            return;
        }
        let Some(g) = self.gpu.as_mut() else { return };
        self.overlay_key = key;
        if o.mode == "onda" {
            return;
        }
        let img = match o.mode.as_str() {
            "escudo" => image::load_from_memory(include_bytes!("../assets/icone-256.png")).ok(),
            "png" if !o.png.is_empty() => match image::open(&o.png) {
                Ok(i) => Some(i),
                Err(e) => {
                    log::warn!("logo {}: {e}", o.png);
                    None
                }
            },
            _ => None,
        };
        match img {
            Some(i) => {
                let mut i = i.to_rgba8();
                if o.mode == "escudo" {
                    // o fundo preto do ícone some: só o escudo fica por cima
                    for p in i.pixels_mut() {
                        if p[0] < 24 && p[1] < 24 && p[2] < 24 {
                            p[3] = 0;
                        }
                    }
                }
                let (w, h) = i.dimensions();
                g.renderer.set_overlay_rgba(w, h, &i);
            }
            None => g.renderer.set_overlay_rgba(1, 1, &[0, 0, 0, 0]),
        }
    }

    /// Retângulo do logo em pixels do quadro renderizado.
    fn overlay_rect(&self) -> Option<[f32; 5]> {
        let o = &self.p.overlay;
        if o.mode == "nenhum" {
            return None;
        }
        let g = self.gpu.as_ref()?;
        let (ow, oh) = g.renderer.overlay_size();
        if ow <= 1 {
            return None;
        }
        let (rw, rh) = g.renderer.size();
        let h = rh as f32 * o.size.clamp(0.04, 0.6);
        let w = h * ow as f32 / oh as f32;
        let m = rh as f32 * 0.03;
        let (x, y) = match o.corner.as_str() {
            "se" => (m, m),
            "sd" => (rw as f32 - w - m, m),
            "ie" => (m, rh as f32 - h - m),
            "centro" => ((rw as f32 - w) * 0.5, (rh as f32 - h) * 0.5),
            _ => (rw as f32 - w - m, rh as f32 - h - m),
        };
        Some([x, y, w, h, o.opacity.clamp(0.0, 1.0)])
    }

    /// Quadros por segundo do visual: sem projetor e gravando, o ritmo é o da
    /// gravação (renderizar 60 para gravar 30 é desperdício); senão o limite da saída.
    fn target_fps(&self) -> u32 {
        let cap = self.p.output.max_fps;
        match &self.rec {
            Some(r) if self.out_on.is_none() => {
                let f = r.opts.fps.max(1);
                if cap > 0 { f.min(cap) } else { f }
            }
            _ => cap,
        }
    }

    fn render_size(&self, w: u32, h: u32) -> (u32, u32) {
        // sem projetor e sem gravar (miniatura ou escondida): ninguém vê em tela cheia,
        // então renderiza do tamanho do preview do painel (gravando, quem manda é a gravação)
        let (w, h) = if self.out_on.is_none() && self.p.output.window_mode != "janela" { (960, 540) } else { (w, h) };
        let q = self.p.q * if self.p.dyn_res { self.dynres.scale() } else { 1.0 };
        (((w as f32) * q).round().max(2.0) as u32, ((h as f32) * q).round().max(2.0) as u32)
    }

    fn refresh_monitors(&mut self, el: &ActiveEventLoop) {
        self.handles = el.available_monitors().collect();
        self.mons = self
            .handles
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let s = m.size();
                let pos = m.position();
                output::Mon {
                    name: m.name().unwrap_or_else(|| format!("tela {}", i + 1)),
                    w: s.width,
                    h: s.height,
                    hz: m.refresh_rate_millihertz().map(|r| (r as f32 / 1000.0).round() as u32).unwrap_or(0),
                    x: pos.x,
                    y: pos.y,
                }
            })
            .collect();
        self.monitors = self.mons.iter().map(|m| MonInfo { label: output::label(m), name: m.name.clone() }).collect();
    }

    /// Monitor da saída (ver `output::choose`).
    fn output_monitor(&self) -> Option<winit::monitor::MonitorHandle> {
        let g = self.gpu.as_ref()?;
        let ctrl = g.ctrl.window.current_monitor().and_then(|m| m.name());
        let i = output::choose(&self.mons, &self.p.output.monitor, self.p.output.size, ctrl.as_deref())?;
        self.handles.get(i).cloned()
    }

    fn apply_output(&mut self) {
        let target = if self.p.output.fullscreen { self.output_monitor() } else { None };
        let Some(g) = self.gpu.as_ref() else { return };
        match target {
            Some(m) => {
                let name = m.name();
                let s = m.size();
                g.out.window.set_visible(true);
                g.out.window.set_window_level(winit::window::WindowLevel::Normal);
                g.out.window.set_decorations(true);
                g.out.window.set_fullscreen(Some(Fullscreen::Borderless(Some(m))));
                g.out.window.set_cursor_visible(false);
                log::info!("saída em tela cheia em {name:?} ({}×{})", s.width, s.height);
                // se a tela foi reencontrada pela resolução, passa a valer o nome novo
                if !self.p.output.monitor.is_empty() {
                    if let Some(n) = &name {
                        if *n != self.p.output.monitor {
                            log::info!("monitor {} agora se chama {n}", self.p.output.monitor);
                            self.p.output.monitor = n.clone();
                            self.dirty = true;
                        }
                    }
                    self.p.output.size = Some([s.width, s.height]);
                }
                self.out_on = name;
                self.out_hidden = false;
            }
            None => {
                g.out.window.set_fullscreen(None);
                g.out.window.set_cursor_visible(true);
                self.out_on = None;
                use winit::window::WindowLevel;
                match self.p.output.window_mode.as_str() {
                    "escondida" => {
                        g.out.window.set_visible(false);
                        self.out_hidden = true;
                    }
                    "janela" => {
                        g.out.window.set_visible(true);
                        g.out.window.set_decorations(true);
                        g.out.window.set_window_level(WindowLevel::Normal);
                        let _ = g.out.window.request_inner_size(winit::dpi::LogicalSize::new(960.0, 540.0));
                        self.out_hidden = false;
                    }
                    _ => {
                        // miniatura sempre por cima, no canto inferior direito da tela do painel
                        g.out.window.set_visible(true);
                        g.out.window.set_decorations(false);
                        g.out.window.set_window_level(WindowLevel::AlwaysOnTop);
                        let _ = g.out.window.request_inner_size(winit::dpi::LogicalSize::new(400.0, 225.0));
                        if let Some(m) = g.ctrl.window.current_monitor() {
                            let (ms, mp, sf) = (m.size(), m.position(), m.scale_factor());
                            let (w, h) = ((400.0 * sf) as i32, (225.0 * sf) as i32);
                            let pad = (24.0 * sf) as i32;
                            g.out.window.set_outer_position(winit::dpi::PhysicalPosition::new(mp.x + ms.width as i32 - w - pad, mp.y + ms.height as i32 - h - pad * 3));
                        }
                        self.out_hidden = false;
                    }
                }
                if self.p.output.fullscreen && self.handles.len() < 2 {
                    self.flash_msg("Só uma tela conectada: a saída fica em janela. Ligue o projetor (Win+P → Estender).");
                }
            }
        }
    }

    /// Projetor conectado/desconectado com o set rodando.
    fn check_monitors(&mut self, el: &ActiveEventLoop) {
        if self.mon_check.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.mon_check = Instant::now();
        let before = self.mons.clone();
        self.refresh_monitors(el);
        if before != self.mons {
            log::info!("monitores mudaram: {:?}", self.monitors.iter().map(|m| &m.label).collect::<Vec<_>>());
            let want = if self.p.output.fullscreen { self.output_monitor().and_then(|m| m.name()) } else { None };
            if want != self.out_on {
                self.apply_output();
                if self.out_on.is_none() && self.p.output.fullscreen {
                    self.flash_msg("Projetor desconectado: saída voltou para uma janela.");
                } else if self.out_on.is_some() {
                    self.flash_msg("Projetor conectado: saída em tela cheia.");
                }
            }
        }
    }

    /// `setTheme` do web: transição (ou espera o kick); `instant` = corte seco.
    fn set_theme(&mut self, t: ThemeId, instant: bool) {
        // emergência: troca de tema em corte seco (sem dois temas na tela)
        let instant = instant || self.guard.level >= 3;
        self.tr.request(&mut self.p, t, instant, self.sig.bpm);
        self.dirty = true;
    }

    fn open_media_dialog(&self) {
        let tx = self.media_tx.clone();
        // diálogo e decodificação fora da thread principal: o visual não trava
        std::thread::spawn(move || {
            let f = rfd::FileDialog::new()
                .add_filter("Imagens, GIFs e vídeos", &["png", "jpg", "jpeg", "gif", "webp", "bmp", "mp4", "mov", "mkv", "webm", "avi", "m4v"])
                .pick_files();
            if let Some(paths) = f {
                load_media(paths, tx);
            }
        });
    }

    /// Webcam (tecla W): seleciona a que já está na lista ou abre a escolhida.
    fn webcam(&mut self, name: Option<String>) {
        if name.is_none() {
            if let Some(i) = self.media.items.iter().position(|x| x.kind == pulso_media::Kind::Cam) {
                self.media.select(i as i64);
                return;
            }
        }
        if self.cameras.is_empty() {
            self.cameras = pulso_media::ffmpeg::list_cameras();
        }
        let Some(name) = name.or_else(|| self.p.camera.clone().filter(|c| self.cameras.contains(c))).or_else(|| self.cameras.first().cloned()) else {
            self.flash_msg("Nenhuma webcam encontrada.");
            return;
        };
        self.p.camera = Some(name.clone());
        self.dirty = true;
        self.flash_msg(format!("Abrindo a webcam {name}…"));
        let tx = self.media_tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(match pulso_media::load_camera(&name) {
                Ok(it) => MediaMsg::Item(it),
                Err(e) => MediaMsg::Error(format!("Webcam: {e}")),
            });
        });
    }

    /// Pedidos da FLX4 (o que o `act`/`onPad` do web fazia fora do módulo MIDI).
    fn handle_effect(&mut self, e: Effect) {
        match e {
            // com uma playlist do set ativa, LOAD/BROWSE apertado avançam a faixa
            Effect::ThemeStep { step, .. } if !self.set_ids().is_empty() => {
                let n = (self.p.set.cur as i64 + step as i64).max(0) as usize;
                self.set_track(n);
            }
            Effect::ThemeStep { step, instant } => self.set_theme(next_theme(self.p.theme_id(), step), instant),
            Effect::MediaStep(d) => self.media.step(d as i64),
            Effect::MediaSelect(i) => {
                if i < self.media.items.len() {
                    self.media.select(i as i64);
                }
            }
            Effect::ToggleAutoTheme => {
                self.p.tr_auto = if self.p.tr_auto > 0 { 0 } else { 32 };
                self.tr.since_theme = 0;
                self.dirty = true;
            }
            Effect::ToggleKal => {
                self.p.cur.kal = if self.p.cur.kal > 1.5 { 0.0 } else { 8.0 };
                self.dirty = true;
            }
            Effect::Crossfader(v) => {
                if self.p.xf_themes {
                    self.on_xfader(v);
                }
            }
            Effect::Learned => self.save_learned(),
        }
    }

    fn rec_folder(&self) -> std::path::PathBuf {
        if self.p.rec.folder.is_empty() { recorder::default_folder() } else { self.p.rec.folder.clone().into() }
    }

    fn rec_options(&self) -> recorder::RecOptions {
        let h = match self.p.rec.height {
            720 => 720,
            2160 => 2160,
            _ => 1080,
        };
        recorder::RecOptions {
            w: h * 16 / 9,
            h,
            fps: if self.p.rec.fps == 30 { 30 } else { 60 },
            codec: if self.p.rec.codec == "hevc" { recorder::Codec::Hevc } else { recorder::Codec::H264 },
            folder: self.rec_folder(),
            sync_ms: self.p.rec.sync_ms,
            tracks: self.p.rec.tracks,
        }
    }

    fn rec_toggle(&mut self) {
        if let Some(r) = self.rec.take() {
            if let Some(g) = self.gpu.as_mut() {
                g.renderer.rec_end();
            }
            self.pip_stream = None;
            log::info!("gravação parada: {:.0} s, {} quadros", r.elapsed().as_secs_f32(), r.stats.written.load(std::sync::atomic::Ordering::Relaxed));
            let clips = self.p.rec.clips.then(|| {
                let mut themes: Vec<String> = self.rec_events.iter().filter_map(|e| e.kind.strip_prefix("tema:").map(String::from)).collect();
                themes.push(self.p.theme.clone());
                (
                    std::mem::take(&mut self.rec_events),
                    crate::clips::ClipOpts { secs: self.p.rec.clip_secs.clamp(5.0, 60.0), tags: self.p.rec.tags.clone(), themes },
                )
            });
            r.stop(self.rec_finish.clone(), clips);
            return;
        }
        let opts = self.rec_options();
        // espaço em disco: 1080p60 grava ~11 GB por hora; com menos de 2 GB nem começa
        if let Some(free) = recorder::free_space(&opts.folder) {
            if free < 2_000_000_000 {
                self.flash_msg(format!("Pouco espaço em disco ({:.1} GB livres): libere espaço ou escolha outra pasta antes de gravar.", free as f64 / 1e9));
                return;
            }
        }
        let Some(g) = self.gpu.as_mut() else { return };
        g.renderer.rec_begin(opts.w, opts.h);
        match recorder::Recorder::start(opts, self.audio.tap()) {
            Ok(r) => {
                self.rec = Some(r);
                self.rec_events.clear();
                if let Ok(mut f) = self.rec_finish.lock() {
                    *f = recorder::Finish::Working(String::new());
                }
                self.rec_started_ui = true;
                // PiP: se a webcam não está na lista de mídias, abre uma só para a gravação
                if self.p.rec.pip && !self.media.has_cam() && self.rig.cams.is_empty() {
                    let cam = self.p.camera.clone().or_else(|| pulso_media::ffmpeg::list_cameras().into_iter().next());
                    if let Some(cam) = cam {
                        match pulso_media::ffmpeg::Stream::open(pulso_media::ffmpeg::Input::Camera(&cam), 640, 360, 30.0) {
                            Ok(s) => self.pip_stream = Some(s),
                            Err(e) => self.flash_msg(format!("Webcam do picture-in-picture: {e}")),
                        }
                    }
                }
                self.start_sys_meter();
            }
            Err(e) => {
                g.renderer.rec_end();
                self.flash_msg(format!("Não consegui começar a gravar: {e:#}"));
            }
        }
    }

    /// CPU e GPU (nvidia-smi) a cada 2 s, numa thread, enquanto grava.
    fn start_sys_meter(&self) {
        let out = self.sys.clone();
        let on = self.sys_on.clone();
        if on.swap(true, std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        std::thread::spawn(move || {
            let mut cpu = recorder::CpuMeter::new();
            cpu.sample();
            while on.load(std::sync::atomic::Ordering::Relaxed) {
                std::thread::sleep(Duration::from_secs(2));
                let c = cpu.sample();
                let g = recorder::nvidia_usage();
                if let Ok(mut s) = out.lock() {
                    *s = (c, g);
                }
            }
        });
    }

    fn rec_recover(&mut self, i: usize) {
        let Some(base) = self.partials.get(i).cloned() else { return };
        self.partials.remove(i);
        let fin = self.rec_finish.clone();
        let (sync, tracks) = (self.p.rec.sync_ms, self.p.rec.tracks);
        if let Ok(mut f) = fin.lock() {
            *f = recorder::Finish::Working("Recuperando a gravação interrompida…".into());
        }
        std::thread::spawn(move || {
            let r = recorder::finalize(&base, sync, tracks);
            if let Ok(mut f) = fin.lock() {
                *f = match r {
                    Ok(p) => recorder::Finish::Done(p),
                    Err(e) => recorder::Finish::Failed(format!("{e:#}")),
                };
            }
        });
    }

    /// Uma batida para a direção de câmeras (`b`: contagem do Link ou dos kicks).
    /// Perfil de gênero em uso.
    fn genre(&self) -> &'static pulso_core::genre::Profile {
        if self.p.genre_auto && !self.auto_genre.is_empty() {
            return pulso_core::genre::by_key(self.auto_genre);
        }
        pulso_core::genre::by_key(&self.p.genre)
    }

    fn cam_beat(&mut self, b: u64) {
        self.beat_n = b;
        // blocos por tempo: avança na virada da frase (16 batidas)
        if self.p.blocks.enabled && self.p.blocks.by_time && b % 16 == 0 {
            let m = self.p.blocks.list.get(self.p.blocks.cur).map(|x| x.minutes).unwrap_or(0.0);
            if m > 0.0 && self.block_at.elapsed().as_secs_f32() >= m * 60.0 && self.p.blocks.cur + 1 < self.p.blocks.list.len() {
                let n = self.p.blocks.cur + 1;
                self.block_enter(n);
            }
        }
        self.beats_since_drop = self.beats_since_drop.saturating_add(1);
        if !self.p.cams.auto || self.rig.cams.len() < 2 {
            return;
        }
        let info = self.rig.info();
        if let Some(n) = self.director.on_beat(&info, self.sig.tension, self.beats_since_drop, b, self.hold) {
            self.cam_cut(n);
        }
    }

    /// Reabre as webcams guardadas e o servidor do celular (uma vez, na abertura).
    fn start_cams(&mut self) {
        self.cams_started = true;
        if self.p.blocks.enabled {
            let c = self.p.blocks.cur;
            self.block_enter(c);
        }
        if !self.p.set.xml.is_empty() {
            let x = self.p.set.xml.clone();
            self.load_xml(&x, false);
        }
        self.rig.cam_h = self.p.cam_h;
        self.rig.cam_fps = self.p.cam_fps;
        for (name, role) in self.p.cams.webcams.clone() {
            if let Err(e) = self.rig.add_webcam(&name, role) {
                log::warn!("webcam {name}: {e:#}");
            }
        }
        if self.p.cams.phone {
            self.phone_start();
        }
    }

    fn analysis_path() -> std::path::PathBuf {
        pulso_core::Params::config_path().with_file_name("analise.json")
    }

    /// Lê o cache da análise e põe na biblioteca (energia relativa à biblioteca).
    fn analysis_load(&mut self) {
        if let Ok(s) = std::fs::read_to_string(Self::analysis_path()) {
            if let Ok(v) = serde_json::from_str::<std::collections::HashMap<String, (f32, String, u64)>>(&s) {
                self.analysis = v;
            }
        }
        self.analysis_apply();
    }

    fn analysis_apply(&mut self) {
        let Some(lib) = self.library.as_mut() else { return };
        let ids: Vec<&String> = self.analysis.keys().collect();
        let raws: Vec<f32> = ids.iter().map(|k| self.analysis[*k].0).collect();
        let es = pulso_audio::offline::relative_energy(&raws);
        lib.auto = ids.iter().zip(es).map(|(k, e)| ((*k).clone(), (e, self.analysis[*k].1.clone()))).collect();
    }

    fn analysis_save(&self) {
        if let Ok(s) = serde_json::to_string(&self.analysis) {
            let _ = std::fs::write(Self::analysis_path(), s);
        }
    }

    /// Analisa (em segundo plano, um arquivo por vez) as faixas da playlist que
    /// ainda não têm análise ou cujo arquivo mudou.
    fn analysis_start(&mut self) {
        if self.analysis_rx.is_some() {
            return;
        }
        let Some(lib) = &self.library else { return };
        let todo: Vec<(String, String, u64, f32)> = self
            .set_ids()
            .into_iter()
            .filter_map(|id| {
                let t = lib.tracks.get(&id)?;
                let size = std::fs::metadata(&t.location).ok()?.len();
                match self.analysis.get(&id) {
                    Some(c) if c.2 == size => None,
                    _ => Some((id, t.location.clone(), size, t.bpm)),
                }
            })
            .collect();
        if todo.is_empty() {
            self.flash_msg("Todas as faixas desta playlist já estão analisadas.");
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.analysis_prog = (0, todo.len());
        self.analysis_rx = Some(rx);
        let _ = std::thread::Builder::new().name("noisqueta-analise".into()).spawn(move || {
            for (id, loc, size, bpm) in todo {
                let r = pulso_audio::offline::analyze_file(std::path::Path::new(&loc), 360.0).ok().map(|(m, key)| (m.raw(bpm), key, size));
                if tx.send((id, r)).is_err() {
                    return;
                }
            }
        });
    }

    fn analysis_poll(&mut self) {
        let Some(rx) = &self.analysis_rx else { return };
        let mut got = false;
        let mut ended = false;
        loop {
            match rx.try_recv() {
                Ok((id, r)) => {
                    self.analysis_prog.0 += 1;
                    if let Some(v) = r {
                        self.analysis.insert(id, v);
                    }
                    got = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    ended = true;
                    break;
                }
            }
        }
        if got {
            self.analysis_apply();
            if self.analysis_prog.0 % 10 == 0 {
                self.analysis_save();
            }
        }
        if ended {
            self.analysis_rx = None;
            self.analysis_save();
            self.flash_msg(format!("Análise pronta: {} faixas.", self.analysis_prog.0));
        }
    }

    fn load_xml(&mut self, path: &str, announce: bool) {
        match std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|s| pulso_core::library::parse_rekordbox_xml(&s)) {
            Ok(lib) => {
                if announce {
                    self.flash_msg(format!("Rekordbox: {} faixas, {} playlists. Escolha a playlist do set.", lib.tracks.len(), lib.playlists.len()));
                }
                self.missing = lib.tracks.values().filter(|t| !t.location.is_empty() && !std::path::Path::new(&t.location).exists()).map(|t| t.id.clone()).collect();
                self.library = Some(lib);
                self.analysis_load();
                self.p.set.xml = path.to_string();
                self.dirty = true;
            }
            Err(e) => self.flash_msg(format!("Não consegui ler o XML do Rekordbox: {e}")),
        }
    }

    /// Faixas da playlist ativa.
    fn set_ids(&self) -> Vec<String> {
        let Some(lib) = &self.library else { return vec![] };
        let base = lib.playlists.iter().find(|p| p.name == self.p.set.playlist).map(|p| p.tracks.clone()).unwrap_or_default();
        // ordem montada aqui, se ainda tiver as mesmas faixas
        match self.p.set.orders.get(&self.p.set.playlist) {
            Some(o) if o.len() == base.len() && o.iter().all(|x| base.contains(x)) => o.clone(),
            _ => base,
        }
    }

    /// Vai para a faixa `i` da playlist: aplica o tema e a energia que o DJ
    /// definiu (faixa > playlist) e marca como tocada.
    fn set_track(&mut self, i: usize) {
        let ids = self.set_ids();
        if ids.is_empty() {
            return;
        }
        let i = i.min(ids.len() - 1);
        self.p.set.cur = i;
        let id = ids[i].clone();
        if !self.played.contains(&id) {
            self.played.push(id.clone());
        }
        let pref = pulso_core::library::pref_of(&id, &self.p.set.tracks, self.p.set.playlists.get(&self.p.set.playlist));
        if let Some(t) = ThemeId::from_key(&pref.theme) {
            if t != self.p.theme_id() {
                self.set_theme(t, false);
            }
        }
        if let Some(m) = &pref.memory {
            // memória visual: volta o visual exato que o DJ guardou
            if let Some(t) = ThemeId::from_key(&m.theme) {
                if t != self.p.theme_id() {
                    self.set_theme(t, false);
                }
                self.p.store.insert(m.theme.clone(), m.params.clone());
                if !self.tr.active {
                    self.p.cur = m.params.clone();
                }
            }
            self.p.style = m.style.clone();
        } else if pref.energy > 0 {
            // energia orienta peso e densidade, não brilho
            let e = pref.energy as f32;
            self.p.style.intensity = 0.55 + e * 0.095;
            self.p.style.density = 0.6 + e * 0.07;
        }
        // perfil de gênero: gênero do DJ > nome da playlist > gênero do Rekordbox
        let rb = self.library.as_ref().and_then(|l| l.tracks.get(&id)).map(|t| t.genre.clone()).unwrap_or_default();
        self.auto_genre = [pref.genre.as_str(), self.p.set.playlist.as_str(), rb.as_str()]
            .iter()
            .find_map(|t| pulso_core::genre::guess(t))
            .map(|p| p.key)
            .unwrap_or("");
        if let Some(t) = self.library.as_ref().and_then(|l| l.tracks.get(&id)) {
            self.flash_msg(format!("Tocando: {} — {}", t.name, t.artist));
        }
        self.dirty = true;
    }

    fn phone_start(&mut self) {
        if self.rig.phones.is_some() {
            return;
        }
        let dir = pulso_core::Params::config_path().parent().map(|d| d.to_path_buf()).unwrap_or_default();
        match pulso_cam::PhoneServer::start(&dir, self.rec_folder()) {
            Ok(s) => {
                self.flash_msg(format!("Câmera do celular: abra {} no celular (mesmo Wi-Fi) e aceite o aviso de segurança.", s.url));
                self.rig.phones = Some(s);
                self.p.cams.phone = true;
                self.dirty = true;
            }
            Err(e) => self.flash_msg(format!("Não consegui ligar a câmera do celular: {e:#}")),
        }
    }

    /// Entra no bloco `i`: aplica o estilo, limita a troca automática aos temas
    /// do bloco e, se o tema atual não estiver entre eles, vai para o primeiro.
    fn block_enter(&mut self, i: usize) {
        let n = self.p.blocks.list.len();
        if n == 0 {
            return;
        }
        let i = i.min(n - 1);
        self.p.blocks.cur = i;
        self.block_at = Instant::now();
        let b = self.p.blocks.list[i].clone();
        self.p.style = b.style.clone();
        self.tr.pool = b.themes.iter().filter_map(|k| ThemeId::from_key(k)).collect();
        if let Some(&first) = self.tr.pool.first() {
            if !self.tr.pool.contains(&self.p.theme_id()) {
                self.set_theme(first, false);
            }
        }
        self.rec_event(format!("bloco:{}", b.name));
        self.flash_msg(format!("Bloco: {}", b.name));
        self.dirty = true;
    }

    fn blocks_toggle(&mut self, on: bool) {
        self.p.blocks.enabled = on;
        if on {
            let c = self.p.blocks.cur;
            self.block_enter(c);
        } else {
            self.tr.pool.clear();
            self.dirty = true;
        }
    }

    /// Anota um momento na gravação em andamento.
    fn rec_event(&mut self, kind: String) {
        if let Some(r) = &self.rec {
            self.rec_events.push(crate::clips::Event { t: r.elapsed().as_secs_f32(), kind });
        }
    }

    fn cam_cut(&mut self, n: usize) {
        let label = self.rig.cams.get(n).map(|c| c.label.clone()).unwrap_or_default();
        self.rec_event(format!("camera:{label}"));
        self.director.set(n);
        self.cam_index = n as u32;
        // câmera com tema próprio: o tema troca junto com o corte
        if let Some(t) = self.p.cams.looks.get(&label).and_then(|l| ThemeId::from_key(&l.theme)) {
            if t != self.p.theme_id() {
                self.set_theme(t, true);
            }
        }
        self.cam_cut_at = Some(Instant::now());
        self.cam_force = true;
    }

    /// Marca o momento (tecla M / botão): vira um corte 9:16 depois do set.
    fn mark_moment(&mut self) {
        if self.rec.is_some() {
            self.rec_event("marca".into());
            self.flash_msg("Momento marcado: vira um corte quando a gravação parar.");
        } else {
            self.flash_msg("Marcar momento só funciona gravando (REC).");
        }
    }

    fn set_blackout(&mut self, on: bool) {
        self.blackout_on = on;
        self.flash_msg(if on { "Blackout: tela escurecendo (B volta)." } else { "Blackout desligado." });
    }

    fn set_hold(&mut self, on: bool) {
        self.hold = on;
        self.flash_msg(if on { "Travado: nada muda sozinho; o visual continua reagindo (T destrava)." } else { "Destravado: trocas automáticas voltaram." });
    }

    /// Pânico: tela escura, Safe Mode ligado, trocas automáticas paradas e
    /// efeitos da controladora zerados. B traz a imagem de volta.
    fn panic(&mut self) {
        self.blackout_on = true;
        self.hold = true;
        self.p.safety.safe_mode = true;
        self.ctl.ms.boom = 0.0;
        self.ctl.ms.hit = 0.0;
        self.dirty = true;
        log::warn!("PÂNICO acionado");
        self.flash_msg("PÂNICO: tela escura, Safe Mode e trocas paradas. B traz a imagem de volta.");
    }

    /// Build-up e drop detectados no áudio: a tensão fecha a imagem (como cortar o
    /// grave no EQ) e o drop explode; opcionalmente troca de tema com queima de flash.
    fn apply_drop(&mut self) {
        let (enabled, strength, theme_on_drop) = (self.p.drop_fx.enabled, self.p.drop_fx.strength, self.p.drop_fx.theme_on_drop);
        let last = self.last_drops.replace(self.sig.drops);
        let dropped = last.is_some_and(|l| l != self.sig.drops);
        if dropped {
            // câmeras e cortes curtos usam o drop mesmo com o efeito desligado
            self.drop_at = Some(Instant::now());
            self.drop_now = true;
            self.rec_event("drop".into());
        }
        if !enabled {
            return;
        }
        let k = strength.clamp(0.0, 1.5);
        let ms = &mut self.ctl.ms;
        ms.tens = ms.tens.max(self.sig.tension * 0.85 * k.min(1.0));
        if dropped {
            ms.boom = ms.boom.max(k.min(1.0));
            ms.hit = ms.hit.max(0.6 * k.min(1.0));
            self.ctl.beat_boost = 1.0;
            self.sig.beat = 1.0;
            log::info!("drop detectado ({})", self.sig.drops);
            if theme_on_drop && !self.xf.active && !self.hold {
                let next = next_theme(self.p.theme_id(), 1);
                let saved = std::mem::replace(&mut self.p.tr_mode, "0".into()); // queima de flash
                self.tr.start(&mut self.p, next, false, self.sig.bpm);
                self.p.tr_mode = saved;
                self.dirty = true;
            }
        }
    }

    /// `onXfader` do web: nas pontas fica um tema só; no meio, mistura os dois.
    fn on_xfader(&mut self, v: f32) {
        self.xf.v = v;
        let (Some(a), Some(b)) = (ThemeId::from_key(&self.p.xf_a), ThemeId::from_key(&self.p.xf_b)) else { return };
        if a == b {
            return;
        }
        let theme = self.p.theme_id();
        if v <= 0.04 {
            self.xf.active = false;
            if theme != a {
                self.p.apply_theme(a);
                self.dirty = true;
            }
        } else if v >= 0.96 {
            self.xf.active = false;
            if theme != b {
                self.p.apply_theme(b);
                self.dirty = true;
            }
        } else if !self.xf.active {
            self.xf.active = true;
            self.tr.active = false;
            self.tr.pending = None;
            self.xf.mode = self.tr.pick_mode(&self.p, a, b);
            self.xf.a = a;
            if theme != b {
                self.p.apply_theme(b);
                self.dirty = true;
            }
            self.xf.a_params = self.p.params_of(a);
        }
    }

    fn save_learned(&mut self) {
        if !self.p.flx.is_object() {
            self.p.flx = serde_json::json!({});
        }
        self.p.flx["learned"] = self.ctl.preset.learned_json();
        self.dirty = true;
    }

    fn import_flx(&mut self, s: &str) {
        match pulso_midi::import_json(s) {
            Ok((learned, xf_themes, a, b)) => {
                self.ctl.preset.load_learned(&learned);
                if let Some(x) = xf_themes {
                    self.p.xf_themes = x;
                }
                if let Some(a) = a.filter(|k| ThemeId::from_key(k).is_some()) {
                    self.p.xf_a = a;
                }
                if let Some(b) = b.filter(|k| ThemeId::from_key(k).is_some()) {
                    self.p.xf_b = b;
                }
                self.xf.active = false;
                self.save_learned();
                self.flash_msg("Mapeamento da FLX4 importado.");
            }
            Err(e) => self.flash_msg(format!("Não consegui importar: {e}")),
        }
    }

    fn export_flx(&self) {
        let data = pulso_midi::export_json(&self.ctl, self.p.xf_themes, &self.p.xf_a, &self.p.xf_b);
        let tx = self.media_tx.clone();
        std::thread::spawn(move || {
            let f = rfd::FileDialog::new().set_file_name("noisqueta-ddj-flx4.json").add_filter("JSON", &["json"]).save_file();
            if let Some(path) = f {
                let msg = match std::fs::write(&path, data) {
                    Ok(()) => MediaMsg::Info(format!("Mapeamento exportado: {}", path.display())),
                    Err(e) => MediaMsg::Error(format!("Não consegui salvar: {e}")),
                };
                let _ = tx.send(msg);
            }
        });
    }

    fn import_flx_dialog(&self) {
        let tx = self.media_tx.clone();
        std::thread::spawn(move || {
            if let Some(path) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file() {
                let _ = tx.send(match std::fs::read_to_string(&path) {
                    Ok(s) => MediaMsg::FlxImport(s),
                    Err(e) => MediaMsg::Error(format!("Não consegui ler: {e}")),
                });
            }
        });
    }

    fn handle_action(&mut self, a: Action) {
        match a {
            Action::SetSource(s) => {
                match &s {
                    Source::Demo => {
                        self.p.audio.kind = "demo".into();
                    }
                    Source::Auto => {
                        self.p.audio.kind = "auto".into();
                    }
                    Source::Device { kind, name } => {
                        self.p.audio.kind = if *kind == DeviceKind::Loopback { "loopback" } else { "input" }.into();
                        self.p.audio.device = name.clone();
                    }
                }
                self.audio.set_source(s);
                self.dirty = true;
            }
            Action::RefreshDevices => self.devices = pulso_audio::list_devices(),
            Action::SetTheme(t) => self.set_theme(t, self.mods.shift_key()),
            Action::TrAutoChanged => {
                self.tr.since_theme = 0;
                self.dirty = true;
            }
            Action::ResetTheme => {
                self.p.reset_theme();
                self.dirty = true;
            }
            Action::OpenMedia => self.open_media_dialog(),
            Action::MediaSelect(i) => self.media.select(i as i64),
            Action::MediaRemove(i) => {
                if let Some(it) = self.media.items.get(i) {
                    self.thumbs.remove(&it.id);
                }
                self.media.remove(i);
            }
            Action::MediaStep(d) => self.media.step(d),
            Action::Webcam(name) => self.webcam(name),
            Action::RefreshCameras => self.cameras = pulso_media::ffmpeg::list_cameras(),
            Action::SetMonitor(m) => {
                self.p.output.size = self.mons.iter().find(|x| x.name == m).map(|x| [x.w, x.h]);
                self.p.output.monitor = m;
                self.p.output.fullscreen = true;
                self.apply_output();
                self.dirty = true;
            }
            Action::ToggleFullscreen => self.toggle_fullscreen(),
            Action::RecToggle => self.rec_toggle(),
            Action::PresetSave(n) => {
                if let Some(n) = pulso_core::presets::save_current(&mut self.p, &n) {
                    self.flash_msg(format!("Preset \"{n}\" salvo no tema {}.", self.p.theme_id().def().name));
                    self.preset_name.clear();
                    self.dirty = true;
                }
            }
            Action::PresetApply(n) => {
                if pulso_core::presets::apply(&mut self.p, &n) {
                    self.dirty = true;
                }
            }
            Action::PresetDelete(n) => {
                pulso_core::presets::delete(&mut self.p, &n);
                self.dirty = true;
            }
            Action::PresetExport => {
                let data = pulso_core::presets::export_json(&self.p);
                let tx = self.media_tx.clone();
                std::thread::spawn(move || {
                    if let Some(path) = rfd::FileDialog::new().set_file_name("noisqueta-presets.json").add_filter("JSON", &["json"]).save_file() {
                        let _ = tx.send(match std::fs::write(&path, data) {
                            Ok(()) => MediaMsg::Info(format!("Presets exportados: {}", path.display())),
                            Err(e) => MediaMsg::Error(format!("Não consegui salvar: {e}")),
                        });
                    }
                });
            }
            Action::PresetImport => {
                let tx = self.media_tx.clone();
                std::thread::spawn(move || {
                    if let Some(path) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file() {
                        let _ = tx.send(match std::fs::read_to_string(&path) {
                            Ok(s) => MediaMsg::PresetImport(s),
                            Err(e) => MediaMsg::Error(format!("Não consegui ler: {e}")),
                        });
                    }
                });
            }
            Action::RecRecover(i) => self.rec_recover(i),
            Action::RecPickFolder => {
                let tx = self.media_tx.clone();
                std::thread::spawn(move || {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        let _ = tx.send(MediaMsg::RecFolder(p.display().to_string()));
                    }
                });
            }
            Action::RecOpenFolder(file) => {
                let mut c = std::process::Command::new("explorer.exe");
                match file {
                    Some(f) => c.arg(format!("/select,{}", f.display())),
                    None => c.arg(self.rec_folder()),
                };
                let _ = c.spawn();
            }
            Action::KeepAwake => {
                output::keep_awake(self.p.output.keep_awake);
                self.dirty = true;
            }
            Action::QualityChanged => {
                self.dynres.reset(Instant::now());
                self.dirty = true;
            }
            Action::Blackout => self.set_blackout(!self.blackout_on),
            Action::Panic => self.panic(),
            Action::Hold => self.set_hold(!self.hold),
            Action::CamAdd(name, role) => match self.rig.add_webcam(&name, role) {
                Ok(()) => {
                    if !self.p.cams.webcams.iter().any(|(n, _)| *n == name) {
                        self.p.cams.webcams.push((name, role));
                    }
                    self.cam_force = true;
                    self.dirty = true;
                }
                Err(e) => self.flash_msg(format!("Não consegui abrir a câmera: {e:#}")),
            },
            Action::CamRemove(i) => {
                if let Some(c) = self.rig.cams.get(i) {
                    let key = c.key.clone();
                    self.p.cams.webcams.retain(|(n, _)| *n != key);
                }
                self.rig.remove(i);
                self.director.set(0);
                self.cam_force = true;
                self.dirty = true;
            }
            Action::CamRole(i, role) => {
                if let Some(c) = self.rig.cams.get_mut(i) {
                    c.role = role;
                    let key = c.key.clone();
                    for w in &mut self.p.cams.webcams {
                        if w.0 == key {
                            w.1 = role;
                        }
                    }
                    self.dirty = true;
                }
            }
            Action::CamCut(i) => self.cam_cut(i),
            Action::PhoneStart => self.phone_start(),
            Action::BlockEnter(i) => self.block_enter(i),
            Action::BlocksToggle(on) => self.blocks_toggle(on),
            Action::SetImport => {
                if let Some(p) = rfd::FileDialog::new().add_filter("XML do Rekordbox", &["xml"]).pick_file() {
                    self.load_xml(&p.display().to_string(), true);
                }
            }
            Action::SetPlaylist(name) => {
                self.p.set.playlist = name;
                self.p.set.cur = 0;
                self.played.clear();
                self.dirty = true;
            }
            Action::SetTrack(i) => self.set_track(i),
            Action::SetOrder(curve) => {
                let ids = self.set_ids();
                if let Some(lib) = &self.library {
                    let pl = self.p.set.playlists.get(&self.p.set.playlist).cloned();
                    let o = pulso_core::library::order(lib, &ids, &self.p.set.tracks, pl.as_ref(), curve);
                    let k = self.p.set.playlist.clone();
                    self.p.set.orders.insert(k, o);
                    self.p.set.cur = 0;
                    self.dirty = true;
                    self.flash_msg(format!("Playlist reordenada: {}.", curve.label()));
                }
            }
            Action::SetOrderReset => {
                let k = self.p.set.playlist.clone();
                self.p.set.orders.remove(&k);
                self.dirty = true;
            }
            Action::SetAnalyze => self.analysis_start(),
            Action::PhraseSync => self.tr.phrase_sync(),
            Action::Mark => self.mark_moment(),
            Action::OutputMode(m) => {
                self.p.output.window_mode = m;
                self.apply_output();
                self.dirty = true;
            }
            Action::CamsReopen => {
                // perfil novo: reabre as webcams na resolução/fps dele
                self.rig.cam_h = self.p.cam_h;
                self.rig.cam_fps = self.p.cam_fps;
                let open: Vec<(String, pulso_core::director::Role)> = self.rig.cams.iter().filter(|c| !c.is_phone).map(|c| (c.key.clone(), c.role)).collect();
                for (k, _) in &open {
                    if let Some(i) = self.rig.cams.iter().position(|c| !c.is_phone && &c.key == k) {
                        self.rig.remove(i);
                    }
                }
                for (k, r) in open {
                    if let Err(e) = self.rig.add_webcam(&k, r) {
                        log::warn!("webcam {k}: {e}");
                    }
                }
                self.cam_force = true;
                self.dirty = true;
            }
            Action::MapEdit(on) => {
                self.map_edit = on;
                self.map_drag = None;
                if !on {
                    self.map_sel = None;
                }
                // cursor visível no projetor só para editar
                if let Some(g) = self.gpu.as_ref() {
                    g.out.window.set_cursor_visible(on || self.out_on.is_none());
                }
                self.dirty = true;
            }
            Action::MapSaveRoom(n) => {
                let size = self.gpu.as_ref().map(|g| [g.out.config.width, g.out.config.height]).unwrap_or([0, 0]);
                self.p.room.save_preset(&n, size);
                self.flash_msg(format!("Sala \"{n}\" salva."));
                self.dirty = true;
            }
            Action::UpdateNow => {
                self.upd_reopen = true;
                self.quit = true;
            }
            Action::Msg(m) => self.flash_msg(m),
            Action::ProfileApply(pr) => {
                let before = self.p.theme_id();
                let to = pulso_core::themes::ThemeId::from_key(&pr.theme);
                pr.apply(&mut self.p);
                // o tema volta para o atual para a troca passar pela transição normal
                if let Some(t) = to.filter(|t| *t != before) {
                    self.p.theme = before.key().to_string();
                    self.set_theme(t, true);
                    self.p.cur = pr.ajustes.clone();
                }
                self.flash_msg(format!("Perfil \"{}\" carregado.", pr.nome));
                self.dirty = true;
            }
            Action::MemorySave(on) => {
                let ids = self.set_ids();
                if let Some(id) = ids.get(self.p.set.cur).cloned() {
                    let e = self.p.set.tracks.entry(id).or_default();
                    e.memory = on.then(|| pulso_core::library::Memory {
                        theme: self.p.theme.clone(),
                        params: self.p.cur.clone(),
                        style: self.p.style.clone(),
                    });
                    self.flash_msg(String::from(if on { "Visual guardado para esta faixa" } else { "Memória da faixa apagada" }));
                    self.dirty = true;
                }
            }
            Action::VisionInstall => {
                if !self.vision_installing {
                    self.vision_installing = true;
                    *self.vision_install.lock().unwrap() = "começando…".into();
                    crate::detect::install(crate::detect::models_dir(), self.vision_install.clone());
                }
            }
            Action::VisionRetry => {
                self.vision_err = None;
            }
            Action::OverlayPick => {
                if let Some(p) = rfd::FileDialog::new().add_filter("Imagem com transparência", &["png", "webp"]).pick_file() {
                    self.p.overlay.png = p.display().to_string();
                    self.p.overlay.mode = "png".into();
                    self.dirty = true;
                }
            }
            Action::SetExport => {
                let ids = self.set_ids();
                if let Some(lib) = &self.library {
                    let txt = pulso_core::library::m3u8(lib, &ids);
                    let name = format!("{} (NOISQUETA).m3u8", self.p.set.playlist);
                    if let Some(path) = rfd::FileDialog::new().set_file_name(&name).add_filter("Playlist M3U8", &["m3u8"]).save_file() {
                        match std::fs::write(&path, txt) {
                            Ok(()) => self.flash_msg(format!("Salvo: {}. No Rekordbox: Arquivo → Importar → Importar playlist.", path.display())),
                            Err(e) => self.flash_msg(format!("Não consegui salvar: {e}")),
                        }
                    }
                }
            }
            Action::SetPref(id, pref) => {
                if pref == pulso_core::library::Pref::default() {
                    self.p.set.tracks.remove(&id);
                } else {
                    self.p.set.tracks.insert(id, pref);
                }
                self.dirty = true;
            }
            Action::SetPlaylistPref(pref) => {
                let k = self.p.set.playlist.clone();
                self.p.set.playlists.insert(k, pref);
                self.dirty = true;
            }
            Action::MidiRescan => self.midi.scan(true),
            Action::MidiExport => self.export_flx(),
            Action::MidiImport => self.import_flx_dialog(),
            Action::XfChanged => {
                self.xf.active = false;
                self.dirty = true;
            }
            Action::Forget(i) => {
                let id = self.ctl.preset.ctls[i].id.clone();
                self.ctl.preset.forget(&id);
                self.save_learned();
            }
        }
    }

    fn toggle_fullscreen(&mut self) {
        self.p.output.fullscreen = !self.p.output.fullscreen;
        self.apply_output();
        self.dirty = true;
    }

    fn on_key(&mut self, ev: &KeyEvent) {
        if ev.state != ElementState::Pressed || ev.repeat {
            return;
        }
        let PhysicalKey::Code(code) = ev.physical_key else { return };
        // editor do mapping: setas movem o ponto selecionado (1 px; Shift = 10 px), Tab troca de ponto
        if self.map_edit {
            if let Some(i) = self.map_sel {
                let (w, h) = self.gpu.as_ref().map(|g| (g.out.config.width.max(1) as f32, g.out.config.height.max(1) as f32)).unwrap_or((1920.0, 1080.0));
                let step = if self.mods.shift_key() { 10.0 } else { 1.0 };
                let d = match code {
                    KeyCode::ArrowLeft => Some([-step / w, 0.0]),
                    KeyCode::ArrowRight => Some([step / w, 0.0]),
                    KeyCode::ArrowUp => Some([0.0, -step / h]),
                    KeyCode::ArrowDown => Some([0.0, step / h]),
                    _ => None,
                };
                if let Some(sf) = self.p.room.surfaces.get_mut(i) {
                    let n = sf.points().len();
                    if code == KeyCode::Tab {
                        self.map_point = Some(self.map_point.map(|k| (k + 1) % n).unwrap_or(0));
                        let msg = format!("Ponto {} de {} de \"{}\"", self.map_point.unwrap_or(0) + 1, n, sf.name);
                        self.flash_msg(msg);
                        return;
                    }
                    if let Some(d) = d {
                        match self.map_point.filter(|&k| k < n) {
                            Some(k) => {
                                let p = sf.points()[k];
                                let np = [p[0] + d[0], p[1] + d[1]];
                                // pontos colados (canto 3D) andam junto
                                let glue = self.p.room.glued(i, k, 0.01);
                                for (j, m) in glue.into_iter().chain(std::iter::once((i, k))) {
                                    if let Some(o) = self.p.room.surfaces.get_mut(j) {
                                        o.set_point(m, np);
                                    }
                                }
                            }
                            None => sf.shift(d),
                        }
                        self.dirty = true;
                        return;
                    }
                }
            }
        }
        let digit = match code {
            KeyCode::Digit1 => Some(0),
            KeyCode::Digit2 => Some(1),
            KeyCode::Digit3 => Some(2),
            KeyCode::Digit4 => Some(3),
            KeyCode::Digit5 => Some(4),
            KeyCode::Digit6 => Some(5),
            KeyCode::Digit7 => Some(6),
            KeyCode::Digit8 => Some(7),
            KeyCode::Digit9 => Some(8),
            KeyCode::Digit0 => Some(9),
            _ => None,
        };
        if let Some(i) = digit {
            self.set_theme(ORDER[i], self.mods.shift_key());
            return;
        }
        match code {
            KeyCode::KeyH => self.show_panel = !self.show_panel,
            KeyCode::KeyF => self.toggle_fullscreen(),
            KeyCode::Escape if self.p.output.fullscreen => self.toggle_fullscreen(),
            KeyCode::KeyK => {
                self.p.cur.kal = if self.p.cur.kal > 1.5 { 0.0 } else { 8.0 };
                self.dirty = true;
            }
            KeyCode::ArrowRight | KeyCode::Space => self.media.step(1),
            KeyCode::ArrowLeft => self.media.step(-1),
            KeyCode::KeyW => self.webcam(None),
            KeyCode::KeyB => self.set_blackout(!self.blackout_on),
            KeyCode::KeyP => self.panic(),
            KeyCode::KeyT => self.set_hold(!self.hold),
            KeyCode::KeyG => self.tr.phrase_sync(),
            KeyCode::KeyM => self.mark_moment(),
            KeyCode::KeyN if self.p.blocks.enabled => {
                let n = self.p.blocks.cur + 1;
                self.block_enter(n);
            }
            KeyCode::KeyC => {
                let info = self.rig.info();
                if let Some(n) = self.director.manual_next(&info) {
                    self.cam_cut(n);
                }
            }
            _ => {}
        }
    }

    fn frame(&mut self) {
        self.last_frame = Instant::now();
        self.analysis_poll();
        self.overlay_sync();
        if let Some(rx) = &self.first_bench {
            if let Ok(r) = rx.try_recv() {
                self.first_bench = None;
                match r {
                    Ok((heavy, trans, integrated, name)) => {
                        let key = crate::snapshot::perf_for(heavy, trans, integrated);
                        self.p.apply_perf(key);
                        self.p.perf_bench = format!("{name}: tema pesado {heavy:.1} ms, transição {trans:.1} ms a 1080p → {key}");
                        log::info!("benchmark da primeira abertura: {}", self.p.perf_bench);
                        self.flash_msg(format!("Desempenho ajustado para esta máquina: perfil {key}. Dá para trocar em Sistema → Saída."));
                        self.rig.cam_h = self.p.cam_h;
                        self.rig.cam_fps = self.p.cam_fps;
                        self.dirty = true;
                    }
                    Err(e) => {
                        log::warn!("benchmark da primeira abertura falhou: {e}");
                        self.p.perf_bench = "falhou".into();
                    }
                }
            }
        }
        if !self.cams_started {
            self.start_cams();
        }
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().min(0.05);
        self.frame_dt = dt.max(1.0 / 240.0);
        self.last = now;

        // mídia carregada em segundo plano
        while let Ok(m) = self.media_rx.try_recv() {
            match m {
                MediaMsg::Item(it) => self.media.push(it),
                MediaMsg::Error(e) | MediaMsg::Info(e) => self.flash_msg(e),
                MediaMsg::FlxImport(s) => self.import_flx(&s),
                MediaMsg::PresetImport(s) => match pulso_core::presets::import_json(&mut self.p, &s) {
                    Ok(n) => {
                        self.flash_msg(format!("{n} preset(s) importado(s)."));
                        self.dirty = true;
                    }
                    Err(e) => self.flash_msg(format!("Não consegui importar os presets: {e}")),
                },
                MediaMsg::RecFolder(f) => {
                    self.p.rec.folder = f;
                    self.partials = recorder::find_partials(&self.rec_folder());
                    self.dirty = true;
                }
            }
        }

        // FLX4: mensagens que chegaram desde o último quadro, depois o midiTick
        self.midi.scan(false);
        let ctl = &mut self.ctl;
        self.midi.drain(|m| ctl.on_midi(m));
        let theme_before = self.p.theme_id();
        for i in 0..self.ctl.effects.len() {
            let e = self.ctl.effects[i];
            self.handle_effect(e);
        }
        self.ctl.effects.clear();

        self.sig = self.audio.signals();

        // Ableton Link: BPM e grade de batidas da sessão (Rekordbox); sem ninguém
        // na sessão, tudo volta para o kick e o BPM detectados no áudio
        self.link.set_enabled(self.p.link.enabled);
        self.link.latency_us = (self.p.link.latency_ms * 1000.0) as i64;
        self.li = self.link.poll();
        let link_on = self.li.active();
        if link_on {
            self.sig.bpm = self.li.bpm as f32;
        }
        self.ctl.link_beat = link_on.then_some(self.li.beat);

        // mapa dos efeitos: a config manda; o seletor de Beat FX da controladora volta para a config
        if self.ctl.fxmap.beat_cur != self.p.fxmap.beat_cur && self.ctl.fxmap.beat == self.p.fxmap.beat {
            self.p.fxmap.beat_cur = self.ctl.fxmap.beat_cur;
            self.dirty = true;
        }
        if self.ctl.fxmap != self.p.fxmap {
            self.ctl.fxmap = self.p.fxmap.clone();
        }
        self.ctl.tick(dt, self.sig.bpm, self.vis.t, &mut self.sig);
        self.apply_drop();
        let gp = self.genre();
        self.director.pace = gp.cut_pace * self.p.cams.pace.clamp(0.5, 2.0);
        self.director.plan = self.p.cams.plan;
        let beats = self.vis.update(dt, &self.sig, &self.p.cur, self.ctl.ms.time_scale * self.p.style.speed.clamp(0.25, 2.0) * gp.speed);
        // HOLD: a troca automática fica parada (a transição pedida à mão continua)
        let (tr_auto, media_auto) = (self.p.tr_auto, self.p.auto);
        if self.hold {
            self.p.tr_auto = 0;
            self.p.auto = 0;
        }
        if link_on {
            let bi = self.li.beat.floor() as i64;
            match self.last_link_beat {
                Some(last) if bi > last && bi - last <= 8 => {
                    for b in last + 1..=bi {
                        self.cam_beat(b as u64);
                        self.tr.on_link_beat(&mut self.p, self.sig.bpm, self.xf.active, b, self.link.quantum as i64);
                        // com Link a troca de mídia também cai nos múltiplos da grade
                        if self.p.auto > 0 && b.rem_euclid(self.p.auto as i64) == 0 && self.media.items.len() > 1 {
                            self.media.step(1);
                        }
                    }
                }
                _ => {} // primeira leitura ou a grade pulou (troca de tempo): só ressincroniza
            }
            self.last_link_beat = Some(bi);
        } else {
            self.last_link_beat = None;
            for _ in 0..beats {
                self.cam_beat(self.beat_n + 1);
                self.tr.on_beat(&mut self.p, self.sig.bpm, self.xf.active);
                self.media.on_beat(self.p.auto);
            }
        }
        self.p.tr_auto = tr_auto;
        self.p.auto = media_auto;
        let target = if self.blackout_on { 1.0 } else { 0.0 };
        let step = dt / 0.4;
        self.blackout = if self.blackout < target { (self.blackout + step).min(target) } else { (self.blackout - step).max(target) };
        self.tr.tick_link(dt, link_on.then_some(self.li.beat));
        let hi = self.sig.tension > 0.35;
        if hi && !self.last_tension_hi {
            self.rec_event("buildup".into());
        }
        self.last_tension_hi = hi;
        if self.p.theme_id() != theme_before {
            self.dirty = true;
            self.rec_event(format!("tema:{}", self.p.theme));
            if self.tr.active {
                log::info!(
                    "transição {} → {}: {} ({:.2} s){}",
                    theme_before.key(),
                    self.p.theme,
                    pulso_core::transition::TRN[self.tr.mode as usize].0,
                    self.tr.dur,
                    self.tr.start_beat.map(|b| format!(" · Link batida {b} (compasso {}, tempo {})", (b as i64).div_euclid(4) + 1, (b as i64).rem_euclid(4) + 1)).unwrap_or_default()
                );
            }
        }
        // mídia: GIF/vídeo andam no ritmo do grave (playbackRate do web)
        let rate = if self.p.speed { (0.75 + self.sig.bass * 1.1 + self.sig.beat * 0.6).min(2.5) } else { 1.0 };
        let t_media = Instant::now();
        if self.drop_now {
            self.drop_now = false;
            self.beats_since_drop = 0;
            if self.p.cams.auto {
                let info = self.rig.info();
                if let Some(n) = self.director.on_drop(&info, self.beat_n, self.hold) {
                    self.cam_cut(n);
                }
            }
        }
        self.rig.poll();
        let cam_mode = self.rig.cams.iter().any(|c| c.alive());
        if let Some(g) = self.gpu.as_mut() {
            let empty = self.media.cur.is_none();
            // Dual Director (sem mapping ligado devolve sempre o DJ: nada muda)
            let mapping_live = self.p.room.enabled && !self.p.room.surfaces.is_empty();
            let focus = self.dual.update(self.p.room.focus, mapping_live, self.director.moment, self.hold);
            if cam_mode && focus == pulso_core::choreo::Focus::Mapping {
                // foco no mapping: o vídeo mostra o visual puro; a câmera volta no próximo foco
                if g.renderer.has_media() {
                    g.renderer.clear_media();
                }
                self.cam_force = true;
            } else if cam_mode {
                let i = self.director.cur.min(self.rig.cams.len().saturating_sub(1));
                if let Some((w, h, px, nv12)) = self.rig.take_frame(i, self.cam_force) {
                    // luz média da imagem (1 pixel a cada 97): exposição e luz do lugar
                    let (mut sum, mut n) = (0.0f32, 0u32);
                    if nv12 {
                        // NV12: o plano Y já é a luz (faixa limitada 16–235)
                        for &y in px[..(w * h) as usize].iter().step_by(97) {
                            sum += ((y as f32 - 16.0) / 219.0).clamp(0.0, 1.0);
                            n += 1;
                        }
                    } else {
                        for c in px.chunks_exact(4).step_by(97) {
                            sum += (0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32) / 255.0;
                            n += 1;
                        }
                    }
                    if n > 0 {
                        let l = sum / n as f32;
                        self.cam_luma += (l - self.cam_luma) * 0.15;
                        let r = self.room_luma.get_or_insert(l);
                        *r += (l - *r) * 0.01;
                    }
                    if nv12 {
                        g.renderer.set_media_nv12(w, h, px);
                    } else {
                        g.renderer.set_media_rgba(w, h, px);
                    }
                    self.cam_force = false;
                }
            } else if let Some(f) = self.media.tick(dt, rate) {
                g.renderer.set_media_rgba(f.w, f.h, f.rgba);
            } else if empty && g.renderer.has_media() {
                g.renderer.clear_media();
            }
        }
        self.prof[0] += t_media.elapsed().as_secs_f32() * 1000.0;
        let mirror = !cam_mode && self.media.current_is_cam() && self.p.mirror;

        let theme = self.p.theme_id();
        let tp = &self.p.cur; // sem clone: ThemeParams tem Strings e alocaria por quadro
        let tb = self.ctl.ms.trail_b;
        let colors = [&tp.c_b, &tp.c_m, &tp.c_h].map(|h| {
            let v = hex_rgb(h);
            [v[0], v[1], v[2], 1.0]
        });
        // perfil de gênero: pesa kick e caixa só no visual (o resto do app usa o sinal real)
        let gp = self.genre();
        let mut vs = self.sig;
        let half = if gp.half_time && vs.beat_count % 2 == 1 { 0.35 } else { 1.0 };
        vs.beat = (vs.beat * gp.kick * half).min(1.5);
        vs.sn = (vs.sn * gp.snare).min(1.5);
        // vídeo integrado (perfis Economy/Balanced): transição com o tema antigo congelado
        let cheap_tr = matches!(self.p.perf.as_str(), "economy" | "balanced") || self.guard.level >= 2;
        // crossfader misturando dois temas, ou uma transição em andamento
        let tr = if self.xf.active {
            Some(TrFrame {
                from: self.xf.a,
                from_tu: self.vis.theme_uniforms(&vs, &self.xf.a_params, mirror, tb),
                mode: self.xf.mode,
                p: self.xf.v,
                t: self.vis.t % 3600.0,
                beat: self.sig.beat,
                c: colors,
                freeze_old: false,
            })
        } else {
            self.tr.active.then(|| TrFrame {
                from: self.tr.from,
                from_tu: self.vis.theme_uniforms(&vs, &self.tr.from_params, mirror, tb),
                mode: self.tr.mode,
                p: self.tr.eased(),
                t: self.vis.t % 3600.0,
                beat: self.sig.beat,
                c: colors,
                freeze_old: cheap_tr,
            })
        };
        let mut ou = self.vis.out_uniforms(&vs, tp, &self.ctl.ms);
        if link_on {
            // strobo do Beat FX preso à fase do Link, se couber nos 8 Hz
            let cyc = 1.0 / pulso_midi::preset::RATES[self.ctl.ms.fx.rate] as f64;
            if self.li.bpm / 60.0 * cyc <= 8.0 {
                ou.pad[0] = (self.li.beat * cyc).fract() as f32;
                ou.pad[1] = 1.0;
            }
        }
        let safe = self.p.safety.safe_mode;
        if safe {
            // Safe Mode: flash e explosão bem mais fracos, sem strobo do Beat FX
            ou.flash *= 0.35;
            ou.boom *= 0.35;
            if ou.p1 < 0.5 {
                ou.a1 = 0.0;
            }
            if ou.p2 < 0.5 {
                ou.a2 = 0.0;
            }
        }
        ou.black = ou.black.max(self.blackout);
        ou.adj = self.p.look.adj(if cam_mode { self.room_luma } else { None });
        let safety = SafetyFrame { t: self.t0.elapsed().as_secs_f32(), limit: if safe { 2.0 } else { 3.0 }, enabled: true, red_guard: true, overlay: self.overlay_rect() };
        let mut tu = self.vis.theme_uniforms(&vs, tp, mirror, tb);
        crate::style::apply(&self.p.style, &mut tu, &mut ou);
        if cam_mode {
            // câmera no ar: a principal nunca gira; as outras só se o DJ ligar
            let role = self.rig.cams.get(self.director.cur).map(|c| c.role).unwrap_or_default();
            if role == pulso_core::director::Role::Principal || !self.p.cams.spin_secondary {
                tu.rot = 0.0;
                tu.kal = 0.0;
                ou.rot2 = 0.0;
            }
        }
        if self.guard.level >= 2 {
            tu.kal = 0.0;
        }
        tu.zoom *= gp.intensity;
        tu.warp *= gp.intensity;
        tu.trail = (tu.trail + gp.trail).min(0.95);
        // rastro independente do fps: a 60 fps é o mesmo de sempre; a 30 fps cada
        // quadro pesa o equivalente a dois, para o rastro durar o mesmo tempo
        let k60 = (self.frame_dt * 60.0).clamp(0.25, 4.0);
        tu.trail = 1.0 - (1.0 - tu.trail).max(0.0).powf(k60);
        if gp.swing > 0.0 {
            // contratempo: empurrão lateral alternado a cada kick
            let side = if vs.beat_count % 2 == 0 { 1.0 } else { -1.0 };
            ou.off[0] += gp.swing * 0.015 * vs.beat.min(1.0) * side;
        }
        let lt = recorder::local_time();
        let since = |i: Option<Instant>| i.map(|x| x.elapsed().as_secs_f32()).unwrap_or(1.0e4);
        tu.ext = [
            self.sig.tension,
            since(self.drop_at),
            since(self.cam_cut_at),
            lt[3] as f32 * 3600.0 + lt[4] as f32 * 60.0 + lt[5] as f32 + lt[6] as f32 / 1000.0,
        ];
        tu.ext2 = [(lt[0] % 100) as f32, lt[1] as f32, lt[2] as f32, self.cam_index as f32];
        if cam_mode {
            let look = self.rig.cams.get(self.director.cur).and_then(|c| self.p.cams.looks.get(&c.label));
            let (k, a) = look.map(|l| (l.lens as f32, l.amount)).unwrap_or((0.0, 0.0));
            // exposição automática: puxa a imagem para ~0,42 de luz média, devagar
            let want = if self.p.look.cam_expo { (0.42 / self.cam_luma.max(0.04)).clamp(0.8, 2.4) } else { 1.0 };
            self.expo += (want - self.expo) * 0.05;
            let motion = if self.guard.level >= 2 { 0.0 } else { self.p.cams.motion };
            tu.lens = [k, a, motion, self.expo];
        }
        if theme == pulso_core::ThemeId::Spectral {
            tu.vis = self.spectral_vis(&vs);
        } else {
            if !self.vision_dets.is_empty() {
                self.vision.clear();
                self.vision_dets.clear();
            }
            // fora do tema: a IA fica 30 s (volta rápida numa troca curta) e some
            let since = *self.vision_off_since.get_or_insert_with(Instant::now);
            if self.detector.is_some() && since.elapsed().as_secs() >= 30 {
                self.detector = None;
            }
        }
        let frame = Frame { theme, tu, ou, tr, safety };

        let (rw, rh) = {
            let Some(g) = self.gpu.as_ref() else { return };
            let s = g.out.window.inner_size();
            if let Some(r) = &self.rec {
                // gravando: renderiza na resolução da gravação (funciona sem projetor;
                // a janela de saída mostra o mesmo quadro escalado)
                // o arquivo fica na resolução escolhida; o render interno pode descer
                let k = if self.p.dyn_res { self.dynres.scale() } else { 1.0 };
                (((r.opts.w as f32 * k) as u32).max(2) / 2 * 2, ((r.opts.h as f32 * k) as u32).max(2) / 2 * 2)
            } else if s.width > 0 && s.height > 0 {
                self.render_size(s.width, s.height)
            } else {
                g.renderer.size()
            }
        };
        // picture-in-picture da webcam, só na gravação
        if self.rec.is_some() && self.p.rec.pip {
            // com várias câmeras: a controladora (ou outra que não está no ar)
            let cur = self.director.cur;
            let second = (0..self.rig.cams.len())
                .filter(|&i| i != cur && self.rig.cams[i].alive())
                .max_by_key(|&i| (self.rig.cams[i].role == pulso_core::director::Role::Ddj) as u8);
            if let Some(g) = self.gpu.as_mut() {
                if let Some((w, h, px)) = second.and_then(|i| self.rig.frame_rgba(i)) {
                    g.renderer.rec_set_pip(w, h, px);
                } else if let Some(f) = self.media.cam_frame() {
                    g.renderer.rec_set_pip(f.w, f.h, f.rgba);
                } else if let Some(s) = self.pip_stream.as_mut() {
                    if s.latest() {
                        g.renderer.rec_set_pip(s.w, s.h, &s.cur);
                    }
                }
            }
        }
        let t_cpu = Instant::now();
        let budget_ms = { let f = self.target_fps(); 1000.0 / if f > 0 { f as f32 } else { 60.0 } };
        let g = self.gpu.as_mut().unwrap();
        g.renderer.resize(rw, rh);
        let device = g.renderer.device().clone();
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("quadro") });
        g.renderer.gpu_begin(&mut enc);
        g.renderer.render(&mut enc, &frame);
        // tema extra de uma superfície do mapping: um só, em 640×360; o Guard
        // corta pela metade (otimização) ou desliga (proteção ou mais)
        let want_extra = if self.p.room.enabled && self.guard.level < 2 {
            self.p.room.surfaces.iter().filter(|s| !s.off && !s.mask).find_map(|s| s.source.strip_prefix("tema:").and_then(ThemeId::from_key))
        } else {
            None
        };
        match want_extra {
            Some(t) => {
                if self.extra.as_ref().is_none_or(|e| e.0 != t) {
                    let t_new = Instant::now();
                    match pulso_render::Renderer::new(g.renderer.device().clone(), g.renderer.queue().clone(), 640, 360) {
                        Ok(r) => {
                            log::info!("tema extra do mapping: {} pronto em {:.0} ms", t.key(), t_new.elapsed().as_secs_f32() * 1000.0);
                            self.extra = Some((t, r));
                        }
                        Err(e) => log::warn!("tema extra do mapping: {e}"),
                    }
                }
                self.extra_skip = !self.extra_skip;
                if let Some((t, r)) = self.extra.as_mut() {
                    if self.guard.level == 0 || !self.extra_skip {
                        let tp = self.p.params_of(*t);
                        let ef = Frame { theme: *t, tu: self.vis.theme_uniforms(&vs, &tp, false, 0.0), ou: self.vis.out_uniforms(&vs, &tp, &self.ctl.ms), tr: None, safety: SafetyFrame { overlay: None, ..frame.safety } };
                        r.render(&mut enc, &ef);
                    }
                }
            }
            None => {
                self.extra = None;
            }
        }
        if let Some(r) = self.rec.as_mut() {
            if let Some(idx) = r.want_frame() {
                let pip = (self.p.rec.pip).then(|| {
                    let (w, h) = (r.opts.w as f32, r.opts.h as f32);
                    let pw = (w * 0.25).round();
                    let m = (w * 0.02).round();
                    pulso_render::PipRect { x: w - pw - m, y: m, w: pw, h: (pw * 9.0 / 16.0).round().min(h) }
                });
                g.renderer.rec_capture(&mut enc, idx, pip);
                g.renderer.gpu_mark(&mut enc, "gravacao_nv12");
            }
        }
        let t_acq = Instant::now();
        let st = if self.out_hidden { None } else { g.out.acquire(&device) };
        self.prof[1] += t_acq.elapsed().as_secs_f32() * 1000.0;
        // Room Mapping: só com ele ligado; desligado, o caminho é o blit de sempre
        // e o Mapper nem existe (nada alocado). Roda depois da captura da gravação:
        // a projeção corrigida nunca entra no arquivo gravado.
        let map_on = self.p.room.enabled && !self.p.room.surfaces.is_empty() && st.is_some();
        if !self.p.room.enabled && self.mapper.is_some() {
            self.mapper = None;
        }
        if let Some(st) = &st {
            let view = st.texture.create_view(&Default::default());
            if map_on {
                let size = (g.out.config.width, g.out.config.height);
                let mapper = self.mapper.get_or_insert_with(|| pulso_render::mapping::Mapper::new(&g.renderer, size.0, size.1, g.out.config.format));
                use pulso_render::mapping::{Source, SurfaceGpu};
                // Guard em proteção ou mais: câmeras extras viram o visual final (sem envio extra)
                let cams_ok = self.guard.level < 2;
                let mut used: Vec<String> = Vec::new();
                // captura de tela (experimental): só enquanto alguma superfície usa
                let reg = self.p.room.screen_region;
                if self.p.room.surfaces.iter().any(|s| !s.off && s.source == "tela") && reg[2] > 0 && reg[3] > 0 {
                    if self.screencap.as_ref().is_none_or(|c| c.region != reg) {
                        self.screencap = Some(crate::screencap::ScreenCap::start(reg));
                    }
                    if let Some(c) = &self.screencap {
                        if let Ok(shot) = c.shot.lock() {
                            if shot.seq != self.screen_seq && !shot.rgba.is_empty() {
                                self.screen_seq = shot.seq;
                                mapper.set_camera(&g.renderer, "__tela", shot.w, shot.h, false, shot.seq, &shot.rgba);
                            }
                        }
                    }
                    used.push("__tela".to_string());
                } else {
                    self.screencap = None;
                }
                // waveform do master: só quando alguma superfície mostra
                if self.p.room.surfaces.iter().any(|s| !s.off && s.source.starts_with("onda:")) {
                    self.wave.row(&mut self.wave_buf);
                    self.wave_n += 1;
                    mapper.set_camera(&g.renderer, pulso_render::mapping::WAVE, pulso_core::wave::LEN as u32, 1, false, self.wave_n, &self.wave_buf);
                    used.push(pulso_render::mapping::WAVE.to_string());
                }
                // coreografia: um ganho por superfície visível que não é máscara
                let n_img = self.p.room.surfaces.iter().filter(|s| !s.off && !s.mask).count();
                let music = pulso_core::choreo::MusicIn { kick: self.sig.beat, snare: self.sig.sn, beat: self.beat_n, tension: self.sig.tension, moment: self.director.moment };
                // foco no DJ: a sala fica mais contida (atmosfera)
                let amount = self.p.room.choreo_amount * if self.dual.focus == pulso_core::choreo::Focus::Dj { 0.7 } else { 1.0 };
                let gains: Vec<f32> = self.choreo.update(self.p.room.choreo, n_img, music, amount, self.p.room.choreo_floor, self.frame_dt).to_vec();
                let mut gi = 0usize;
                // câmera no ar: se o rosto/mãos/controladora estouram no vídeo, a projeção baixa
                if self.p.room.cam_guard {
                    if let Some(cam) = self.rig.cams.get(self.director.cur).filter(|c| c.alive() && c.frames != self.exp_frame) {
                        self.exp_frame = cam.frames;
                        let regs: Vec<[f32; 4]> = self.p.room.cam_regions.iter().map(|r| r.rect).collect();
                        let (mean, clip) = pulso_core::choreo::region_stats(&cam.buf, cam.w, cam.h, cam.nv12, &regs);
                        self.exp_guard.update(clip, mean, 1.0 / 25.0);
                    }
                } else {
                    self.exp_guard.gain = 1.0;
                }
                let master = self.p.room.proj_max.clamp(0.0, 1.0) * self.exp_guard.gain;
                self.tele.set("proj_brilho", master as f64);
                let surf: Vec<SurfaceGpu> = self
                    .p
                    .room
                    .surfaces
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| !s.off)
                    .flat_map(|(i, s)| {
                        let source = match s.source.as_str() {
                            "tema" => Source::Theme,
                            "cor" => Source::Color(s.color),
                            "teste" => Source::Test,
                            "escada" => Source::Steps,
                            c if c.starts_with("tema:") && self.extra.is_some() => Source::Extra,
                            "canto:visual" => Source::Corner(0),
                            "canto:onda" => Source::Corner(1),
                            "canto:grade" => Source::Corner(2),
                            "canto:tunel" => Source::Corner(3),
                            "canto:ilusao" => Source::Corner(4),
                            "tela" if self.screencap.is_some() => Source::Camera("__tela".into()),
                            "onda:rgb" => Source::Wave(0),
                            "onda:mono" => Source::Wave(1),
                            "onda:fosforo" => Source::Wave(2),
                            c if c.starts_with("camera:") && cams_ok => {
                                let name = &c["camera:".len()..];
                                // a câmera já decodificada pelo app sobe para a placa uma vez por quadro novo
                                match self.rig.cams.iter().find(|x| x.label == name && x.alive() && !x.buf.is_empty()) {
                                    Some(cam) => {
                                        mapper.set_camera(&g.renderer, name, cam.w, cam.h, cam.nv12, cam.frames, &cam.buf);
                                        used.push(name.to_string());
                                        Source::Camera(name.to_string())
                                    }
                                    None => Source::Final,
                                }
                            }
                            _ => Source::Final,
                        };
                        let gain = if s.mask {
                            1.0
                        } else {
                            gi += 1;
                            // editando: brilho fixo para enxergar o encaixe
                            if self.map_edit { 1.0 } else { gains.get(gi - 1).copied().unwrap_or(1.0) }
                        };
                        let gain = if s.mask || self.map_edit { gain } else { gain * master };
                        // malha: cada célula é um corner pin com o seu pedaço da fonte
                        let (op, ed, sel) = (s.opacity * gain, self.map_edit, self.map_sel == Some(i));
                        // canto 3D: posição 3D de cada célula (bilinear dentro da face)
                        let (p3, cr0, tint) = (s.p3, s.crop, s.color);
                        s.cells()
                            .into_iter()
                            .map(move |(quad, crop)| {
                                let cell_p3 = p3.map(|p| {
                                    let at = |u: f32, v: f32| {
                                        let l = |a: [f32; 3], b: [f32; 3], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
                                        l(l(p[0], p[1], u), l(p[3], p[2], u), v)
                                    };
                                    let (u0, v0) = ((crop[0] - cr0[0]) / cr0[2].max(1e-4), (crop[1] - cr0[1]) / cr0[3].max(1e-4));
                                    let (u1, v1) = (u0 + crop[2] / cr0[2].max(1e-4), v0 + crop[3] / cr0[3].max(1e-4));
                                    [at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1)]
                                });
                                SurfaceGpu { quad, opacity: op, mask: s.mask, edit: ed, selected: sel, source: source.clone(), crop, p3: cell_p3, tint }
                            })
                            .collect::<Vec<_>>()
                    })
                    .collect();
                mapper.keep_cameras(&used);
                let extra_view = self.extra.as_ref().map(|e| e.1.final_view());
                let room3d = pulso_render::mapping::Room3d { time: self.vis.t, kick: self.sig.beat.min(1.0), snare: self.sig.sn.min(1.0), tension: self.sig.tension, eye: self.p.room.eye };
                mapper.compose(&g.renderer, &mut enc, &view, g.out.config.format, size, &surf, self.t0.elapsed().as_secs_f32(), self.p.safety.safe_mode, extra_view, room3d);
                g.renderer.gpu_mark(&mut enc, "mapping");
            } else {
                g.renderer.blit(&mut enc, &view, g.out.config.format);
            }
        }
        // preview no celular: só copia enquanto a página /ver estiver aberta
        let want_view = self.guard.level == 0 && self.rig.phones.as_ref().is_some_and(|p| p.preview_wanted());
        if want_view {
            let gr = self.grab.get_or_insert_with(|| crate::grab::Grab::new(g.renderer.device()));
            gr.capture(&mut g.renderer, &mut enc);
        }
        g.renderer.gpu_mark(&mut enc, "telas_preview");
        g.renderer.gpu_end(&mut enc);
        let t_sub = Instant::now();
        g.renderer.queue().submit([enc.finish()]);
        if let Some(times) = g.renderer.gpu_poll() {
            for (stage, ms) in times {
                let key: &'static str = match stage {
                    "tema" => "gpu_tema",
                    "temas_transicao" => "gpu_temas_transicao",
                    "transicao" => "gpu_transicao",
                    "passe_final" => "gpu_passe_final",
                    "limitador" => "gpu_limitador",
                    "gravacao_nv12" => "gpu_gravacao_nv12",
                    "telas_preview" => "gpu_telas_preview",
                    "mapping" => "gpu_mapping",
                    "gpu_total" => "gpu_total",
                    _ => "gpu_outro",
                };
                self.tele.add(key, ms);
                if key == "gpu_total" && self.p.dyn_res {
                    if self.dynres.feed(Instant::now(), ms, budget_ms) {
                        log::info!("resolução interna: {:.0}% (GPU no limite do quadro)", self.dynres.scale() * 100.0);
                    }
                }
            }
        }
        if let Some(st) = st {
            g.out.window.pre_present_notify();
            st.present();
        }
        if let (Some(gr), Some(ph)) = (self.grab.as_mut(), self.rig.phones.as_ref()) {
            gr.after_submit(g.renderer.device(), |px| ph.set_preview(crate::grab::W, crate::grab::H, px));
        }
        // gravação: pede a leitura do que foi copiado e entrega o que já chegou
        g.renderer.rec_after_submit();
        if let Some(r) = self.rec.as_mut() {
            g.renderer.rec_poll(&mut self.rec_scratch, |i, d| r.submit(i, d));
        }
        self.prof[2] += t_sub.elapsed().as_secs_f32() * 1000.0;
        let ms = t_cpu.elapsed().as_secs_f32() * 1000.0;
        self.tele.add("cpu_quadro", ms);
        self.tele.add("intervalo", dt * 1000.0);
        // sobreposição da gravação/projetor: waveform do master atualizada a cada quadro
        if self.p.overlay.mode == "onda" {
            let style = match self.p.overlay.png.as_str() {
                "mono" => pulso_core::wave::WaveStyle::Mono,
                "fosforo" => pulso_core::wave::WaveStyle::Fosforo,
                _ => pulso_core::wave::WaveStyle::Rgb,
            };
            let tint = pulso_core::hex_rgb(&self.p.cur.c_h);
            self.wave.image(512, 96, style, tint, &mut self.wave_buf);
            g.renderer.update_overlay_rgba(512, 96, &self.wave_buf);
        }
        let wave_used = (self.p.room.enabled && self.p.room.surfaces.iter().any(|s| !s.off && s.source.starts_with("onda:"))) || self.p.overlay.mode == "onda";
        if wave_used {
            self.wave.push(self.sig.bass, self.sig.mid, self.sig.high, self.sig.beat);
        }
        let rec_drop_total = self.rec.as_ref().map(|r| r.stats.dropped.load(std::sync::atomic::Ordering::Relaxed) + g.renderer.rec_dropped());
        if let Some(d) = rec_drop_total {
            self.tele.set("rec_descartados_total", d as f64);
        }
        if self.rec.is_some() && self.disk_check.elapsed() >= Duration::from_secs(10) {
            self.disk_check = Instant::now();
            if let Some(free) = recorder::free_space(&self.rec_folder()) {
                if free < 400_000_000 {
                    // para com segurança: o MP4 fica bom em vez de corromper no disco cheio
                    log::warn!("disco quase cheio ({free} bytes): parando a gravação");
                    self.rec_toggle();
                    self.flash_msg("Disco quase cheio: a gravação foi parada e salva.".to_string());
                    return;
                } else if free < 1_500_000_000 {
                    self.flash_msg(format!("Atenção: {:.1} GB livres no disco da gravação.", free as f64 / 1e9));
                }
            }
        }
        let scen = self.bench.as_ref().map(|b| b.1.clone()).unwrap_or_else(|| "ao_vivo".into());
        if let Some(ip95) = self.tele.tick(&scen) {
            let (dropped, expected) = match &self.rec {
                Some(r) => {
                    let d = rec_drop_total.unwrap_or(0);
                    let delta = d.saturating_sub(self.guard_dropped);
                    self.guard_dropped = d;
                    (delta, r.opts.fps as u64 * 5)
                }
                None => {
                    self.guard_dropped = 0;
                    (0, 0)
                }
            };
            let w = crate::guard::Window {
                interval_p95: ip95,
                budget: budget_ms,
                rec_dropped: dropped,
                rec_expected: expected,
                res_at_floor: !self.p.dyn_res || self.dynres.scale() <= crate::dynres::STEPS[crate::dynres::STEPS.len() - 1],
            };
            if self.guard.feed(Instant::now(), w) {
                log::warn!("Performance Guard: {} (intervalo p95 {ip95:.1} ms, orçamento {budget_ms:.1} ms, gravação perdeu {dropped}/{expected})", self.guard.label());
                if expected > 0 && dropped * 5 > expected {
                    // a própria gravação não cabe: só um perfil menor resolve (o arquivo não muda sozinho)
                    self.msg = format!("A gravação {}p{} está perdendo {}% dos quadros neste computador. Para a próxima, use o perfil Economy (720p30) ou Balanced.", self.p.rec.height, self.p.rec.fps, dropped * 100 / expected);
                    self.msg_until = Instant::now() + Duration::from_secs(10);
                } else if self.guard.level > 0 {
                    self.msg = format!("Computador no limite: modo {} (corta o que é secundário; a gravação vem primeiro).", self.guard.label());
                    self.msg_until = Instant::now() + Duration::from_secs(6);
                }
            }
        }

        // estatísticas a cada meio segundo
        self.acc.0 += 1;
        self.acc.1 += dt * 1000.0;
        self.acc.2 = self.acc.2.max(dt * 1000.0);
        let span = self.acc.3.elapsed().as_secs_f32();
        if span >= 0.5 {
            self.stats = Stats { fps: self.acc.0 as f32 / span, frame_ms: self.acc.1 / self.acc.0 as f32, worst_ms: self.acc.2, render_w: rw, render_h: rh };
            self.acc = (0, 0.0, 0.0, Instant::now());
            self.log_n += 1;
            if self.log_n % 10 == 1 {
                log::info!(
                    "{:.0} fps · quadro {:.1} ms (pior {:.1}) · cpu {ms:.2} ms · {rw}×{rh} · saída {:?} · grave {:.2} kicks {} · midi {} msgs · link {} peers {:.1} BPM batida {:.2}",
                    self.stats.fps, self.stats.frame_ms, self.stats.worst_ms, self.out_on, self.sig.bass, self.sig.beat_count, self.ctl.msg_count,
                    self.li.peers, self.li.bpm, self.li.beat
                );
                let n = self.prof[3].max(1.0);
                log::info!(
                    "por quadro: mídia {:.2} ms · espera da tela {:.2} ms · envio+present {:.2} ms · painel {:.2} ms",
                    self.prof[0] / n, self.prof[1] / n, self.prof[2] / n, self.prof[4] / n
                );
            }
            self.prof = [0.0; 5];
        }
        self.prof[3] += 1.0;

        // painel a ~30 fps
        let ctrl_dt = match self.guard.level {
            0 => if self.ctrl_focused { 33 } else { 125 },
            1 | 2 => if self.ctrl_focused { 100 } else { 200 },
            _ => 200,
        };
        if self.last_ctrl.elapsed() >= Duration::from_millis(ctrl_dt) {
            self.last_ctrl = Instant::now();
            let t_ui = Instant::now();
            self.draw_ctrl();
            self.prof[4] += t_ui.elapsed().as_secs_f32() * 1000.0;
        }

        if self.dirty && self.last_save.elapsed() > Duration::from_secs(1) {
            self.audio.set_sens([self.p.s_b, self.p.s_m, self.p.s_h]);
            self.p.save();
            self.dirty = false;
            self.last_save = Instant::now();
        }
    }

    fn draw_ctrl(&mut self) {
        self.status = self.audio.status();
        if self.msg_until < Instant::now() {
            self.msg.clear();
        }
        let rec_folder = self.rec_folder().display().to_string();
        let set_ids = self.set_ids();
        let cur_memory = set_ids.get(self.p.set.cur).and_then(|id| self.p.set.tracks.get(id)).is_some_and(|p| p.memory.is_some());
        let (gname, gauto) = (self.genre().name, self.p.genre_auto && !self.auto_genre.is_empty());
        let Some(g) = self.gpu.as_mut() else { return };
        let device = g.renderer.device().clone();
        // preview acompanha o formato da saída
        let (rw, rh) = g.renderer.size();
        let aspect = rw as f32 / rh as f32;
        if (aspect - g.preview.aspect).abs() > 0.01 {
            let (tex, raw, srgb) = preview_texture(&device, aspect);
            g.egui_rend.update_egui_texture_from_wgpu_texture(&device, &srgb, wgpu::FilterMode::Linear, g.preview.id);
            g.preview = Preview { tex, raw, id: g.preview.id, aspect };
        }
        let _ = &g.preview.tex;
        let Some(st) = g.ctrl.acquire(&device) else { return };

        // miniaturas novas viram texturas do egui (uma vez por mídia)
        for it in &self.media.items {
            if !self.thumbs.contains_key(&it.id) && it.thumb.len() == (pulso_media::THUMB_W * pulso_media::THUMB_H * 4) as usize {
                let img = egui::ColorImage::from_rgba_unmultiplied([pulso_media::THUMB_W as usize, pulso_media::THUMB_H as usize], &it.thumb);
                let tex = g.egui_ctx.load_texture(format!("thumb{}", it.id), img, egui::TextureOptions::LINEAR);
                self.thumbs.insert(it.id, tex);
            }
        }
        let media_rows: Vec<ui::MediaRow> = self
            .media
            .items
            .iter()
            .enumerate()
            .map(|(i, it)| ui::MediaRow {
                name: it.name.clone(),
                kind: it.kind.label(),
                tex: self.thumbs.get(&it.id).map(|t| t.id()),
                current: self.media.cur == Some(i),
            })
            .collect();
        // resumo da gravação (tamanho dos arquivos lido 1× por segundo)
        if let Some(r) = &self.rec {
            if self.rec_size.1.elapsed() >= Duration::from_secs(1) {
                self.rec_size = (r.size(), Instant::now());
            }
        }
        let (cpu, gpu) = self.sys.lock().map(|s| *s).unwrap_or_default();
        let rec_ui = ui::RecUi {
            active: self.rec.is_some(),
            elapsed: self.rec.as_ref().map(|r| r.elapsed().as_secs_f32()).unwrap_or(0.0),
            bytes: if self.rec.is_some() { self.rec_size.0 } else { 0 },
            written: self.rec.as_ref().map(|r| r.stats.written.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(0),
            duplicated: self.rec.as_ref().map(|r| r.stats.duplicated.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(0),
            dropped: self.rec.as_ref().map(|r| r.stats.dropped.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(0) + g.renderer.rec_dropped(),
            encoder: self.rec.as_ref().map(|r| r.encoder).unwrap_or(""),
            size: self.rec.as_ref().map(|r| (r.opts.w, r.opts.h, r.opts.fps)),
            cpu,
            gpu,
            finish: if self.rec_started_ui || !self.partials.is_empty() { self.rec_finish.lock().ok().map(|f| f.clone()) } else { None },
            partials: self.partials.iter().map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).collect(),
            folder: rec_folder,
        };
        if self.qr.is_none() {
            if let Some(url) = self.rig.phones.as_ref().map(|s| s.url.clone()) {
                if let Some((w, h, px)) = pulso_cam::qr_rgba(&url, 4) {
                    let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &px);
                    self.qr = Some(g.egui_ctx.load_texture("qr-celular", img, egui::TextureOptions::NEAREST));
                }
            }
        }
        let set_ui = {
            use pulso_core::library::{pref_of, suggest};
            let ids = set_ids;
            let pl_pref = self.p.set.playlists.get(&self.p.set.playlist).cloned().unwrap_or_default();
            let rows: Vec<ui::SetRow> = match &self.library {
                Some(lib) => ids
                    .iter()
                    .filter_map(|id| lib.tracks.get(id))
                    .map(|t| ui::SetRow {
                        id: t.id.clone(),
                        name: t.name.clone(),
                        artist: t.artist.clone(),
                        bpm: t.bpm,
                        key: t.key.clone(),
                        genre_rb: t.genre.clone(),
                        pref: self.p.set.tracks.get(&t.id).cloned().unwrap_or_default(),
                        missing: self.missing.contains(&t.id),
                        auto_energy: lib.auto.get(&t.id).map(|a| a.0).unwrap_or(0),
                        auto_key: lib.auto.get(&t.id).map(|a| a.1.clone()).unwrap_or_default(),
                    })
                    .collect(),
                None => vec![],
            };
            let suggestions = match (&self.library, ids.get(self.p.set.cur)) {
                (Some(lib), Some(cur)) => suggest(lib, cur, &ids, &self.played, &self.p.set.tracks, Some(&pl_pref))
                    .into_iter()
                    .map(|s| {
                        let name = lib.tracks.get(&s.id).map(|t| format!("{} — {}", t.name, t.artist)).unwrap_or_default();
                        (s.intent.label(), name, s.why, ids.iter().position(|x| *x == s.id))
                    })
                    .collect(),
                _ => vec![],
            };
            let _ = pref_of;
            ui::SetUi {
                loaded: self.library.is_some(),
                playlists: self.library.as_ref().map(|l| l.playlists.iter().map(|p| p.name.clone()).collect()).unwrap_or_default(),
                rows,
                cur: self.p.set.cur,
                cur_memory,
                played: self.played.clone(),
                analysing: self.analysis_rx.as_ref().map(|_| self.analysis_prog),
                pl_pref,
                suggestions,
            }
        };
        let raw_input = g.egui_state.take_egui_input(&g.ctrl.window);
        // estado da IA do tema Spectral
        let vinst = crate::detect::installed(&crate::detect::models_dir());
        let vstat = {
            let inst = self.vision_install.lock().unwrap().clone();
            if self.vision_installing && (inst.is_empty() || inst.starts_with("erro")) {
                self.vision_installing = false;
                self.vision_err = None;
            }
            if self.vision_installing {
                inst
            } else if inst.starts_with("erro") {
                format!("download falhou: {}", &inst[5..].trim())
            } else if let Some(e) = &self.vision_err {
                e.clone()
            } else if let Some(d) = &self.detector {
                d.with_output(|o| if o.backend.is_empty() { "carregando a IA…".to_string() } else { format!("IA ligada ({}, {:.0} ms por análise)", o.backend, o.ms_avg) })
            } else if !vinst {
                "só contornos (IA não instalada)".into()
            } else if self.p.spectral.nivel == "contorno" {
                "só contornos (escolhido)".into()
            } else if self.guard.level >= 2 {
                "IA pausada: a máquina está no limite".into()
            } else {
                "IA pronta (liga com o tema no ar)".into()
            }
        };
        let mut u = UiCtx {
            map_edit: self.map_edit,
            map_sel: self.map_sel,
            map_focus: self.dual.focus,
            p: &mut self.p,
            sig: &self.sig,
            status: &self.status,
            devices: &self.devices,
            monitors: &self.monitors,
            out_monitor: self.out_on.as_deref().map(|n| n.trim_start_matches(r"\\.\")),
            preview: g.preview.id,
            preview_aspect: aspect,
            stats: self.stats,
            media: media_rows,
            rec: rec_ui,
            preset_name: &mut self.preset_name,
            update: self.upd.lock().map(|s| s.clone()).unwrap_or(crate::update::State::Off),
            media_error: self.media.error.as_deref(),
            cameras: &self.cameras,
            ffmpeg_ok: self.ffmpeg_ok,
            show_panel: self.show_panel,
            tr_info: match self.tr.pending {
                Some(k) if self.li.active() => format!("Transição para {} no tempo 1 do próximo compasso (Link)…", k.def().name),
                _ => self.tr.info(),
            },
            li: self.li,
            link_built: Link::available(),
            pending: self.tr.pending,
            ctl: &mut self.ctl,
            midi_status: &self.midi.status,
            midi_error: self.midi.error.as_deref(),
            show_map: &mut self.show_map,
            sel_ctl: &mut self.sel_ctl,
            msg: &self.msg,
            gpu: &g.gpu_name,
            actions: Vec::new(),
            changed: false,
            blackout: self.blackout_on,
            hold: self.hold,
            cams: self
                .rig
                .cams
                .iter()
                .enumerate()
                .map(|(i, c)| ui::CamRow { label: c.label.clone(), role: c.role, alive: c.alive(), phone: c.is_phone, on_air: i == self.director.cur })
                .collect(),
            phone_url: self.rig.phones.as_ref().map(|s| s.url.clone()),
            qr: self.qr.as_ref().map(|t| t.id()),
            moment: match self.director.moment {
                pulso_core::director::Moment::Groove => "groove",
                pulso_core::director::Moment::BuildUp => "build-up",
                pulso_core::director::Moment::Drop => "drop",
                pulso_core::director::Moment::Breakdown => "breakdown",
            },
            set: set_ui,
            genre_now: gname,
            genre_from_set: gauto,
            vision: vstat,
            vision_installed: vinst,
        };
        let out = g.egui_ctx.run(raw_input, |ctx| ui::draw(ctx, &mut u));
        let (actions, changed) = (std::mem::take(&mut u.actions), u.changed);
        g.egui_state.handle_platform_output(&g.ctrl.window, out.platform_output);
        let tris = g.egui_ctx.tessellate(out.shapes, out.pixels_per_point);
        let queue = g.renderer.queue().clone();
        for (id, delta) in &out.textures_delta.set {
            g.egui_rend.update_texture(&device, &queue, *id, delta);
        }
        let sd = egui_wgpu::ScreenDescriptor { size_in_pixels: [g.ctrl.config.width, g.ctrl.config.height], pixels_per_point: out.pixels_per_point };
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("painel") });
        g.renderer.blit(&mut enc, &g.preview.raw, wgpu::TextureFormat::Rgba8Unorm);
        let cmds = g.egui_rend.update_buffers(&device, &queue, &mut enc, &tris, &sd);
        let view = st.texture.create_view(&Default::default());
        {
            let mut rp = enc
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("egui"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                })
                .forget_lifetime();
            g.egui_rend.render(&mut rp, &tris, &sd);
        }
        queue.submit(cmds.into_iter().chain([enc.finish()]));
        g.ctrl.window.pre_present_notify();
        st.present();
        for id in &out.textures_delta.free {
            g.egui_rend.free_texture(id);
        }
        if changed {
            self.dirty = true;
        }
        for a in actions {
            self.handle_action(a);
        }
    }
}

/// Carrega arquivos de mídia numa thread (decodificar GIF/sondar vídeo é lento).
fn load_media(paths: Vec<std::path::PathBuf>, tx: mpsc::Sender<MediaMsg>) {
    std::thread::spawn(move || {
        for path in paths {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let _ = tx.send(match pulso_media::load_file(&path) {
                Ok(it) => MediaMsg::Item(it),
                Err(e) => MediaMsg::Error(format!("Não consegui abrir {name}: {e}")),
            });
        }
    });
}

impl App {
    /// Fecha o app: salva, termina a gravação (até 3 min) e sai do laço.
    fn shutdown(&mut self, el: &ActiveEventLoop) {
        self.p.save();
        if self.rec.is_some() {
            self.rec_toggle();
            let t0 = Instant::now();
            while t0.elapsed() < Duration::from_secs(180) {
                if !matches!(self.rec_finish.lock().map(|f| f.clone()), Ok(recorder::Finish::Working(_))) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        self.sys_on.store(false, std::sync::atomic::Ordering::Relaxed);
        output::keep_awake(false);
        el.exit();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.gpu.is_none() {
            if let Err(e) = self.init_gpu(el) {
                log::error!("falha ao iniciar a GPU: {e:#}");
                el.exit();
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(g) = self.gpu.as_mut() else { return };
        let is_ctrl = id == g.ctrl.window.id();
        let mut consumed = false;
        if is_ctrl {
            let r = g.egui_state.on_window_event(&g.ctrl.window, &event);
            consumed = r.consumed;
        }
        match &event {
            // fechar a janela de saída (Alt+F4 sem querer no projetor) não encerra o set:
            // só a janela do painel fecha o Pulso
            WindowEvent::CloseRequested if is_ctrl => self.shutdown(el),
            WindowEvent::Focused(f) if is_ctrl => self.ctrl_focused = *f,
            // editor do mapping: o cursor sobre a janela do projetor, em 0..1
            WindowEvent::CursorMoved { position, .. } if !is_ctrl => {
                let s = g.out.window.inner_size();
                let p = [(position.x as f32 / s.width.max(1) as f32).clamp(0.0, 1.0), (position.y as f32 / s.height.max(1) as f32).clamp(0.0, 1.0)];
                self.out_cursor = p;
                if let Some((i, corner, last)) = self.map_drag {
                    if let Some(sf) = self.p.room.surfaces.get_mut(i) {
                        match corner {
                            Some(k) => sf.set_point(k, p),
                            None => sf.shift([p[0] - last[0], p[1] - last[1]]),
                        }
                    }
                    if corner.is_some() {
                        for &(j, m) in &self.map_glue {
                            if let Some(o) = self.p.room.surfaces.get_mut(j) {
                                o.set_point(m, p);
                            }
                        }
                    }
                    self.map_drag = Some((i, corner, p));
                }
            }
            WindowEvent::MouseInput { state, button: winit::event::MouseButton::Left, .. } if !is_ctrl && self.map_edit => {
                if *state == ElementState::Pressed {
                    let p = self.out_cursor;
                    if let Some((i, k)) = self.p.room.pick_corner(p, 0.035) {
                        self.map_sel = Some(i);
                        self.map_point = Some(k);
                        self.map_glue = self.p.room.glued(i, k, 0.01);
                        self.map_drag = Some((i, Some(k), p));
                    } else if let Some(i) = self.p.room.pick_surface(p) {
                        self.map_sel = Some(i);
                        self.map_point = None;
                        self.map_drag = Some((i, None, p));
                    } else {
                        self.map_sel = None;
                    }
                } else if self.map_drag.take().is_some() {
                    self.dirty = true;
                }
            }
            // miniatura sem borda: arrasta clicando nela
            WindowEvent::MouseInput { state: ElementState::Pressed, button: winit::event::MouseButton::Left, .. } if !is_ctrl && self.out_on.is_none() => {
                let _ = g.out.window.drag_window();
            }
            WindowEvent::CloseRequested => {
                if self.p.output.fullscreen {
                    self.toggle_fullscreen();
                }
                self.flash_msg("A janela de saída não fecha sozinha: para sair do Pulso, feche o painel.");
            }
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            WindowEvent::KeyboardInput { event: ev, .. } => {
                let wants = self.gpu.as_ref().map(|g| g.egui_ctx.wants_keyboard_input()).unwrap_or(false);
                if !(is_ctrl && (consumed || wants)) {
                    self.on_key(ev);
                }
            }
            WindowEvent::DroppedFile(path) => load_media(vec![path.clone()], self.media_tx.clone()),
            WindowEvent::RedrawRequested if !is_ctrl => self.frame(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        // --bench: só fecha depois que a gravação (se houver) terminou de gerar o MP4
        // (Working com texto vazio é o estado inicial, sem gravação nenhuma)
        let finishing = matches!(self.rec_finish.lock().map(|f| f.clone()), Ok(recorder::Finish::Working(s)) if !s.is_empty());
        if self.bench.as_ref().is_some_and(|b| Instant::now() >= b.0) && self.rec.is_none() && self.auto_rec.is_none() && !finishing {
            log::info!("bench terminou: {:?}", self.tele.csv_path);
            self.bench = None;
            self.quit = true;
        }
        if self.quit {
            self.quit = false;
            self.shutdown(el);
            return;
        }
        if self.gpu_lost.swap(false, std::sync::atomic::Ordering::Relaxed) {
            self.recover_gpu(el);
        }
        self.check_monitors(el);
        if let Some((secs, started)) = self.auto_rec {
            if self.gpu.is_some() {
                if !started {
                    self.rec_toggle();
                    self.auto_rec = Some((secs, true));
                } else if self.rec.as_ref().is_some_and(|r| r.elapsed().as_secs_f32() >= secs) {
                    self.rec_toggle();
                } else if self.rec.is_none() {
                    let f = self.rec_finish.lock().map(|f| f.clone());
                    if !matches!(f, Ok(recorder::Finish::Working(_))) {
                        log::info!("--gravar terminou: {f:?}");
                        self.sys_on.store(false, std::sync::atomic::Ordering::Relaxed);
                        output::keep_awake(false);
                        el.exit();
                        return;
                    }
                }
            }
        }
        let Some(g) = self.gpu.as_ref() else { return };
        let s = g.out.window.inner_size();
        let fps = self.target_fps();
        if s.width == 0 || s.height == 0 || self.out_hidden {
            // saída minimizada ou escondida: sem vsync para esperar, o relógio dita o ritmo
            let next = self.last_frame + Duration::from_secs_f64(1.0 / fps.clamp(1, 60) as f64);
            if Instant::now() + Duration::from_micros(500) >= next {
                self.frame();
            }
            let next = self.last_frame + Duration::from_secs_f64(1.0 / fps.clamp(1, 60) as f64);
            el.set_control_flow(ControlFlow::WaitUntil(next));
        } else if fps > 0 {
            // limite de fps: espera até a hora do próximo quadro
            let next = self.last_frame + Duration::from_secs_f64(1.0 / fps as f64);
            if Instant::now() + Duration::from_micros(500) >= next {
                g.out.window.request_redraw();
                el.set_control_flow(ControlFlow::Poll);
            } else {
                el.set_control_flow(ControlFlow::WaitUntil(next));
            }
        } else {
            el.set_control_flow(ControlFlow::Poll);
            g.out.window.request_redraw();
        }
    }
}

#[allow(dead_code)]
fn _assert_send() {
    fn is_send<T: Send>() {}
    is_send::<MediaMsg>();
}

/// Ícone das janelas: escudo NQT invertido.
fn app_icon() -> Option<winit::window::Icon> {
    let img = image::load_from_memory(include_bytes!("../assets/icone-256.png")).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    winit::window::Icon::from_rgba(img.into_raw(), w, h).ok()
}
