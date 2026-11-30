// RGB -> NV12 (BT.709, faixa limitada) para a gravação com NVENC.
// fs_y escreve o plano Y (R8, resolução cheia); fs_uv escreve o plano UV
// intercalado (RG8, metade da resolução). Os valores do Pulso já são os que vão
// para a tela (como no WebGL), então entram direto como R'G'B'.

@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var smp: sampler;

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  let x = f32((i << 1u) & 2u);
  let y = f32(i & 2u);
  return vec4f(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_y(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  let size = vec2f(textureDimensions(src_tex));
  let c = textureSampleLevel(src_tex, smp, pos.xy / size, 0.0).rgb;
  let y = 16.0 / 255.0 + dot(c, vec3f(0.2126, 0.7152, 0.0722)) * 219.0 / 255.0;
  return vec4f(y, 0.0, 0.0, 1.0);
}

@fragment
fn fs_uv(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  let size = vec2f(textureDimensions(src_tex));
  // centro do bloco 2×2: com filtro linear, a leitura já é a média dos 4 pixels
  let c = textureSampleLevel(src_tex, smp, (floor(pos.xy) * 2.0 + 1.0) / size, 0.0).rgb;
  let u = 128.0 / 255.0 + dot(c, vec3f(-0.1146, -0.3854, 0.5)) * 224.0 / 255.0;
  let v = 128.0 / 255.0 + dot(c, vec3f(0.5, -0.4542, -0.0458)) * 224.0 / 255.0;
  return vec4f(u, v, 0.0, 1.0);
}
