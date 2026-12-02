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

/// De onde vem a imagem de uma superfície.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// O quadro final (o mesmo que vai para a gravação).
    Final,
    /// O visual sem logo e sem o limitador da tela (o mapping tem o seu).
    Theme,
    /// Uma câmera pelo nome (o app sobe o quadro com `set_camera`).
    Camera(String),
    Color([f32; 3]),
    /// Grade de calibração.
    Test,
    /// Escada de 8 cinzas (calibrar a exposição da câmera).
    Steps,
    /// Outro tema, desenhado à parte em baixa resolução (`compose` recebe a textura).
    Extra,
}

/// Uma superfície pronta para a GPU.
#[derive(Clone, Debug)]
pub struct SurfaceGpu {
    /// Cantos (sup-esq, sup-dir, inf-dir, inf-esq) em 0..1 da saída, origem no topo.
    pub quad: [[f32; 2]; 4],
    pub opacity: f32,
    pub mask: bool,
    /// Modo edição: grade, contorno e cantos; `selected` destaca.
    pub edit: bool,
    pub selected: bool,
    pub source: Source,
    /// Recorte da fonte (x, y, largura, altura em 0..1).
    pub crop: [f32; 4],
}

const STRIDE: u64 = 256;

pub const SHADER: &str = r#"
struct S {
  c01: vec4f,       // canto 0 (xy), canto 1 (zw), em 0..1 da saída
  c23: vec4f,       // canto 2, canto 3
  h0: vec4f, h1: vec4f, h2: vec4f,   // homografia inversa (saída -> 0..1 da superfície)
  misc: vec4f,      // res.x, res.y, opacidade, modo (0 imagem, 1 máscara, 2 cor, 3 teste, 4 imagem NV12, 5 escada de cinza)
  ed: vec4f,        // edição, selecionada, tamanho da imagem NV12 (w, h)
  crop: vec4f,      // recorte da fonte: x, y, largura, altura
  col: vec4f,       // cor da fonte "cor"
};
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;

// câmera em NV12 (R8: Y em cima, UV intercalado embaixo), BT.601 faixa limitada
fn nv12(uv: vec2f) -> vec3f {
  let w = i32(s.ed.z);
  let h = i32(s.ed.w);
  let pp = clamp(uv, vec2f(0.0), vec2f(0.9999)) * vec2f(f32(w), f32(h));
  let ip = vec2i(pp);
  let y = textureLoad(src, ip, 0).r;
  let c = vec2i(ip.x / 2 * 2, h + ip.y / 2);
  let cb = textureLoad(src, c, 0).r - 0.5;
  let cr = textureLoad(src, c + vec2i(1, 0), 0).r - 0.5;
  let yl = (y - 0.0627) * 1.164;
  return clamp(vec3f(yl + 1.596 * cr, yl - 0.392 * cb - 0.813 * cr, yl + 2.017 * cb), vec3f(0.0), vec3f(1.0));
}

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
  let suv = s.crop.xy + uv * s.crop.zw;
  var col: vec3f;
  let mode = s.misc.w;
  if (mode > 4.5) {
    // escada de 8 cinzas, do preto ao branco, com o número de degraus visível
    col = vec3f(floor(suv.x * 8.0) / 7.0);
  } else if (mode > 3.5) {
    col = nv12(suv);
  } else if (mode > 2.5) {
    // grade de calibração: quadriculado, cruz no centro e bordas
    let c = floor(suv * 8.0);
    let chk = f32((i32(c.x) + i32(c.y)) % 2 == 0);
    let line = 1.0 - smoothstep(0.0, 0.006, min(abs(suv.x - 0.5), abs(suv.y - 0.5)));
    col = mix(vec3f(0.12 + 0.2 * chk), vec3f(1.0), line);
  } else if (mode > 1.5) {
    col = s.col.rgb;
  } else {
    col = textureSampleLevel(src, smp, suv, 0.0).rgb;
  }
  col *= s.misc.z;
  if (mode > 0.5 && mode < 1.5) { col = vec3f(0.0); }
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
    if (mode > 0.5 && mode < 1.5) { col = mix(vec3f(0.08), tint, max(border, dot_)); }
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
    /// Câmeras usadas por superfícies, pelo nome: textura, tamanho, NV12?, último quadro subido.
    cams: std::collections::HashMap<String, CamTex>,
}

struct CamTex {
    tex: wgpu::Texture,
    view: wgpu::TextureView,
    w: u32,
    h: u32,
    nv12: bool,
    frame: u64,
}

