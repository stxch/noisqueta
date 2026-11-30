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
}

impl Default for SafetyFrame {
    fn default() -> Self {
        Self { t: 0.0, limit: 3.0, enabled: true, red_guard: true }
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
        let lay_a = bgl("seg-aplicar-bgl", &[tex_entry(1, S::FRAGMENT), buf_entry(3, S::FRAGMENT, B::Storage { read_only: true })]);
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
        let (bg_m, bg_a) = Self::groups(device, &lay_m, &lay_a, &parts, &st, pre);
        Self { measure, state, apply, lay_m, lay_a, parts, st, su, bg_m, bg_s, bg_a }
    }

    fn groups(
        device: &wgpu::Device,
        lay_m: &wgpu::BindGroupLayout,
        lay_a: &wgpu::BindGroupLayout,
        parts: &wgpu::Buffer,
        st: &wgpu::Buffer,
        pre: &wgpu::TextureView,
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
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(pre) },
                wgpu::BindGroupEntry { binding: 3, resource: st.as_entire_binding() },
            ],
        });
        (m, a)
    }

    /// A textura `pre` foi recriada (mudança de resolução).
    pub fn rebind(&mut self, device: &wgpu::Device, pre: &wgpu::TextureView) {
        (self.bg_m, self.bg_a) = Self::groups(device, &self.lay_m, &self.lay_a, &self.parts, &self.st, pre);
    }

    /// Mede `pre`, decide e escreve em `out`.
    pub fn run(&self, enc: &mut wgpu::CommandEncoder, queue: &wgpu::Queue, out: &wgpu::TextureView, f: &SafetyFrame) {
        let su = Su { t: f.t, limit: f.limit.max(1.0), enabled: f.enabled as u8 as f32, red_guard: f.red_guard as u8 as f32 };
        queue.write_buffer(&self.su, 0, bytemuck::bytes_of(&su));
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
