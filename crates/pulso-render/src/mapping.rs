//! Room Mapping (MVP): projeta o quadro final em superfícies do quarto com
//! perspectiva (corner pin), máscaras pretas por cima e um limitador de flash
//! próprio na imagem projetada.
//!
//! Isolamento: o `Mapper` só existe com o mapping ligado (o app guarda um
//! `Option<Mapper>`). Ele lê o `final_` do `Renderer` (o mesmo quadro que já
//! foi para a gravação) e escreve só na janela do projetor, depois da captura
//! da gravação — o warp nunca entra no arquivo gravado e não há ciclo
//! vídeo → mapping → vídeo. Cada superfície desenha só a sua área (2 triângulos).

use crate::{safety, Renderer, SafetyFrame, FORMAT};

/// Uma superfície pronta para a GPU.
#[derive(Clone, Copy, Debug)]
pub struct SurfaceGpu {
    /// Cantos (sup-esq, sup-dir, inf-dir, inf-esq) em 0..1 da saída, origem no topo.
    pub quad: [[f32; 2]; 4],
    pub opacity: f32,
    pub mask: bool,
    /// Modo edição: grade, contorno e cantos; `selected` destaca.
    pub edit: bool,
    pub selected: bool,
}

const STRIDE: u64 = 256;

pub const SHADER: &str = r#"
struct S {
  c01: vec4f,       // canto 0 (xy), canto 1 (zw), em 0..1 da saída
  c23: vec4f,       // canto 2, canto 3
  h0: vec4f, h1: vec4f, h2: vec4f,   // homografia inversa (saída -> 0..1 da superfície)
  misc: vec4f,      // res.x, res.y, opacidade, modo (0 imagem, 1 máscara)
  ed: vec4f,        // edição, selecionada, -, -
};
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  // dois triângulos: 0-1-2 e 0-2-3
  var idx = array<u32, 6>(0u, 1u, 2u, 0u, 2u, 3u);
  let k = idx[i];
  var c: vec2f;
  if (k == 0u) { c = s.c01.xy; } else if (k == 1u) { c = s.c01.zw; } else if (k == 2u) { c = s.c23.xy; } else { c = s.c23.zw; }
  return vec4f(c.x * 2.0 - 1.0, 1.0 - c.y * 2.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  let p = vec3f(pos.xy / s.misc.xy, 1.0);
  let q = vec3f(dot(s.h0.xyz, p), dot(s.h1.xyz, p), dot(s.h2.xyz, p));
  let uv = clamp(q.xy / q.z, vec2f(0.0), vec2f(1.0));
  var col = textureSampleLevel(src, smp, uv, 0.0).rgb * s.misc.z;
  if (s.misc.w > 0.5) { col = vec3f(0.0); }
  if (s.ed.x > 0.5) {
    // edição: grade de 8×8, contorno e cantos (lilás; amarelo na selecionada)
    let tint = select(vec3f(0.79, 0.64, 0.88), vec3f(1.0, 0.76, 0.12), s.ed.y > 0.5);
    let g = abs(fract(uv * 8.0 + 0.5) - 0.5);
    let px = fwidth(uv) * 1.5;
    let grid = 1.0 - smoothstep(0.0, max(px.x, px.y) * 8.0, min(g.x, g.y));
    let border = 1.0 - smoothstep(0.0, max(px.x, px.y) * 3.0, min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y)));
    var dot_ = 0.0;
    for (var k = 0; k < 4; k++) {
      let cc = vec2f(f32(k == 1 || k == 2), f32(k >= 2));
      dot_ = max(dot_, 1.0 - smoothstep(0.035, 0.045, length(uv - cc)));
    }
    col = mix(col * 0.6, tint, max(max(grid * 0.35, border), dot_));
    if (s.misc.w > 0.5) { col = mix(vec3f(0.08), tint, max(border, dot_)); }
  }
  return vec4f(col, 1.0);
}
"#;

/// Homografia do quadrado unitário para o quadrilátero `q` (sup-esq,
/// sup-dir, inf-dir, inf-esq), já invertida (saída → 0..1 da superfície).
pub fn square_to_quad_inv(q: [[f32; 2]; 4]) -> [[f32; 3]; 3] {
    let [(x0, y0), (x1, y1), (x2, y2), (x3, y3)] = q.map(|p| (p[0] as f64, p[1] as f64));
    let (dx1, dy1, dx2, dy2) = (x1 - x2, y1 - y2, x3 - x2, y3 - y2);
    let (sx, sy) = (x0 - x1 + x2 - x3, y0 - y1 + y2 - y3);
    let den = dx1 * dy2 - dx2 * dy1;
    let (g, h) = if den.abs() < 1e-12 { (0.0, 0.0) } else { ((sx * dy2 - dx2 * sy) / den, (dx1 * sy - sx * dy1) / den) };
    let m = [[x1 - x0 + g * x1, x3 - x0 + h * x3, x0], [y1 - y0 + g * y1, y3 - y0 + h * y3, y0], [g, h, 1.0]];
    let d = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    if d.abs() < 1e-12 {
        return [[0.0; 3]; 3];
    }
    let c = |r1: usize, c1: usize, r2: usize, c2: usize| m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1];
    let inv = [
        [c(1, 1, 2, 2) / d, -c(0, 1, 2, 2) / d, c(0, 1, 1, 2) / d],
        [-c(1, 0, 2, 2) / d, c(0, 0, 2, 2) / d, -c(0, 0, 1, 2) / d],
        [c(1, 0, 2, 1) / d, -c(0, 0, 2, 1) / d, c(0, 0, 1, 1) / d],
    ];
    inv.map(|r| r.map(|v| v as f32))
}