impl Mapper {
    pub fn new(r: &Renderer, w: u32, h: u32, out_format: wgpu::TextureFormat) -> Self {
        let dev = &r.device;
        let module = dev.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("mapping"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let bgl = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mapping"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: wgpu::BufferSize::new(144) }, count: None },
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
        Self { pipe, bgl, ubuf, cap, pre, safety, size: (w, h), out_format, cams: Default::default() }
    }

    /// Sobe o quadro de uma câmera usada por alguma superfície (só quando
    /// `frame` mudou). Cada câmera já foi decodificada uma vez pelo app; aqui
    /// é só o envio para a placa de vídeo.
    pub fn set_camera(&mut self, r: &Renderer, name: &str, w: u32, h: u32, nv12: bool, frame: u64, data: &[u8]) {
        let th = if nv12 { h * 3 / 2 } else { h };
        let need = if nv12 { (w * th) as usize } else { (w * h * 4) as usize };
        if w == 0 || h == 0 || data.len() < need {
            return;
        }
        let fresh = match self.cams.get(name) {
            Some(c) => c.w != w || c.h != h || c.nv12 != nv12,
            None => true,
        };
        if fresh {
            let tex = r.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("mapping-camera"),
                size: wgpu::Extent3d { width: w, height: th, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: if nv12 { wgpu::TextureFormat::R8Unorm } else { FORMAT },
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = tex.create_view(&Default::default());
            self.cams.insert(name.to_string(), CamTex { tex, view, w, h, nv12, frame: u64::MAX });
        }
        let c = self.cams.get_mut(name).unwrap();
        if c.frame == frame {
            return;
        }
        c.frame = frame;
        r.queue.write_texture(
            c.tex.as_image_copy(),
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(if nv12 { w } else { 4 * w }), rows_per_image: None },
            wgpu::Extent3d { width: w, height: th, depth_or_array_layers: 1 },
        );
    }

    /// Esquece câmeras que nenhuma superfície usa mais (libera a textura).
    pub fn keep_cameras(&mut self, used: &[String]) {
        self.cams.retain(|k, _| used.iter().any(|u| u == k));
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
    pub fn compose(&mut self, r: &Renderer, enc: &mut wgpu::CommandEncoder, out: &wgpu::TextureView, out_format: wgpu::TextureFormat, size: (u32, u32), surfaces: &[SurfaceGpu], t: f32, safe: bool, extra: Option<&wgpu::TextureView>) {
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
        // fonte de cada superfície: textura (e modo); câmera sem quadro cai no final
        let mut kinds: Vec<(f32, Option<&String>, [f32; 2])> = Vec::with_capacity(surfaces.len());
        for (i, s) in surfaces.iter().enumerate() {
            let (mode, cam, wh, color) = match &s.source {
                _ if s.mask => (1.0, None, [0.0; 2], [0.0; 3]),
                Source::Final => (0.0, None, [0.0; 2], [0.0; 3]),
                Source::Theme => (0.0, None, [0.0; 2], [0.0; 3]),
                Source::Camera(n) => match self.cams.get(n) {
                    Some(c) => (if c.nv12 { 4.0 } else { 0.0 }, Some(n), [c.w as f32, c.h as f32], [0.0; 3]),
                    None => (0.0, None, [0.0; 2], [0.0; 3]),
                },
                Source::Color(c) => (2.0, None, [0.0; 2], *c),
                Source::Test => (3.0, None, [0.0; 2], [0.0; 3]),
                Source::Steps => (5.0, None, [0.0; 2], [0.0; 3]),
                Source::Extra => (0.0, None, [0.0; 2], [0.0; 3]),
            };
            kinds.push((mode, cam, wh));
            let h = square_to_quad_inv(s.quad);
            let q = s.quad;
            let cr = s.crop;
            let data: [f32; 36] = [
                q[0][0], q[0][1], q[1][0], q[1][1], q[2][0], q[2][1], q[3][0], q[3][1],
                h[0][0], h[0][1], h[0][2], 0.0, h[1][0], h[1][1], h[1][2], 0.0, h[2][0], h[2][1], h[2][2], 0.0,
                size.0 as f32, size.1 as f32, s.opacity.clamp(0.0, 1.0), mode,
                if s.edit { 1.0 } else { 0.0 }, if s.selected { 1.0 } else { 0.0 }, wh[0], wh[1],
                cr[0], cr[1], cr[2].max(0.01), cr[3].max(0.01),
                color[0], color[1], color[2], 1.0,
            ];
            r.queue.write_buffer(&self.ubuf, i as u64 * STRIDE, bytemuck::cast_slice(&data));
        }
        let ub = wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.ubuf, offset: 0, size: wgpu::BufferSize::new(144) });
        let mk = |view: &wgpu::TextureView| {
            dev.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("mapping"),
                layout: &self.bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: ub.clone() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&r.sampler) },
                ],
            })
        };
        let bg_final = mk(&r.final_.view);
        let bg_theme = surfaces.iter().any(|s| s.source == Source::Theme && !s.mask).then(|| mk(r.theme_view()));
        let bg_extra = extra.filter(|_| surfaces.iter().any(|s| s.source == Source::Extra && !s.mask)).map(&mk);
        let mut bg_cams: std::collections::HashMap<&String, wgpu::BindGroup> = Default::default();
        for (_, cam, _) in &kinds {
            if let Some(n) = cam {
                if !bg_cams.contains_key(n) {
                    bg_cams.insert(n, mk(&self.cams[*n].view));
                }
            }
        }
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
                        let bg = match (&kinds[i].1, &s.source) {
                            (Some(n), _) => &bg_cams[n],
                            (None, Source::Theme) if !s.mask => bg_theme.as_ref().unwrap_or(&bg_final),
                            (None, Source::Extra) if !s.mask => bg_extra.as_ref().unwrap_or(&bg_final),
                            _ => &bg_final,
                        };
                        p.set_bind_group(0, bg, &[(i as u64 * STRIDE) as u32]);
                        p.draw(0..6, 0..1);
                    }
                }
            }
        }
        self.safety.run(enc, &r.queue, out, &SafetyFrame { t, limit: if safe { 2.0 } else { 3.0 }, enabled: true, red_guard: true, overlay: None });
    }
}
