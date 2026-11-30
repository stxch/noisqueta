// Uniforms e funções dos shaders de tema (HEAD + SRC do index.html).
// Cada tema define proc_(p) e theme(uv, p) -> vec3f.

struct U {
  res: vec2f, texres: vec2f,
  mir: f32, has: f32, t: f32, b: f32,
  m: f32, h: f32, beat: f32, sn: f32,
  sc: f32, bc: f32, hue: f32, rot: f32,
  zoom: f32, warp: f32, rgb: f32, glitch: f32,
  solar: f32, mix: f32, trail: f32, kal: f32,
  cb: vec4f, cm: vec4f, ch: vec4f,
  // tensão, segundos desde o drop, segundos desde o corte de câmera, relógio
  ext: vec4f,
  // data (ano, mês, dia) e índice da câmera
  ext2: vec4f,
};

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var fb: texture_2d<f32>;
@group(0) @binding(3) var smp: sampler;

// lê o quadro anterior em coordenadas do GL (y para cima)
fn tfb(uv: vec2f) -> vec3f { return textureSampleLevel(fb, smp, vec2f(uv.x, 1.0 - uv.y), 0.0).rgb; }

fn kal(p_in: vec2f) -> vec2f {
  var p = p_in;
  if (u.kal > 1.5) {
    var a = atan2(p.y, p.x);
    let r = length(p);
    let s = TAU / u.kal;
    a = gmod(a, s);
    a = abs(a - s * 0.5);
    p = vec2f(cos(a), sin(a)) * r;
  }
  return p;
}

fn fbk(uv: vec2f, z: f32, r: f32) -> vec3f {
  var f = uv - 0.5;
  f *= z;
  f = rot(r) * f;
  return tfb(f + 0.5);
}

fn src(p: vec2f) -> vec3f {
  if (u.has < 0.5) { return proc_(p); }
  let ra = u.res.x / u.res.y;
  let ta = u.texres.x / max(u.texres.y, 1.0);
  var uv = select(vec2f(p.x / ta, p.y), vec2f(p.x / ra, p.y * ta / ra), ra > ta);
  if (u.mir > 0.5) { uv.x = -uv.x; }
  uv = mir(uv + 0.5);
  uv.y = 1.0 - uv.y;
  return textureSampleLevel(tex, smp, uv, 0.0).rgb;
}

@fragment
fn fs_main(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  FC = vec2f(pos.x, u.res.y - pos.y);
  let uv = FC / u.res;
  var p = uv - 0.5;
  p.x *= u.res.x / u.res.y;
  let col = theme(uv, p);
  return vec4f(clamp(col, vec3f(0.0), vec3f(1.0)), 1.0);
}
