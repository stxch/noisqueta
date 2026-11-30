// Passe final (FS_OUT do index.html): filtro CFX, tensão/explosão do EQ de grave,
// efeitos de pad/Beat FX, rotação do jog, espelhos, tom, contraste, grão, flash,
// vinheta, intensidade e blackout.

struct O {
  res: vec2f, off: vec2f,
  flash: f32, con: f32, gr: f32, b2: f32,
  h2: f32, t2: f32, filt: f32, tens: f32,
  int_: f32, boom: f32, rot2: f32, rad: f32,
  huej: f32, mirx: f32, miry: f32, p1: f32,
  a1: f32, p2: f32, a2: f32, rate: f32,
  black: f32, pad0: f32, pad1: f32, pad2: f32,
  tint: vec4f,
  // brilho, contraste, saturação, gama (ambiente e ajuste do DJ)
  adj: vec4f,
};

@group(0) @binding(0) var<uniform> o: O;
@group(0) @binding(1) var s_tex: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;

fn tx(u: vec2f) -> vec3f {
  let c = clamp(u, vec2f(0.0), vec2f(1.0));
  return textureSampleLevel(s_tex, smp, vec2f(c.x, 1.0 - c.y), 0.0).rgb;
}

fn fxc(cc: vec2f, t: f32, a: f32) -> vec2f {
  if (a < 0.05) { return cc; }
  if (abs(t - 2.0) < 0.5) {
    var an = atan2(cc.y, cc.x);
    let r = length(cc);
    let s = TAU / 6.0;
    an = gmod(an, s);
    an = abs(an - s * 0.5);
    return mix(cc, vec2f(cos(an), sin(an)) * r, step(0.35, a));
  }
  if (abs(t - 3.0) < 0.5) { return mix(cc, abs(cc), step(0.35, a)); }
  if (abs(t - 5.0) < 0.5) {
    let b = 0.025 + 0.06 * a;
    return (floor(cc / b) + 0.5) * b;
  }
  return cc;
}

fn fxk(c: vec3f, t: f32, a: f32) -> vec3f {
  if (a < 0.02) { return c; }
  // strobo: pad1 = 1 quando a fase vem do Ableton Link (pad0), senão o tempo como no web
  if (t < 0.5) {
    let ph = select(fract(o.t2 * o.rate), fract(o.pad0), o.pad1 > 0.5);
    return mix(c, c * step(0.5, ph) * 1.6, min(a, 1.0));
  }
  if (abs(t - 1.0) < 0.5) { return mix(c, 1.0 - c, min(a, 1.0)); }
  if (t > 6.5) { return mix(c, vec3f(step(0.45, lum(c))), min(a, 1.0)); }
  return c;
}

@fragment
fn fs_main(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  FC = vec2f(pos.x, o.res.y - pos.y);
  let uv = FC / o.res;
  let ar = o.res.x / o.res.y;
  var m = uv;
  if (o.mirx > 0.5) { m.x = 0.5 - abs(m.x - 0.5); }
  if (o.miry > 0.5) { m.y = 0.5 - abs(m.y - 0.5); }
  var cc = m - 0.5;
  cc.x *= ar;
  cc = fxc(cc, o.p1, o.a1);
  cc = fxc(cc, o.p2, o.a2);
  cc *= 1.0 - 0.18 * o.tens + 0.07 * o.boom;
  cc = rot(o.rot2) * cc;
  cc.x /= ar;
  let u2 = cc + 0.5 + o.off;
  var ca = 0.0;
  if (abs(o.p1 - 4.0) < 0.5) { ca += 0.03 * o.a1; }
  if (abs(o.p2 - 4.0) < 0.5) { ca += 0.03 * o.a2; }
  var c = vec3f(tx(u2 + vec2f(ca, 0.0)).r, tx(u2).g, tx(u2 - vec2f(ca, 0.0)).b);
  var zb = o.rad;
  if (abs(o.p1 - 6.0) < 0.5) { zb += o.a1; }
  if (abs(o.p2 - 6.0) < 0.5) { zb += o.a2; }
  if (zb > 0.02) {
    var acc = c;
    for (var i = 1; i < 7; i++) {
      let k = f32(i) / 6.0 * 0.12 * min(zb, 1.5);
      acc += tx((u2 - 0.5) * (1.0 - k) + 0.5);
    }
    c = acc / 7.0;
  }
  let fa = abs(o.filt);
  if (fa > 0.02) {
    let rr = 0.014 * fa;
    let bl = (tx(u2 + vec2f(rr, 0.0)) + tx(u2 - vec2f(rr, 0.0)) + tx(u2 + vec2f(0.0, rr * 1.6)) + tx(u2 - vec2f(0.0, rr * 1.6))) * 0.25;
    if (o.filt < 0.0) { c = mix(c, bl, fa) * (1.0 - 0.6 * fa); }
    else { c = mix(c, vec3f(lum(c)) * 0.3 + abs(c - bl) * 4.0, fa * 0.85); }
  }
  c = mix(c, vec3f(lum(c)), min(1.0, o.tens * 0.7 + o.rad * 0.3));
  if (abs(o.huej) > 0.001) { c = hue(c, o.huej); }
  // cor viva enquanto um efeito da controladora toca (pad2 = MS.vib): satura,
  // tinge com as cores do tema (pinta até tema preto e branco) e deriva o tom
  if (o.pad2 > 0.001) {
    let v = min(o.pad2, 1.0);
    let l = lum(c);
    c = max(mix(vec3f(l), c, 1.0 + v * 1.1), vec3f(0.0));
    let tc = o.tint.rgb / max(max(o.tint.r, max(o.tint.g, o.tint.b)), 0.05);
    c = mix(c, c * (0.45 + tc) + tc * l * 0.25, v * 0.55);
    c = hue(c, v * 0.12 * sin(o.t2 * 0.6));
  }
  c = clamp((c - 0.5) * (1.0 + o.con * (1.5 + o.b2)) + 0.5, vec3f(0.0), vec3f(1.0));
  c += (hash(FC + fract(o.t2 * 24.0) * vec2f(71.0, 13.0)) - 0.5) * o.gr * (0.25 + 0.3 * o.h2);
  c = fxk(c, o.p1, o.a1);
  c = fxk(c, o.p2, o.a2);
  c += o.flash * mix(vec3f(1.0), o.tint.rgb, 0.6) + vec3f(o.boom * 0.3);
  c = pow(max(c, vec3f(0.0)), vec3f(1.0 / max(o.adj.w, 0.2)));
  c = mix(vec3f(lum(c)), c, o.adj.z);
  c = (c - 0.5) * o.adj.y + 0.5 + o.adj.x;
  let v = uv - 0.5;
  c *= 1.0 - dot(v, v) * (0.55 + o.tens * 1.3);
  return vec4f(c * o.int_ * (1.0 - o.black), 1.0);
}
