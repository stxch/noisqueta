//! Render do Pulso em wgpu.
//!
//! Pipeline por quadro (igual ao web):
//! tema -> alvo de feedback (ping-pong) -> passe final (FS_OUT) -> textura `final`.
//! A textura `final` é copiada (blit) para a janela do projetor, para o preview
//! do painel e, na fase 8, para a gravação. O visual é renderizado uma vez só.
//!
//! Tudo em `Rgba8Unorm` sem sRGB, como o WebGL: o rastro depende dessa
//! quantização de 8 bits e os valores vão crus para a tela.

pub mod rec;
pub mod safety;
pub mod timer;
pub mod poc_mapping;
pub mod mapping;
pub mod uniforms;

use pulso_core::ThemeId;
use std::collections::HashMap;
pub use rec::PipRect;
pub use safety::SafetyFrame;
pub use uniforms::{OutUniforms, ThemeUniforms, TrUniforms};

pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

const COMMON: &str = include_str!("shaders/common.wgsl");
const THEME_HEAD: &str = include_str!("shaders/theme_head.wgsl");
const OUT: &str = include_str!("shaders/out.wgsl");
const BLIT: &str = include_str!("shaders/blit.wgsl");
const TRANSITION: &str = include_str!("shaders/transition.wgsl");
const CAM_LIB: &str = include_str!("shaders/cam_lib.wgsl");

/// Código WGSL de cada tema (fonte procedural + efeito).
pub fn theme_source(t: ThemeId) -> Option<&'static str> {
    match t {
        ThemeId::Xerox => Some(include_str!("shaders/xerox.wgsl")),
        ThemeId::Simas => Some(include_str!("shaders/simas.wgsl")),
        ThemeId::Analog => Some(include_str!("shaders/analog.wgsl")),
        ThemeId::Psy => Some(include_str!("shaders/psy.wgsl")),
        ThemeId::Noite => Some(include_str!("shaders/noite.wgsl")),
        ThemeId::Esfera => Some(include_str!("shaders/esfera.wgsl")),
        ThemeId::Recorte => Some(include_str!("shaders/recorte.wgsl")),
        ThemeId::Vhs => Some(include_str!("shaders/vhs.wgsl")),
        ThemeId::Cyber => Some(include_str!("shaders/cyber.wgsl")),
        ThemeId::Found => Some(include_str!("shaders/found.wgsl")),
        ThemeId::Pressao => Some(include_str!("shaders/pressao.wgsl")),
        ThemeId::Reticula => Some(include_str!("shaders/reticula.wgsl")),
        ThemeId::Fosforo => Some(include_str!("shaders/fosforo.wgsl")),
        ThemeId::Subsolo => Some(include_str!("shaders/subsolo.wgsl")),
        ThemeId::Estilhaco => Some(include_str!("shaders/estilhaco.wgsl")),
        ThemeId::Sangria => Some(include_str!("shaders/sangria.wgsl")),
        ThemeId::Spectral => Some(include_str!("shaders/spectral.wgsl")),
    }
}

/// Monta o shader completo de um tema: comum + cabeçalho + tema.
pub fn theme_module_source(t: ThemeId) -> Option<String> {
    // a biblioteca (tensão, drop, duotone, carimbos) vale para os temas do nativo;
    // os 4 do web ficam como no index.html
    let cam = if matches!(t, ThemeId::Xerox | ThemeId::Simas | ThemeId::Analog | ThemeId::Psy) { "" } else { CAM_LIB };
    theme_source(t).map(|s| format!("{COMMON}\n{THEME_HEAD}\n{cam}\n{s}"))
}

pub fn out_module_source() -> String {
    format!("{COMMON}\n{OUT}")
}

pub fn transition_module_source() -> String {
    format!("{COMMON}\n{TRANSITION}")
}

pub fn blit_module_source() -> &'static str {
    BLIT
}

struct Target {
    tex: wgpu::Texture,
    view: wgpu::TextureView,
}

fn target(device: &wgpu::Device, w: u32, h: u32, label: &str, extra: wgpu::TextureUsages) -> Target {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | extra,
        view_formats: &[wgpu::TextureFormat::Rgba8UnormSrgb],
    });
    let view = tex.create_view(&Default::default());
    Target { tex, view }
}

