// Tema Analógico: P&B granulado, parede de TVs, mosaico de "?" (porte do index.html).

fn proc_(p: vec2f) -> vec3f {
  let n = noise(p * 2.5 + u.t * 0.07) * 0.6 + noise(p * 8.0 - u.t * 0.1) * 0.4;
  return vec3f(smoothstep(0.3, 0.8, n));
}

// bitmap 5x7 do "?"
fn qbit(f: vec2f) -> f32 {
  let x = floor(f.x * 5.0);
  let y = floor((1.0 - f.y) * 7.0);
  var r = 4.0;
  if (y < 0.5) { r = 14.0; }
  else if (y < 1.5) { r = 17.0; }
  else if (y < 2.5) { r = 1.0; }
  else if (y < 3.5) { r = 2.0; }
  else if (y < 4.5) { r = 4.0; }
  else if (y < 5.5) { r = 0.0; }
  return gmod(floor(r / pow(2.0, 4.0 - x)), 2.0);
}

fn theme(uv: vec2f, p: vec2f) -> vec3f {
  var sp = p;
  var scr = 1.0;
  var sb = 1.0;
  var stat = 0.0;
  if (u.solar > 0.12) {
    let n = floor(2.0 + u.solar * 4.0);
    let rows = floor(n * 0.6) + 1.0;
    let cell = vec2f(uv.x * n, uv.y * rows);
    let id = floor(cell);
    let f = fract(cell) - 0.5;
    let ca = (u.res.x / n) / (u.res.y / rows);
    let dd = length(max(abs(f) - vec2f(0.38, 0.36), vec2f(0.0)));
    scr = 1.0 - smoothstep(0.03, 0.07, dd);
    sb = 0.55 + 0.45 * hash(id + floor(u.t * (3.0 + u.h * u.rgb * 12.0)));
    stat = step(0.88, hash(id + floor(u.t * 0.5) + floor(u.bc / 4.0) * 3.1));
    sp = vec2f(f.x * ca, f.y) * 1.15;
    sp *= 1.0 + 0.25 * dot(f, f);
  }
  sp *= 1.0 - u.zoom * (u.b * 0.15 + u.beat * 0.06);
  let r = length(sp);
  sp += normalize(sp + 1e-4) * (sin(r * 40.0 - u.t * 6.0) * 0.012 * u.warp * (0.2 + u.m) + sin(r * 25.0 - (1.0 - u.beat) * 20.0) * 0.025 * u.beat * u.zoom);
  sp = rot(u.rot * 0.3) * sp;
  sp = kal(sp);
  let dir = vec2f(0.83, 0.55);
  let bl = 0.014 * u.zoom * (u.b + u.beat);
  var v = 0.0;
  for (var i = 0; i < 6; i++) { v += lum(src(sp + dir * bl * (f32(i) - 2.5))); }
  v /= 6.0;
  var g = 0.0;
  for (var i = 0; i < 6; i++) {
    let a = f32(i) * 1.047;
    g += lum(src(sp + vec2f(cos(a), sin(a)) * 0.045));
  }
  g /= 6.0;
  v = clamp((v - 0.5) * 1.4 + 0.5, 0.0, 1.0) + smoothstep(0.5, 1.0, g) * 0.45 * (0.4 + u.b);
  v += (hash(floor(FC / 1.5) + fract(u.t * 24.0) * vec2f(91.0, 37.0)) - 0.5) * (0.3 + u.h * u.rgb * 0.35);
  v = mix(v, step(0.5, v), 0.3);
  let cid = floor(FC / vec2f(9.0, 13.0));
  let cf = fract(FC / vec2f(9.0, 13.0));
  let cuv = (cid + 0.5) * vec2f(9.0, 13.0) / u.res;
  var cp = cuv - 0.5;
  cp.x *= u.res.x / u.res.y;
  let lc = lum(src(cp * (1.0 - u.zoom * u.b * 0.15)));
  let gm = step(1.0 - u.glitch * (0.15 + u.sn * 0.9), noise(cid * 0.15 + vec2f(u.t * 0.4, u.sc)));
  let asc = qbit(cf * vec2f(1.25, 1.15)) * step(cf.x, 0.8) * step(cf.y, 0.87) * smoothstep(0.2, 0.6, lc);
  v = mix(v, asc, gm);
  v = mix(v, hash(FC + fract(u.t * 30.0)), stat * 0.9);
  v = clamp(v, 0.0, 1.0) * scr * sb;
  var col = mix(u.cb.rgb, mix(vec3f(1.0), u.cm.rgb, u.mix), v);
  let q = uv - 0.5;
  col *= 1.0 - dot(q, q) * 1.1;
  col = mix(col, max(col, fbk(uv, 0.995, 0.0) * 0.85), u.trail);
  return col;
}
