//! Camada de segurança visual: limitador de flash e de vermelho saturado no
//! quadro pronto, antes de ele virar o `final` (projetor, preview e gravação).
//!
//! Três estágios na GPU, todos no mesmo quadro e sem leitura pela CPU:
//! 1. `cs_measure` mede a luminância linear e a área de vermelho saturado numa
//!    grade de 128×72 amostras;
//! 2. `cs_state` (uma invocação) conta as transições do último segundo e decide
//!    o ganho e a dessaturação;
//! 3. `fs_main` aplica e escreve o `final`.

use bytemuck::{Pod, Zeroable};

const COMMON: &str = include_str!("shaders/common.wgsl");
const S_COMMON: &str = include_str!("shaders/safety_common.wgsl");
const MEASURE: &str = include_str!("shaders/safety_measure.wgsl");
const STATE: &str = include_str!("shaders/safety_state.wgsl");
const APPLY: &str = include_str!("shaders/safety_apply.wgsl");

pub fn measure_source() -> String {
    format!("{S_COMMON}\n{MEASURE}")
}
pub fn state_source() -> String {
    format!("{S_COMMON}\n{STATE}")
}
pub fn apply_source() -> String {
    format!("{COMMON}\n{S_COMMON}\n{APPLY}")
}

/// Ajustes da camada de segurança para um quadro.
#[derive(Clone, Copy, Debug)]
pub struct SafetyFrame {
    /// Relógio em segundos (monotônico).
    pub t: f32,
    /// Flashes por segundo permitidos (3 no padrão, 2 no Safe Mode).
    pub limit: f32,
    pub enabled: bool,
    pub red_guard: bool,
    /// Logo por cima: retângulo em pixels (x, y a partir do topo, largura,
    /// altura) e opacidade.
    pub overlay: Option<[f32; 5]>,
}