fn pipeline(
    device: &wgpu::Device,
    label: &str,
    module: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    vs: &str,
    fs: &str,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(vs),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fs),
            targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}

fn pass<'a>(enc: &'a mut wgpu::CommandEncoder, view: &'a wgpu::TextureView, label: &str) -> wgpu::RenderPass<'a> {
    enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
    })
}

/// Transição em andamento: o tema antigo é desenhado com os ajustes que tinha.
pub struct TrFrame {
    pub from: ThemeId,
    pub from_tu: ThemeUniforms,
    /// Modo 0–8 do FS_TR.
    pub mode: u8,
    /// Progresso já suavizado (smoothstep).
    pub p: f32,
    pub t: f32,
    pub beat: f32,
    /// Cores do tema novo.
    pub c: [[f32; 4]; 3],
    /// Vídeo integrado: o tema que sai é desenhado só no primeiro quadro e fica
    /// congelado (a transição custa quase o mesmo que um tema só).
    pub freeze_old: bool,
}

/// Entradas de um quadro.
pub struct Frame {
    pub theme: ThemeId,
    pub tu: ThemeUniforms,
    pub ou: OutUniforms,
    pub tr: Option<TrFrame>,
    /// Limitador de flash aplicado ao quadro pronto.
    pub safety: SafetyFrame,
}

struct Layouts {
    theme: wgpu::BindGroupLayout,
    out: wgpu::BindGroupLayout,
    blit: wgpu::BindGroupLayout,
    tr: wgpu::BindGroupLayout,
}

struct Groups {
    /// theme[slot][k]: uniforms do slot (0 = tema antigo, 1 = atual) e feedback fb[k]
    theme: [[wgpu::BindGroup; 2]; 2],
    /// out[k] lê fb[k]
    out: [wgpu::BindGroup; 2],
    final_: wgpu::BindGroup,
    /// lê fbx[0] (antigo) e fbx[1] (novo)
    tr: wgpu::BindGroup,
}

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    w: u32,
    h: u32,
    sampler: wgpu::Sampler,
    lay: Layouts,
    theme_pipes: HashMap<ThemeId, wgpu::RenderPipeline>,
    out_pipe: wgpu::RenderPipeline,
    tr_pipe: wgpu::RenderPipeline,
    blit_layout: wgpu::PipelineLayout,
    blit_module: wgpu::ShaderModule,
    blit_pipes: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
    theme_ubuf: [wgpu::Buffer; 2],
    out_ubuf: wgpu::Buffer,
    tr_ubuf: wgpu::Buffer,
    fb: [Target; 2],
    /// alvos dos dois temas durante a transição (fbX do web)
    fbx: [Target; 2],
    final_: Target,
    /// saída do passe final antes da camada de segurança
    pre: Target,
    safety: safety::Safety,
    media: Target,
    media_size: [f32; 2],
    has_media: bool,
    media_nv12: bool,
    /// O quadro do tema antigo já está em `fbx[0]` (transição congelada).
    old_frozen: bool,
    g: Groups,
    cur: usize,
    rec: Option<rec::Rec>,
    /// Tempo de GPU por etapa (se o adaptador tiver marcas de tempo).
    timer: Option<timer::GpuTimer>,
}

