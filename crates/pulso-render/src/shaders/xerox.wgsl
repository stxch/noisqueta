// Tema Xerox: duotone com grão estocástico (porte linha a linha do index.html).

fn proc_(p: vec2f) -> vec3f {
  let n = noise(p * 2.5 + u.t * 0.08) * 0.65 + noise(p * 9.0 - u.t * 0.1) * 0.35;
  return vec3f(n);
}

fn theme(uv: vec2f, p_in: vec2f) -> vec3f {
  var p = p_in;
  p *= 1.0 - u.zoom * (u.b * 0.2 + u.beat * 0.1);
  let fr = floor(u.t * 24.0);
  p += (vec2f(hash(vec2f(fr, 5.0)), hash(vec2f(fr, 6.0))) - 0.5) * u.zoom * u.sn * 0.05;
  let sl = floor(uv.y * 22.0);
  if (hash(vec2f(sl, u.sc)) > 1.0 - u.glitch * u.sn * 0.8) {
    p.x += (hash(vec2f(sl, u.sc + 2.0)) - 0.5) * 0.3;
  }
  p = rot(u.rot * 0.3) * p;
  p = kal(p);
  let l = clamp((lum(src(p)) - 0.5) * 1.5 + 0.5, 0.0, 1.0);
  let gp = floor(FC / (1.0 + u.solar * 3.0));
  let n = hash(gp + floor(u.t * (8.0 + u.h * u.rgb * 30.0)) * vec2f(13.0, 7.0));
  let th = 0.48 - u.zoom * (u.b * 0.28 + u.beat * 0.15) + u.warp * (u.m - 0.4) * 0.25;
  var ink = step(th + (n - 0.5) * 0.55, l);
  if (u.sn > 1.0 - u.glitch * 0.3) { ink = 1.0 - ink; }
  let paper = mix(u.cm.rgb, u.ch.rgb, u.mix * step(0.5, fract(u.bc / 16.0)));
  var col = mix(u.cb.rgb, paper, ink);
  col = mix(col, u.cb.rgb, step(0.992 - u.h * u.rgb * 0.04, hash(gp * 1.7 + fract(u.t * 12.0))));
  let q = uv - 0.5;
  col *= 1.0 - dot(q, q) * 0.5;
  col = mix(col, max(col, fbk(uv, 0.99, 0.0) * 0.8), u.trail);
  return col;
}
