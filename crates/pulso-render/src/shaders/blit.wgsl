// Copia o quadro final para uma janela/preview, escalando com filtro linear.
// Mesma orientação (linha 0 = topo) dos dois lados: sem inversão.

@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var smp: sampler;

struct VOut { @builtin(position) pos: vec4f, @location(0) uv: vec2f };

@vertex
fn vs_blit(@builtin(vertex_index) i: u32) -> VOut {
  let x = f32((i << 1u) & 2u);
  let y = f32(i & 2u);
  var o: VOut;
  o.pos = vec4f(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
  o.uv = vec2f(x, y);
  return o;
}

@fragment
fn fs_blit(i: VOut) -> @location(0) vec4f {
  return vec4f(textureSampleLevel(src_tex, smp, i.uv, 0.0).rgb, 1.0);
}