impl Renderer {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, w: u32, h: u32) -> anyhow::Result<Self> {
        let (w, h) = (w.max(2), h.max(2));
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("linear-clamp"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let tex_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let ubuf_entry = wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let samp_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let bgl = |label: &str, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries })
        };
        let lay = Layouts {
            theme: bgl("theme-bgl", &[ubuf_entry, tex_entry(1), tex_entry(2), samp_entry(3)]),
            out: bgl("out-bgl", &[ubuf_entry, tex_entry(1), samp_entry(2)]),
            blit: bgl("blit-bgl", &[tex_entry(0), samp_entry(1)]),
            tr: bgl("tr-bgl", &[ubuf_entry, tex_entry(1), tex_entry(2), samp_entry(3)]),
        };
        let layout = |bgl: &wgpu::BindGroupLayout, l: &str| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(l), bind_group_layouts: &[bgl], push_constant_ranges: &[] })
        };
        let theme_layout = layout(&lay.theme, "theme-layout");
        let out_layout = layout(&lay.out, "out-layout");
        let tr_layout = layout(&lay.tr, "tr-layout");
        let blit_layout = layout(&lay.blit, "blit-layout");

        let module = |label: &str, src: String| device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::ShaderSource::Wgsl(src.into()) });
        let mut theme_pipes = HashMap::new();
        for t in pulso_core::ORDER {
            if let Some(src) = theme_module_source(t) {
                let m = module(t.key(), src);
                theme_pipes.insert(t, pipeline(&device, t.key(), &m, &theme_layout, "vs_main", "fs_main", FORMAT));
            }
        }
        let out_pipe = pipeline(&device, "out", &module("out", out_module_source()), &out_layout, "vs_main", "fs_main", FORMAT);
        let tr_pipe = pipeline(&device, "transition", &module("transition", transition_module_source()), &tr_layout, "vs_main", "fs_main", FORMAT);
        let blit_module = module("blit", BLIT.to_string());

        let ubuf = |size: usize, l: &str| {
            device.create_buffer(&wgpu::BufferDescriptor { label: Some(l), size: size as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
        };
        let theme_ubuf = [ubuf(std::mem::size_of::<ThemeUniforms>(), "theme-u-antigo"), ubuf(std::mem::size_of::<ThemeUniforms>(), "theme-u")];
        let out_ubuf = ubuf(std::mem::size_of::<OutUniforms>(), "out-u");
        let tr_ubuf = ubuf(std::mem::size_of::<TrUniforms>(), "tr-u");

        let media = target(&device, 1, 1, "media", wgpu::TextureUsages::COPY_DST);
        queue.write_texture(
            media.tex.as_image_copy(),
            &[0, 0, 0, 255],
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4), rows_per_image: None },
            wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        );
        let (fb, fbx, final_) = Self::targets(&device, w, h);
        let pre = target(&device, w, h, "pre-seguranca", wgpu::TextureUsages::empty());
        let safety = safety::Safety::new(&device, &pre.view, FORMAT);
        let g = Self::groups(&device, &lay, &theme_ubuf, &out_ubuf, &tr_ubuf, &sampler, &fb, &fbx, &media, &final_);
        let timer = timer::GpuTimer::new(&device, &queue);
        let mut r = Self {
            timer,
            device,
            queue,
            w,
            h,
            sampler,
            lay,
            theme_pipes,
            out_pipe,
            tr_pipe,
            blit_layout,
            blit_module,
            blit_pipes: HashMap::new(),
            theme_ubuf,
            out_ubuf,
            tr_ubuf,
            fb,
            fbx,
            final_,
            pre,
            safety,
            media,
            media_size: [1.0, 1.0],
            has_media: false,
            media_nv12: false,
            old_frozen: false,
            g,
            cur: 0,
            rec: None,
        };
        r.clear_feedback();
        Ok(r)
    }

    fn targets(device: &wgpu::Device, w: u32, h: u32) -> ([Target; 2], [Target; 2], Target) {
        let e = wgpu::TextureUsages::empty();
        (
            [target(device, w, h, "fb0", e), target(device, w, h, "fb1", e)],
            [target(device, w, h, "fbx-antigo", e), target(device, w, h, "fbx-novo", e)],
            target(device, w, h, "final", wgpu::TextureUsages::COPY_SRC),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn groups(
        device: &wgpu::Device,
        lay: &Layouts,
        theme_ubuf: &[wgpu::Buffer; 2],
        out_ubuf: &wgpu::Buffer,
        tr_ubuf: &wgpu::Buffer,
        sampler: &wgpu::Sampler,
        fb: &[Target; 2],
        fbx: &[Target; 2],
        media: &Target,
        final_: &Target,
    ) -> Groups {
        fn tv(t: &Target) -> wgpu::BindingResource<'_> {
            wgpu::BindingResource::TextureView(&t.view)
        }
        let bg = |label: &str, layout: &wgpu::BindGroupLayout, res: Vec<wgpu::BindingResource<'_>>| {
            let entries: Vec<_> = res.into_iter().enumerate().map(|(i, resource)| wgpu::BindGroupEntry { binding: i as u32, resource }).collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(label), layout, entries: &entries })
        };
        let samp = || wgpu::BindingResource::Sampler(sampler);
        let theme = |slot: usize, k: usize| bg("theme-bg", &lay.theme, vec![theme_ubuf[slot].as_entire_binding(), tv(media), tv(&fb[k]), samp()]);
        let out = |k: usize| bg("out-bg", &lay.out, vec![out_ubuf.as_entire_binding(), tv(&fb[k]), samp()]);
        Groups {
            theme: [[theme(0, 0), theme(0, 1)], [theme(1, 0), theme(1, 1)]],
            out: [out(0), out(1)],
            final_: bg("final-bg", &lay.blit, vec![tv(final_), samp()]),
            tr: bg("tr-bg", &lay.tr, vec![tr_ubuf.as_entire_binding(), tv(&fbx[0]), tv(&fbx[1]), samp()]),
        }
    }

    fn rebuild_bind_groups(&mut self) {
        self.g = Self::groups(
            &self.device, &self.lay, &self.theme_ubuf, &self.out_ubuf, &self.tr_ubuf, &self.sampler, &self.fb, &self.fbx, &self.media, &self.final_,
        );
    }

    fn clear_feedback(&mut self) {
        let mut enc = self.device.create_command_encoder(&Default::default());
        for t in &self.fb {
            pass(&mut enc, &t.view, "clear");
        }
        self.queue.submit([enc.finish()]);
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }
    pub fn size(&self) -> (u32, u32) {
        (self.w, self.h)
    }
    pub fn has_theme(&self, t: ThemeId) -> bool {
        self.theme_pipes.contains_key(&t)
    }
    pub fn has_media(&self) -> bool {
        self.has_media
    }
    pub fn media_size(&self) -> [f32; 2] {
        self.media_size
    }

    /// Muda a resolução interna (recria os alvos; não é chamado por quadro).
    pub fn resize(&mut self, w: u32, h: u32) {
        let (w, h) = (w.max(2), h.max(2));
        if (w, h) == (self.w, self.h) {
            return;
        }
        self.w = w;
        self.h = h;
        (self.fb, self.fbx, self.final_) = Self::targets(&self.device, w, h);
        self.pre = target(&self.device, w, h, "pre-seguranca", wgpu::TextureUsages::empty());
        self.safety.rebind(&self.device, &self.pre.view);
        self.rebuild_bind_groups();
        self.clear_feedback();
    }

    /// Troca a mídia por uma imagem RGBA8 (linha 0 = topo).
    pub fn set_media_rgba(&mut self, w: u32, h: u32, rgba: &[u8]) {
        let max = self.device.limits().max_texture_dimension_2d;
        if w == 0 || h == 0 || w > max || h > max || rgba.len() < (w * h * 4) as usize {
            return;
        }
        if self.media.tex.width() != w || self.media.tex.height() != h || self.media.tex.format() != FORMAT || !self.has_media {
            self.media = target(&self.device, w, h, "media", wgpu::TextureUsages::COPY_DST);
            self.rebuild_bind_groups();
        }
        self.queue.write_texture(
            self.media.tex.as_image_copy(),
            rgba,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * w), rows_per_image: None },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.media_size = [w as f32, h as f32];
        self.has_media = true;
        self.media_nv12 = false;
    }

    /// Quadro NV12 (câmera): uma textura R8 com o Y em cima e o UV intercalado
    /// embaixo; o shader converte para RGB (BT.601, faixa limitada).
    pub fn set_media_nv12(&mut self, w: u32, h: u32, nv12: &[u8]) {
        let max = self.device.limits().max_texture_dimension_2d;
        let th = h * 3 / 2;
        if w == 0 || h == 0 || w > max || th > max || nv12.len() < (w * th) as usize {
            return;
        }
        if self.media.tex.width() != w || self.media.tex.height() != th || self.media.tex.format() != wgpu::TextureFormat::R8Unorm || !self.has_media {
            let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("media-nv12"),
                size: wgpu::Extent3d { width: w, height: th, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = tex.create_view(&Default::default());
            self.media = Target { tex, view };
            self.rebuild_bind_groups();
        }
        self.queue.write_texture(
            self.media.tex.as_image_copy(),
            nv12,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w), rows_per_image: None },
            wgpu::Extent3d { width: w, height: th, depth_or_array_layers: 1 },
        );
        self.media_size = [w as f32, h as f32];
        self.has_media = true;
        self.media_nv12 = true;
    }

    /// Logo por cima do visual (PNG do DJ ou escudo), RGBA8.
    pub fn set_overlay_rgba(&mut self, w: u32, h: u32, rgba: &[u8]) {
        self.safety.set_overlay(&self.device, &self.queue, &self.pre.view, w, h, rgba);
    }

    /// Atualiza o logo/sobreposição a cada quadro (waveform ao vivo). Cria na
    /// primeira vez ou quando o tamanho muda.
    pub fn update_overlay_rgba(&mut self, w: u32, h: u32, rgba: &[u8]) {
        if !self.safety.write_overlay(&self.queue, w, h, rgba) {
            self.safety.set_overlay(&self.device, &self.queue, &self.pre.view, w, h, rgba);
        }
    }

    /// Tamanho do logo carregado ((0, 0) = nenhum).
    pub fn overlay_size(&self) -> (u32, u32) {
        self.safety.ov_size
    }

    pub fn clear_media(&mut self) {
        self.has_media = false;
    }

    fn fill(&self, tu: &ThemeUniforms) -> ThemeUniforms {
        let mut tu = *tu;
        tu.res = [self.w as f32, self.h as f32];
        tu.texres = self.media_size;
        tu.has = if !self.has_media { 0.0 } else if self.media_nv12 { 2.0 } else { 1.0 };
        tu
    }

    fn theme_pipe(&self, t: ThemeId) -> &wgpu::RenderPipeline {
        self.theme_pipes.get(&t).unwrap_or_else(|| &self.theme_pipes[&ThemeId::Xerox])
    }

    /// Renderiza um quadro até a textura `final` (o `render()` do web).
    pub fn render(&mut self, enc: &mut wgpu::CommandEncoder, f: &Frame) {
        let src = 1 - self.cur;
        let dst = self.cur;
        let tu = self.fill(&f.tu);
        let mut ou = f.ou;
        ou.res = tu.res;
        self.queue.write_buffer(&self.theme_ubuf[1], 0, bytemuck::bytes_of(&tu));
        self.queue.write_buffer(&self.out_ubuf, 0, bytemuck::bytes_of(&ou));
        let draw = |enc: &mut wgpu::CommandEncoder, view: &wgpu::TextureView, pipe: &wgpu::RenderPipeline, bg: &wgpu::BindGroup, label: &str| {
            let mut p = pass(enc, view, label);
            p.set_pipeline(pipe);
            p.set_bind_group(0, bg, &[]);
            p.draw(0..3, 0..1);
        };
        if let Some(tr) = &f.tr {
            // os dois temas leem o mesmo feedback; a transição escreve no feedback
            let old = self.fill(&tr.from_tu);
            self.queue.write_buffer(&self.theme_ubuf[0], 0, bytemuck::bytes_of(&old));
            let tru = TrUniforms { res: tu.res, p: tr.p, mode: tr.mode as f32, t: tr.t, bt: tr.beat, pad: [0.0; 2], c1: tr.c[0], c2: tr.c[1], c3: tr.c[2] };
            self.queue.write_buffer(&self.tr_ubuf, 0, bytemuck::bytes_of(&tru));
            if !(tr.freeze_old && self.old_frozen) {
                draw(enc, &self.fbx[0].view, self.theme_pipe(tr.from), &self.g.theme[0][src], "tema-antigo");
            }
            self.old_frozen = tr.freeze_old;
            draw(enc, &self.fbx[1].view, self.theme_pipe(f.theme), &self.g.theme[1][src], "tema-novo");
            if let Some(t) = self.timer.as_mut() {
                t.mark(enc, "temas_transicao");
            }
            draw(enc, &self.fb[dst].view, &self.tr_pipe, &self.g.tr, "transicao");
        } else {
            self.old_frozen = false;
            draw(enc, &self.fb[dst].view, self.theme_pipe(f.theme), &self.g.theme[1][src], "tema");
        }
        if let Some(t) = self.timer.as_mut() {
            t.mark(enc, if f.tr.is_some() { "transicao" } else { "tema" });
        }
        draw(enc, &self.pre.view, &self.out_pipe, &self.g.out[dst], "out");
        if let Some(t) = self.timer.as_mut() {
            t.mark(enc, "passe_final");
        }
        self.safety.run(enc, &self.queue, &self.final_.view, &f.safety);
        if let Some(t) = self.timer.as_mut() {
            t.mark(enc, "limitador");
        }
        self.cur = src;
    }

    /// Telemetria: começo do quadro (antes de `render`).
    pub fn gpu_begin(&mut self, enc: &mut wgpu::CommandEncoder) {
        if let Some(t) = self.timer.as_mut() {
            t.begin(enc);
        }
    }

    /// Telemetria: fim de uma etapa feita fora do renderizador (gravação, telas).
    pub fn gpu_mark(&mut self, enc: &mut wgpu::CommandEncoder, label: &'static str) {
        if let Some(t) = self.timer.as_mut() {
            t.mark(enc, label);
        }
    }

    /// Telemetria: fim do quadro (antes do submit).
    pub fn gpu_end(&mut self, enc: &mut wgpu::CommandEncoder) {
        if let Some(t) = self.timer.as_mut() {
            t.end(enc);
        }
    }

    /// Telemetria: depois do submit. Devolve (etapa, ms) de um quadro já medido.
    pub fn gpu_poll(&mut self) -> Option<Vec<(&'static str, f32)>> {
        let d = self.device.clone();
        self.timer.as_mut()?.poll(&d)
    }

    pub fn gpu_timing(&self) -> bool {
        self.timer.is_some()
    }

    /// Copia o quadro final para `view` (janela, preview…), escalando.
    pub fn blit(&mut self, enc: &mut wgpu::CommandEncoder, view: &wgpu::TextureView, format: wgpu::TextureFormat) {
        if !self.blit_pipes.contains_key(&format) {
            let p = pipeline(&self.device, "blit", &self.blit_module, &self.blit_layout, "vs_blit", "fs_blit", format);
            self.blit_pipes.insert(format, p);
        }
        let pipe = &self.blit_pipes[&format];
        let mut p = pass(enc, view, "blit");
        p.set_pipeline(pipe);
        p.set_bind_group(0, &self.g.final_, &[]);
        p.draw(0..3, 0..1);
    }

    /// Lê o quadro final como RGBA8 (para snapshot). Bloqueia até a GPU terminar.
    pub fn read_final(&self) -> anyhow::Result<Vec<u8>> {
        self.read_texture(&self.final_.tex)
    }

    /// Quadro final (para o mapping usar um renderizador extra como fonte).
    pub fn final_view(&self) -> &wgpu::TextureView {
        &self.final_.view
    }

    /// Quadro sem logo nem limitador (o passe final já aplicado), na mesma
    /// orientação da saída. Fonte "tema" do mapping, que tem limitador próprio.
    pub fn theme_view(&self) -> &wgpu::TextureView {
        &self.pre.view
    }

    /// Lê uma textura RGBA8 (com COPY_SRC) para a CPU. Bloqueia.
    pub fn read_texture(&self, tex: &wgpu::Texture) -> anyhow::Result<Vec<u8>> {
        let (w, h) = (tex.width(), tex.height());
        let bpr = (4 * w).div_ceil(256) * 256;
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (bpr * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bpr), rows_per_image: Some(h) } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit([enc.finish()]);
        let slice = buf.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::wait_indefinitely())?;
        let data = slice.get_mapped_range();
        let mut out = Vec::with_capacity((4 * w * h) as usize);
        for row in 0..h {
            let s = (row * bpr) as usize;
            out.extend_from_slice(&data[s..s + (4 * w) as usize]);
        }
        drop(data);
        buf.unmap();
        Ok(out)
    }
}

