// Estágio 3: aplica o ganho e a dessaturação ao quadro, põe o logo por cima
// (overlay do DJ ou o escudo) e escreve o `final`.

struct Ov { rect: vec4f, opacity: f32, on: f32, pad0: f32, pad1: f32 };

@group(0) @binding(0) var<uniform> ov: Ov;
@group(0) @binding(1) var pre: texture_2d<f32>;
@group(0) @binding(2) var ovt: texture_2d<f32>;
@group(0) @binding(3) var<storage, read> st: St;
@group(0) @binding(4) var ovs: sampler;

@fragment
fn fs_main(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  var c = textureLoad(pre, vec2i(pos.xy), 0).rgb * st.k;
  if (st.desat > 0.0) {
    let s = c.r + c.g + c.b;
    let red = smoothstep(0.5, 0.7, c.r / max(s, 1e-4)) * step(0.05, s);
    c = mix(c, vec3f(lum(c)), st.desat * red);
  }
  // logo: retângulo em pixels (origem no topo), alfa do PNG × opacidade
  if (ov.on > 0.5) {
    let q = (pos.xy - ov.rect.xy) / ov.rect.zw;
    if (all(q >= vec2f(0.0)) && all(q <= vec2f(1.0))) {
      let o = textureSampleLevel(ovt, ovs, q, 0.0);
      c = mix(c, o.rgb, o.a * ov.opacity);
    }
  }
  return vec4f(c, 1.0);
}
