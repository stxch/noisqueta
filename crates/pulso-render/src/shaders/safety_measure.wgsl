// Estágio 1: mede o quadro numa grade de 128×72 amostras (16×9 grupos de 8×8).
// Cada grupo soma a luminância linear e a fração de vermelho saturado.

@group(0) @binding(1) var pre: texture_2d<f32>;
@group(0) @binding(2) var<storage, read_write> parts: array<vec4f, 144>;

var<workgroup> sh: array<vec2f, 64>;

fn lin(c: vec3f) -> vec3f {
  return select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045));
}

@compute @workgroup_size(8, 8)
fn cs_measure(
  @builtin(global_invocation_id) g: vec3u,
  @builtin(local_invocation_index) li: u32,
  @builtin(workgroup_id) wg: vec3u,
) {
  let dim = textureDimensions(pre);
  let p = vec2u((vec2f(g.xy) + 0.5) / vec2f(f32(GRID_X * 8u), f32(GRID_Y * 8u)) * vec2f(dim));
  let c = lin(clamp(textureLoad(pre, min(p, dim - 1u), 0).rgb, vec3f(0.0), vec3f(1.0)));
  let l = dot(c, vec3f(0.2126, 0.7152, 0.0722));
  let s = c.r + c.g + c.b;
  let red = select(0.0, 1.0, s > 0.05 && c.r / s >= 0.8);
  sh[li] = vec2f(l, red);
  workgroupBarrier();
  var stp = 32u;
  loop {
    if (stp == 0u) { break; }
    if (li < stp) { sh[li] = sh[li] + sh[li + stp]; }
    workgroupBarrier();
    stp = stp >> 1u;
  }
  if (li == 0u) {
    parts[wg.y * GRID_X + wg.x] = vec4f(sh[0] / 64.0, 0.0, 0.0);
  }
}