/// Instância do wgpu. No Windows o padrão é DX12: é o mesmo caminho de
/// compilação de shader do Chrome (ANGLE -> D3D). No Vulkan da NVIDIA o
/// compilador reordena as contas do `hash(sin(...)*43758)` e o ruído procedural
/// ganha bordas quadradas que não existem no web. `WGPU_BACKEND` ainda manda.
pub fn instance() -> wgpu::Instance {
    let mut desc = wgpu::InstanceDescriptor::from_env_or_default();
    if std::env::var_os("WGPU_BACKEND").is_none() && cfg!(windows) {
        desc.backends = wgpu::Backends::DX12;
    }
    wgpu::Instance::new(&desc)
}

/// `PULSO_GPU=integrada` força o vídeo integrado (para medir o modo Lite num
/// notebook com duas placas); o padrão é a placa de alto desempenho.
pub fn prefer_integrated() -> bool {
    std::env::var("PULSO_GPU").is_ok_and(|v| v.eq_ignore_ascii_case("integrada"))
}

/// Pede o adaptador de alto desempenho; se o DX12 falhar, tenta os outros backends.
pub fn request_adapter(surface: Option<&wgpu::Surface<'_>>, inst: &wgpu::Instance) -> anyhow::Result<wgpu::Adapter> {
    let power_preference = if prefer_integrated() { wgpu::PowerPreference::LowPower } else { wgpu::PowerPreference::HighPerformance };
    let opts = wgpu::RequestAdapterOptions { power_preference, force_fallback_adapter: false, compatible_surface: surface };
    Ok(pollster::block_on(inst.request_adapter(&opts))?)
}