impl Default for SafetyFrame {
    fn default() -> Self {
        Self { t: 0.0, limit: 3.0, enabled: true, red_guard: true, overlay: None }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Su {
    t: f32,
    limit: f32,
    enabled: f32,
    red_guard: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Ov {
    rect: [f32; 4],
    opacity: f32,
    on: f32,
    pad: [f32; 2],
}

/// Tamanho do `St` do WGSL: 16 escalares + 2 × 16 tempos.
const ST_SIZE: u64 = (16 + 32) * 4;
const PARTS_SIZE: u64 = 144 * 16;

pub(crate) struct Safety {
    measure: wgpu::ComputePipeline,
    state: wgpu::ComputePipeline,
    apply: wgpu::RenderPipeline,
    lay_m: wgpu::BindGroupLayout,
    lay_a: wgpu::BindGroupLayout,
    parts: wgpu::Buffer,
    st: wgpu::Buffer,
    su: wgpu::Buffer,
    bg_m: wgpu::BindGroup,
    bg_s: wgpu::BindGroup,
    bg_a: wgpu::BindGroup,
    ov_buf: wgpu::Buffer,
    ov_view: wgpu::TextureView,
    ov_tex: Option<wgpu::Texture>,
    ov_samp: wgpu::Sampler,
    /// Tamanho do logo carregado (0 = nenhum).
    pub ov_size: (u32, u32),
}

fn tex_entry(binding: u32, vis: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: vis,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn buf_entry(binding: u32, vis: wgpu::ShaderStages, ty: wgpu::BufferBindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: vis,
        ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
        count: None,
    }
}

impl Safety {
    pub fn new(device: &wgpu::Device, pre: &wgpu::TextureView, format: wgpu::TextureFormat) -> Self {
        use wgpu::{BufferBindingType as B, ShaderStages as S};
        let bgl = |label: &str, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries })
        };
        let lay_m = bgl("seg-medir-bgl", &[tex_entry(1, S::COMPUTE), buf_entry(2, S::COMPUTE, B::Storage { read_only: false })]);
        let lay_s = bgl(
            "seg-estado-bgl",
            &[buf_entry(0, S::COMPUTE, B::Uniform), buf_entry(2, S::COMPUTE, B::Storage { read_only: true }), buf_entry(3, S::COMPUTE, B::Storage { read_only: false })],
        );
        let lay_a = bgl(
            "seg-aplicar-bgl",
            &[
                buf_entry(0, S::FRAGMENT, B::Uniform),
                tex_entry(1, S::FRAGMENT),
                tex_entry(2, S::FRAGMENT),
                buf_entry(3, S::FRAGMENT, B::Storage { read_only: true }),
                wgpu::BindGroupLayoutEntry { binding: 4, visibility: S::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        );
        let pl = |l: &wgpu::BindGroupLayout| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[l], push_constant_ranges: &[] })
        };
        let module = |label: &str, src: String| device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::ShaderSource::Wgsl(src.into()) });
        let compute = |label: &str, l: &wgpu::BindGroupLayout, m: &wgpu::ShaderModule, entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: Some(&pl(l)),
                module: m,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let measure = compute("seg-medir", &lay_m, &module("seg-medir", measure_source()), "cs_measure");
        let state = compute("seg-estado", &lay_s, &module("seg-estado", state_source()), "cs_state");
        let am = module("seg-aplicar", apply_source());
        let apply = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("seg-aplicar"),
            layout: Some(&pl(&lay_a)),
            vertex: wgpu::VertexState { module: &am, entry_point: Some("vs_main"), buffers: &[], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &am,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let buf = |label: &str, size: u64, usage: wgpu::BufferUsages| {
            device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false })
        };
        // zerado = `init` 0: o primeiro quadro inicializa o estado
        let parts = buf("seg-medidas", PARTS_SIZE, wgpu::BufferUsages::STORAGE);
        let st = buf("seg-estado", ST_SIZE, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
        let su = buf("seg-ajustes", std::mem::size_of::<Su>() as u64, wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST);
        let bg_s = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("seg-estado-bg"),
            layout: &lay_s,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: su.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: parts.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: st.as_entire_binding() },
            ],
        });
        let ov_buf = buf("seg-logo", std::mem::size_of::<Ov>() as u64, wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST);
        let ov_samp = device.create_sampler(&wgpu::SamplerDescriptor { label: Some("logo"), mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let (_ov_t, ov_view) = Self::ov_texture(device, None, 1, 1, &[0, 0, 0, 0]);
        let (bg_m, bg_a) = Self::groups(device, &lay_m, &lay_a, &parts, &st, pre, &ov_buf, &ov_view, &ov_samp);
        Self { measure, state, apply, lay_m, lay_a, parts, st, su, bg_m, bg_s, bg_a, ov_buf, ov_view, ov_tex: None, ov_samp, ov_size: (0, 0) }
    }

    fn ov_texture(device: &wgpu::Device, queue: Option<&wgpu::Queue>, w: u32, h: u32, rgba: &[u8]) -> (wgpu::Texture, wgpu::TextureView) {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("logo"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        if let Some(q) = queue {
            q.write_texture(
                tex.as_image_copy(),
                rgba,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * w), rows_per_image: None },
                wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
        }
        let v = tex.create_view(&Default::default());
        (tex, v)
    }

    /// Atualiza o logo no lugar (mesmo tamanho), sem recriar textura nem
    /// bind group — para a waveform ao vivo na gravação. Devolve false se o
    /// tamanho mudou (aí use `set_overlay`).
    pub fn write_overlay(&self, queue: &wgpu::Queue, w: u32, h: u32, rgba: &[u8]) -> bool {
        match &self.ov_tex {
            Some(t) if self.ov_size == (w, h) && rgba.len() >= (w * h * 4) as usize => {
                queue.write_texture(
                    t.as_image_copy(),
                    rgba,
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * w), rows_per_image: None },
                    wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                );
                true
            }
            _ => false,
        }
    }

    /// Troca o logo (RGBA8, linha 0 = topo). `pre` para refazer o bind group.
    pub fn set_overlay(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, pre: &wgpu::TextureView, w: u32, h: u32, rgba: &[u8]) {
        if w == 0 || h == 0 || rgba.len() < (w * h * 4) as usize {
            return;
        }
        let (t, v) = Self::ov_texture(device, Some(queue), w, h, rgba);
        self.ov_view = v;
        self.ov_tex = Some(t);
        self.ov_size = (w, h);
        self.rebind(device, pre);
    }

    fn groups(
        device: &wgpu::Device,
        lay_m: &wgpu::BindGroupLayout,
        lay_a: &wgpu::BindGroupLayout,
        parts: &wgpu::Buffer,
        st: &wgpu::Buffer,
        pre: &wgpu::TextureView,
        ov_buf: &wgpu::Buffer,
        ov_view: &wgpu::TextureView,
        ov_samp: &wgpu::Sampler,
    ) -> (wgpu::BindGroup, wgpu::BindGroup) {
        let m = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("seg-medir-bg"),
            layout: lay_m,
            entries: &[
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(pre) },
                wgpu::BindGroupEntry { binding: 2, resource: parts.as_entire_binding() },
            ],
        });
        let a = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("seg-aplicar-bg"),
            layout: lay_a,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ov_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(pre) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(ov_view) },
                wgpu::BindGroupEntry { binding: 3, resource: st.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(ov_samp) },
            ],
        });
        (m, a)
    }

    /// A textura `pre` foi recriada (mudança de resolução).
    pub fn rebind(&mut self, device: &wgpu::Device, pre: &wgpu::TextureView) {
        (self.bg_m, self.bg_a) = Self::groups(device, &self.lay_m, &self.lay_a, &self.parts, &self.st, pre, &self.ov_buf, &self.ov_view, &self.ov_samp);
    }

    /// Mede `pre`, decide e escreve em `out`.
    pub fn run(&self, enc: &mut wgpu::CommandEncoder, queue: &wgpu::Queue, out: &wgpu::TextureView, f: &SafetyFrame) {
        let su = Su { t: f.t, limit: f.limit.max(1.0), enabled: f.enabled as u8 as f32, red_guard: f.red_guard as u8 as f32 };
        queue.write_buffer(&self.su, 0, bytemuck::bytes_of(&su));
        let ov = match f.overlay {
            Some([x, y, w, h, a]) if self.ov_size.0 > 0 => Ov { rect: [x, y, w.max(1.0), h.max(1.0)], opacity: a, on: 1.0, pad: [0.0; 2] },
            _ => Ov { rect: [0.0, 0.0, 1.0, 1.0], opacity: 0.0, on: 0.0, pad: [0.0; 2] },
        };
        queue.write_buffer(&self.ov_buf, 0, bytemuck::bytes_of(&ov));
        {
            let mut c = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("seguranca"), timestamp_writes: None });
            c.set_pipeline(&self.measure);
            c.set_bind_group(0, &self.bg_m, &[]);
            c.dispatch_workgroups(16, 9, 1);
            c.set_pipeline(&self.state);
            c.set_bind_group(0, &self.bg_s, &[]);
            c.dispatch_workgroups(1, 1, 1);
        }
        let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("seguranca-aplicar"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: out,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        p.set_pipeline(&self.apply);
        p.set_bind_group(0, &self.bg_a, &[]);
        p.draw(0..3, 0..1);
    }
}
