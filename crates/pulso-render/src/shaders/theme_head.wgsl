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
  // lente da câmera (tipo, intensidade), dinamismo dos cortes, livre
  lens: vec4f,
  // visão (tema Spectral): ver ThemeUniforms::vis
  vis: array<vec4f, 128>,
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

// Lente por câmera e movimento de câmera entre cortes. Tipo 0 e dinamismo 0
// deixam a imagem como antes (temas do web continuam idênticos).
fn lens_p(p_in: vec2f) -> vec3f {
  var p = p_in;
  var shade = 1.0;
  let a = clamp(u.lens.y, 0.0, 1.0);
  let dyn_ = clamp(u.lens.z, 0.0, 1.0);
  if (dyn_ > 0.0) {
    // corte com impulso: entra 14% mais perto e assenta em ~0,4 s,
    // depois aproxima devagar e deriva de lado até o próximo corte
    let tc = u.ext.z;
    let punch = 0.14 * exp(-tc * 7.0);
    let drift = min(tc, 20.0) * 0.006;
    let seed = u.ext2.w * 1.7;
    p = p * (1.0 - (punch + drift) * dyn_) + vec2f(sin(seed), cos(seed * 1.3)) * drift * 0.6 * dyn_;
  }
  let r = length(p);
  if (u.lens.x > 0.5 && u.lens.x < 1.5) {
    // olho de peixe ajustável: barril de leve (a pequeno) a forte
    p = p * (1.0 + a * 2.2 * r * r) / (1.0 + a * 0.45);
  } else if (u.lens.x > 1.5 && u.lens.x < 2.5) {
    // câmera 360 ("planetinha"): o chão da imagem vira o centro e o topo dá
    // a volta na borda; ângulo espelhado para não ter costura
    let ang = atan2(p.x, -p.y);
    let ra = u.res.x / u.res.y;
    let planet = vec2f((abs(ang) / (TAU * 0.5) - 0.5) * ra * 0.98, -0.5 + clamp(r * 1.35, 0.0, 1.0));
    p = mix(p, planet, a);
  } else if (u.lens.x > 3.5) {
    // 0.5x (ultra grande-angular de celular): o centro fica menor e as bordas
    // esticam, como a lente 0.5x; o canto continua no canto (não sai da imagem)
    let ra = u.res.x / u.res.y;
    let r0 = 0.5 * sqrt(ra * ra + 1.0);
    let k = a * 0.42 / (r0 * r0);
    p = p * (1.0 - k * r * r) / (1.0 - k * r0 * r0);
    shade = 1.0 - a * 0.22 * smoothstep(0.5, 1.0, r / r0);
  } else if (u.lens.x > 2.5) {
    // espelho convexo de ônibus: dentro do círculo cabe mais cena (bordas
    // comprimidas), aro escuro; fora, a imagem normal mais apagada
    let R = 0.47;
    let k = r / R;
    if (r < R) {
      p = p * (1.0 + a * 2.4 * k * k) / (1.0 + a * 0.25);
      shade = 1.0 + 0.12 * a * (1.0 - k);
    } else {
      shade = mix(1.0, 0.35, a);
    }
    shade *= 1.0 - a * 0.9 * exp(-abs(r - R) * 90.0);
  }
  return vec3f(p, shade);
}

// NV12 na textura R8: Y nas linhas 0..h, UV intercalado nas h..1,5h.
// Y com filtro bilinear feito à mão (textureLoad), UV no ponto mais perto.
fn nv12_at(uv: vec2f) -> vec3f {
  let w = i32(u.texres.x);
  let h = i32(u.texres.y);
  let f = clamp(uv, vec2f(0.0), vec2f(0.99999)) * u.texres - 0.5;
  let i = vec2i(floor(f));
  let t = fract(f);
  let a = vec2i(clamp(i.x, 0, w - 1), clamp(i.y, 0, h - 1));
  let b = vec2i(clamp(i.x + 1, 0, w - 1), clamp(i.y + 1, 0, h - 1));
  let y00 = textureLoad(tex, vec2i(a.x, a.y), 0).r;
  let y10 = textureLoad(tex, vec2i(b.x, a.y), 0).r;
  let y01 = textureLoad(tex, vec2i(a.x, b.y), 0).r;
  let y11 = textureLoad(tex, vec2i(b.x, b.y), 0).r;
  let y = mix(mix(y00, y10, t.x), mix(y01, y11, t.x), t.y);
  let c = vec2i(clamp(i32(f.x + 0.5), 0, w - 1) / 2 * 2, h + clamp(i32(f.y + 0.5), 0, h - 1) / 2);
  let cb = textureLoad(tex, c, 0).r - 0.5;
  let cr = textureLoad(tex, c + vec2i(1, 0), 0).r - 0.5;
  let yl = (y - 0.0627) * 1.164;
  return clamp(vec3f(yl + 1.596 * cr, yl - 0.392 * cb - 0.813 * cr, yl + 2.017 * cb), vec3f(0.0), vec3f(1.0));
}

fn src(p_in: vec2f) -> vec3f {
  if (u.has < 0.5) { return proc_(p_in); }
  let lp = lens_p(p_in);
  let p = lp.xy;
  let ra = u.res.x / u.res.y;
  let ta = u.texres.x / max(u.texres.y, 1.0);
  var uv = select(vec2f(p.x / ta, p.y), vec2f(p.x / ra, p.y * ta / ra), ra > ta);
  if (u.mir > 0.5) { uv.x = -uv.x; }
  uv = mir(uv + 0.5);
  uv.y = 1.0 - uv.y;
  let expo = select(1.0, u.lens.w, u.lens.w > 0.0);
  if (u.has > 1.5) { return nv12_at(uv) * lp.z * expo; }
  return textureSampleLevel(tex, smp, uv, 0.0).rgb * lp.z * expo;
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