pub struct Mapper {
    pipe: wgpu::RenderPipeline,
    bgl: wgpu::BindGroupLayout,
    ubuf: wgpu::Buffer,
    cap: u64,
    pre: (wgpu::Texture, wgpu::TextureView),
    safety: safety::Safety,
    size: (u32, u32),
    out_format: wgpu::TextureFormat,
}

impl Mapper {
    pub fn new(r: &Renderer, w: u32, h: u32, out_format: wgpu::TextureFormat) -> Self {
        let dev = &r.device;
        let module = dev.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("mapping"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let bgl = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mapping"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: wgpu::BufferSize::new(112) }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let layout = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[&bgl], push_constant_ranges: &[] });
        let pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("mapping"),
            layout: Some(&layout),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), buffers: &[], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs"), targets: &[Some(wgpu::ColorTargetState { format: FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })], compilation_options: Default::default() }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let cap = 8;
        let ubuf = Self::buf(dev, cap);
        let pre = Self::target(dev, w, h);
        let safety = safety::Safety::new(dev, &pre.1, out_format);
        Self { pipe, bgl, ubuf, cap, pre, safety, size: (w, h), out_format }
    }

    fn buf(dev: &wgpu::Device, n: u64) -> wgpu::Buffer {
        dev.create_buffer(&wgpu::BufferDescriptor { label: Some("mapping-u"), size: STRIDE * n, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
    }

    fn target(dev: &wgpu::Device, w: u32, h: u32) -> (wgpu::Texture, wgpu::TextureView) {
        let t = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("mapping-pre"),
            size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let v = t.create_view(&Default::default());
        (t, v)
    }

    /// Desenha as superfícies e escreve em `out` (a janela do projetor),
    /// passando pelo limitador de flash da projeção.
    pub fn compose(&mut self, r: &Renderer, enc: &mut wgpu::CommandEncoder, out: &wgpu::TextureView, out_format: wgpu::TextureFormat, size: (u32, u32), surfaces: &[SurfaceGpu], t: f32, safe: bool) {
        let dev = &r.device;
        if size != self.size || out_format != self.out_format {
            self.pre = Self::target(dev, size.0, size.1);
            self.safety = safety::Safety::new(dev, &self.pre.1, out_format);
            self.size = size;
            self.out_format = out_format;
        }
        if surfaces.len() as u64 > self.cap {
            self.cap = (surfaces.len() as u64).next_power_of_two();
            self.ubuf = Self::buf(dev, self.cap);
        }
        for (i, s) in surfaces.iter().enumerate() {
            let h = square_to_quad_inv(s.quad);
            let q = s.quad;
            let data: [f32; 28] = [
                q[0][0], q[0][1], q[1][0], q[1][1], q[2][0], q[2][1], q[3][0], q[3][1],
                h[0][0], h[0][1], h[0][2], 0.0, h[1][0], h[1][1], h[1][2], 0.0, h[2][0], h[2][1], h[2][2], 0.0,
                size.0 as f32, size.1 as f32, s.opacity.clamp(0.0, 1.0), if s.mask { 1.0 } else { 0.0 },
                if s.edit { 1.0 } else { 0.0 }, if s.selected { 1.0 } else { 0.0 }, 0.0, 0.0,
            ];
            r.queue.write_buffer(&self.ubuf, i as u64 * STRIDE, bytemuck::cast_slice(&data));
        }
        let bg = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mapping"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.ubuf, offset: 0, size: wgpu::BufferSize::new(112) }) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&r.final_.view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&r.sampler) },
            ],
        });
        {
            let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("mapping"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &self.pre.1, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            p.set_pipeline(&self.pipe);
            // imagens primeiro, máscaras por cima
            for pass_mask in [false, true] {
                for (i, s) in surfaces.iter().enumerate() {
                    if s.mask == pass_mask {
                        p.set_bind_group(0, &bg, &[(i as u64 * STRIDE) as u32]);
                        p.draw(0..6, 0..1);
                    }
                }
            }
        }
        self.safety.run(enc, &r.queue, out, &SafetyFrame { t, limit: if safe { 2.0 } else { 3.0 }, enabled: true, red_guard: true, overlay: None });
    }
}