/// Cria um device sem janela (snapshot e testes), preferindo a GPU dedicada.
pub fn headless_device() -> anyhow::Result<(wgpu::Device, wgpu::Queue, wgpu::AdapterInfo)> {
    let mut inst = instance();
    let adapter = match request_adapter(None, &inst) {
        Ok(a) => a,
        Err(_) => {
            inst = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
            request_adapter(None, &inst)?
        }
    };
    let info = adapter.get_info();
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { label: Some("pulso"), required_features: timer::wanted_features(&adapter), ..Default::default() }))?;
    Ok((device, queue, info))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn validate(src: &str, name: &str) {
        let module = naga::front::wgsl::parse_str(src).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(src)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
    }

    /// Captura NV12 na GPU: branco -> Y 235, preto -> Y 16, cinza neutro -> UV 128,
    /// picture-in-picture no canto pedido. Precisa de GPU (roda no notebook).
    #[test]
    fn captura_nv12_na_gpu() {
        let Ok((device, queue, _)) = headless_device() else {
            eprintln!("sem GPU: pulando");
            return;
        };
        let (w, h) = (256u32, 128u32);
        let mut r = Renderer::new(device, queue, w, h).unwrap();
        // mídia metade branca (esquerda), metade preta; passe final neutro com
        // vinheta desligada não existe, então medimos no centro de cada metade
        let mut img = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let v = if x < w / 2 { 255 } else { 0 };
                let i = ((y * w + x) * 4) as usize;
                img[i..i + 4].copy_from_slice(&[v, v, v, 255]);
            }
        }
        r.set_media_rgba(w, h, &img);
        r.rec_begin(w, h);
        let pip = vec![255u8; 16 * 16 * 4];
        r.rec_set_pip(16, 16, &pip);
        // tema Psicodélico com cores neutras repassa a mídia quase igual; o que
        // importa aqui é a conversão, então comparamos com o RGB do quadro final
        let f = Frame { theme: ThemeId::Psy, tu: ThemeUniforms { mix: 0.0, ..Default::default() }, ou: OutUniforms::default(), tr: None, safety: SafetyFrame::default() };
        let mut enc = r.device().create_command_encoder(&Default::default());
        r.render(&mut enc, &f);
        assert!(r.rec_capture(&mut enc, 7, Some(PipRect { x: 224.0, y: 0.0, w: 32.0, h: 32.0 })));
        r.queue().submit([enc.finish()]);
        r.rec_after_submit();
        let rgb = r.read_final().unwrap();
        let _ = r.device().poll(wgpu::PollType::wait_indefinitely());
        let mut got = None;
        let mut out = Vec::new();
        r.rec_poll(&mut out, |i, d| got = Some((i, d.to_vec())));
        let (idx, nv12) = got.expect("quadro não chegou");
        assert_eq!(idx, 7);
        assert_eq!(nv12.len(), (w * h * 3 / 2) as usize);
        let px = |x: u32, y: u32| {
            let i = ((y * w + x) * 4) as usize;
            [rgb[i] as f32, rgb[i + 1] as f32, rgb[i + 2] as f32]
        };
        let ymat = |c: [f32; 3]| 16.0 + (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]) * 219.0 / 255.0;
        for (x, y) in [(40u32, 64u32), (180, 100)] {
            let want = ymat(px(x, y));
            let got = nv12[(y * w + x) as usize] as f32;
            assert!((want - got).abs() <= 2.0, "Y em ({x},{y}): esperado {want:.0}, veio {got}");
        }
        // PiP branco no canto superior direito (linha 0 = topo no NV12 do ffmpeg)
        let y_pip = nv12[(4 * w + 240) as usize];
        assert!(y_pip >= 233, "picture-in-picture: Y {y_pip}");
        // UV de um pixel cinza/branco é neutro
        let uv0 = (w * h) as usize;
        let (u, v) = (nv12[uv0 + 2 * 10], nv12[uv0 + 2 * 10 + 1]);
        assert!((u as i32 - 128).abs() <= 3 && (v as i32 - 128).abs() <= 3, "UV {u},{v}");
    }

    #[test]
    fn shaders_validos() {
        for t in pulso_core::ORDER {
            if let Some(s) = theme_module_source(t) {
                validate(&s, t.key());
            }
        }
        validate(&out_module_source(), "out");
        validate(blit_module_source(), "blit");
        validate(&transition_module_source(), "transition");
        validate(include_str!("shaders/nv12.wgsl"), "nv12");
        validate(&safety::measure_source(), "seguranca-medir");
        validate(&safety::state_source(), "seguranca-estado");
        validate(&safety::apply_source(), "seguranca-aplicar");
        validate(mapping::SHADER, "mapping");
    }

    /// Strobo de tela cheia a 8 Hz (preto ↔ branco): sem a camada de segurança
    /// passam ~8 flashes por segundo; com ela, no máximo o limite (3 ou 2).
    #[test]
    fn limitador_segura_strobo_de_8hz() {
        let Ok((device, queue, _)) = headless_device() else {
            eprintln!("sem GPU: pulando");
            return;
        };
        let (w, h) = (64u32, 36u32);
        let mut r = Renderer::new(device, queue, w, h).unwrap();
        let mut run = |enabled: bool, limit: f32| -> (usize, f32) {
            let fps = 60.0;
            let mut lums = Vec::new();
            for i in 0..240 {
                let t = 100.0 * (limit + enabled as u8 as f32) + i as f32 / fps; // relógio novo por rodada
                let on = (t * 8.0).fract() < 0.5;
                let ou = OutUniforms { int: if on { 1.0 } else { 0.0 }, flash: if on { 1.0 } else { 0.0 }, ..Default::default() };
                let f = Frame { theme: ThemeId::Xerox, tu: ThemeUniforms::default(), ou, tr: None, safety: SafetyFrame { t, limit, enabled, red_guard: true, overlay: None } };
                let mut enc = r.device().create_command_encoder(&Default::default());
                r.render(&mut enc, &f);
                r.queue().submit([enc.finish()]);
                let px = r.read_final().unwrap();
                let lin = |v: u8| {
                    let c = v as f32 / 255.0;
                    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
                };
                let n = (w * h) as usize;
                let mean = (0..n).map(|k| 0.2126 * lin(px[4 * k]) + 0.7152 * lin(px[4 * k + 1]) + 0.0722 * lin(px[4 * k + 2])).sum::<f32>() / n as f32;
                lums.push((t, mean));
            }
            // conta transições (≥ 0,1 com o lado escuro < 0,8) e o pior segundo
            let mut times = Vec::new();
            let (mut e, mut dir) = (lums[0].1, -1.0f32);
            for &(t, l) in &lums {
                if dir <= 0.0 {
                    if l - e >= 0.1 && e < 0.8 { times.push(t); dir = 1.0; e = l; } else { e = e.min(l); }
                } else if e - l >= 0.1 && l < 0.8 { times.push(t); dir = -1.0; e = l; } else { e = e.max(l); }
            }
            let worst = times.iter().map(|&a| times.iter().filter(|&&b| b >= a && b - a < 1.0).count()).max().unwrap_or(0);
            let max_l = lums.iter().map(|x| x.1).fold(0.0, f32::max);
            (worst, max_l)
        };
        let (sem, max_sem) = run(false, 3.0);
        assert!(sem >= 14, "sem limitador deveria piscar ~16 transições/s, deu {sem}");
        assert!(max_sem > 0.5, "o flash deveria chegar perto do branco: {max_sem}");
        let (padrao, _) = run(true, 3.0);
        assert!(padrao <= 6, "padrão: {padrao} transições num segundo (> 3 flashes)");
        let (rigido, _) = run(true, 2.0);
        assert!(rigido <= 4, "Safe Mode: {rigido} transições num segundo (> 2 flashes)");
        eprintln!("transições no pior segundo: sem {sem}, padrão {padrao}, Safe Mode {rigido}");
    }
}
