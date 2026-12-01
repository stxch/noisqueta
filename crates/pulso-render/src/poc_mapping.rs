//! PROVA DE CONCEITO (Room Mapping, Fase 0): mede o custo de projetar o
//! quadro final em N superfícies com perspectiva (corner pin) + uma segunda
//! instância do limitador de flash na imagem projetada. Não é usada pelo app:
//! só pelo `pulso --poc-mapping`. Cada superfície é desenhada como um passe de
//! tela cheia que descarta fora do quadrilátero — pior caso (limite superior
//! do custo); a versão real desenharia só os 2 triângulos de cada superfície.

use crate::{safety, Renderer, SafetyFrame, FORMAT};

const SHADER: &str = r#"
struct S { hinv0: vec4f, hinv1: vec4f, hinv2: vec4f, misc: vec4f };
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  let x = f32((i << 1u) & 2u);
  let y = f32(i & 2u);
  return vec4f(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  // ponto da saída (0..1) -> ponto da fonte pela homografia inversa
  let p = vec3f(pos.xy / s.misc.xy, 1.0);
  let q = vec3f(dot(s.hinv0.xyz, p), dot(s.hinv1.xyz, p), dot(s.hinv2.xyz, p));
  let uv = q.xy / q.z;
  if (any(uv < vec2f(0.0)) || any(uv > vec2f(1.0))) { discard; }
  return vec4f(textureSampleLevel(src, smp, uv, 0.0).rgb * s.misc.z, 1.0);
}
"#;

/// Homografia do quadrado unitário para o quadrilátero `q` (cantos em ordem
/// sup-esq, sup-dir, inf-dir, inf-esq), devolvida já invertida (saída -> fonte).
pub fn square_to_quad_inv(q: [[f32; 2]; 4]) -> [[f32; 3]; 3] {
    let [(x0, y0), (x1, y1), (x2, y2), (x3, y3)] = q.map(|p| (p[0] as f64, p[1] as f64));
    let (dx1, dy1, dx2, dy2) = (x1 - x2, y1 - y2, x3 - x2, y3 - y2);
    let (sx, sy) = (x0 - x1 + x2 - x3, y0 - y1 + y2 - y3);
    let den = dx1 * dy2 - dx2 * dy1;
    let g = (sx * dy2 - dx2 * sy) / den;
    let h = (dx1 * sy - sx * dy1) / den;
    let m = [[x1 - x0 + g * x1, x3 - x0 + h * x3, x0], [y1 - y0 + g * y1, y3 - y0 + h * y3, y0], [g, h, 1.0]];
    // inversa 3x3
    let d = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    let c = |r1: usize, c1: usize, r2: usize, c2: usize| m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1];
    let inv = [
        [c(1, 1, 2, 2) / d, -c(0, 1, 2, 2) / d, c(0, 1, 1, 2) / d],
        [-c(1, 0, 2, 2) / d, c(0, 0, 2, 2) / d, -c(0, 0, 1, 2) / d],
        [c(1, 0, 2, 1) / d, -c(0, 0, 2, 1) / d, c(0, 0, 1, 1) / d],
    ];
    inv.map(|r| r.map(|v| v as f32))
}

/// Mede `n` quadros de render normal e `n` quadros de render + mapping
/// (`surfaces` superfícies + limitador). Devolve (ms sem, ms com).
pub fn bench(r: &mut Renderer, frame: &crate::Frame, surfaces: usize, n: u32) -> anyhow::Result<(f32, f32)> {
    let (w, h) = (r.w, r.h);
    let dev = r.device.clone();
    let module = dev.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("poc-map"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
    let bgl = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[
            wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
            wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
            wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
        ],
    });
    let layout = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[&bgl], push_constant_ranges: &[] });
    let blend = wgpu::BlendState::ALPHA_BLENDING;
    let pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("poc-map"),
        layout: Some(&layout),
        vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), buffers: &[], compilation_options: Default::default() },
        fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs"), targets: &[Some(wgpu::ColorTargetState { format: FORMAT, blend: Some(blend), write_mask: wgpu::ColorWrites::ALL })], compilation_options: Default::default() }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview: None,
        cache: None,
    });
    let tex = |label| {
        let t = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let v = t.create_view(&Default::default());
        (t, v)
    };
    let (_pt, proj_pre) = tex("proj-pre");
    let (_ft, proj_final) = tex("proj-final");
    let safety2 = safety::Safety::new(&dev, &proj_pre, FORMAT);
    // superfícies em leque pela tela (quadro, porta, cama...)
    let mut groups = Vec::new();
    for i in 0..surfaces {
        let f = i as f32 / surfaces.max(1) as f32;
        let x = 0.05 + f * 0.9 / 1.0 * 0.8;
        let quad = [[x, 0.1], [x + 0.25, 0.15], [x + 0.22, 0.8], [x + 0.02, 0.75]];
        let hi = square_to_quad_inv(quad);
        let data: [f32; 16] = [hi[0][0], hi[0][1], hi[0][2], 0.0, hi[1][0], hi[1][1], hi[1][2], 0.0, hi[2][0], hi[2][1], hi[2][2], 0.0, w as f32, h as f32, 1.0, 0.0];
        let buf = dev.create_buffer(&wgpu::BufferDescriptor { label: None, size: 64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        r.queue.write_buffer(&buf, 0, bytemuck::cast_slice(&data));
        let bg = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&r.final_.view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&r.sampler) },
            ],
        });
        groups.push((buf, bg));
    }
    let run = |r: &mut Renderer, mapping: bool| -> anyhow::Result<f32> {
        let one = |r: &mut Renderer| {
            let mut enc = r.device.create_command_encoder(&Default::default());
            r.render(&mut enc, frame);
            if mapping {
                {
                    let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("poc-map"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &proj_pre, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    });
                    p.set_pipeline(&pipe);
                    for (_, bg) in &groups {
                        p.set_bind_group(0, bg, &[]);
                        p.draw(0..3, 0..1);
                    }
                }
                safety2.run(&mut enc, &r.queue, &proj_final, &SafetyFrame { t: 0.0, limit: 3.0, enabled: true, red_guard: true, overlay: None });
            }
            r.queue.submit([enc.finish()]);
        };
        for _ in 0..30 {
            one(r);
        }
        let _ = r.read_final()?;
        let mut best = f32::MAX;
        for _ in 0..3 {
            let t0 = std::time::Instant::now();
            for _ in 0..n {
                one(r);
            }
            let _ = r.read_final()?;
            best = best.min(t0.elapsed().as_secs_f32() * 1000.0 / n as f32);
        }
        Ok(best)
    };
    let off = run(r, false)?;
    let on = run(r, true)?;
    Ok((off, on))
}

#[cfg(test)]
mod tests {
    use super::square_to_quad_inv;

    #[test]
    fn homografia_leva_os_cantos_certos() {
        let q = [[0.1, 0.2], [0.7, 0.1], [0.8, 0.9], [0.2, 0.7]];
        let hi = square_to_quad_inv(q);
        for (k, uv) in [[0.0f32, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]].iter().enumerate() {
            let p = [q[k][0], q[k][1], 1.0];
            let r: Vec<f32> = (0..3).map(|i| hi[i][0] * p[0] + hi[i][1] * p[1] + hi[i][2] * p[2]).collect();
            let (u, v) = (r[0] / r[2], r[1] / r[2]);
            assert!((u - uv[0]).abs() < 1e-3 && (v - uv[1]).abs() < 1e-3, "canto {k}: {u},{v}");
        }
    }
}
