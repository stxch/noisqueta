// Estágio 3: aplica o ganho e a dessaturação ao quadro e escreve o `final`.

@group(0) @binding(1) var pre: texture_2d<f32>;
@group(0) @binding(3) var<storage, read> st: St;

@fragment
fn fs_main(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  var c = textureLoad(pre, vec2i(pos.xy), 0).rgb * st.k;
  if (st.desat > 0.0) {
    let s = c.r + c.g + c.b;
    let red = smoothstep(0.5, 0.7, c.r / max(s, 1e-4)) * step(0.05, s);
    c = mix(c, vec3f(lum(c)), st.desat * red);
  }
  return vec4f(c, 1.0);
}
