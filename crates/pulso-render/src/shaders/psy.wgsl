// Tema Psicodélico (porte linha a linha do index.html).

fn proc_(p_in: vec2f) -> vec3f {
  let p = p_in * 3.0;
  let v = sin(p.x * 2.0 + u.t) + sin(p.y * 3.0 - u.t * 0.7) + sin((p.x + p.y) * 2.0 + u.t * 0.5) + sin(length(p) * 4.0 - u.t);
  return 0.5 + 0.5 * cos(v * 1.3 + vec3f(0.0, 2.0, 4.0));
}

fn theme(uv: vec2f, p_in: vec2f) -> vec3f {
  var p = p_in;
  p *= 1.0 - u.zoom * (u.b * 0.28 + u.beat * 0.06);
  p = rot(u.rot) * p;
  p = kal(p);
  let r = length(p);
  p *= 1.0 + u.zoom * u.b * 0.18 * sin(r * 7.0 - u.t * 3.0);
  p += u.warp * (0.02 + u.m * 0.13) * vec2f(sin(p.y * 6.0 + u.t * 1.3 + sin(p.x * 3.0 + u.t * 0.7)), cos(p.x * 5.0 - u.t * 1.1 + cos(p.y * 4.0 - u.t * 0.5)));
  let sl = floor(uv.y * 36.0);
  if (hash(vec2f(sl, floor(u.t * 14.0))) > 1.0 - u.glitch * (u.h * 0.6 + u.beat * 0.3)) {
    p.x += (hash(vec2f(sl, floor(u.t * 30.0))) - 0.5) * 0.25;
  }
  let ca = u.rgb * (u.h * 0.035 + u.beat * 0.012);
  let d = normalize(p + 1e-4) * ca;
  var col = vec3f(src(p + d).r, src(p).g, src(p - d).b);
  col = hue(col, u.hue);
  let l = lum(col);
  let wB = 1.0 - smoothstep(0.05, 0.45, l);
  let wH = smoothstep(0.5, 0.95, l);
  let wM = clamp(1.0 - wB - wH, 0.0, 1.0);
  let mp = u.cb.rgb * wB * (0.2 + 1.5 * u.b) + u.cm.rgb * wM * (0.2 + 1.4 * u.m) + u.ch.rgb * wH * (0.3 + 1.4 * u.h);
  col = mix(col, mp + col * 0.2, u.mix);
  let ac = 0.5 + 0.5 * cos(6.2831853 * (l * 1.5 + u.hue + vec3f(0.0, 0.33, 0.67)));
  col = mix(col, ac * (0.6 + 0.8 * (u.b + u.m + u.h) / 3.0), u.solar * (0.35 + 0.65 * u.m));
  col = mix(vec3f(lum(col)), col, 1.0 + 0.3 * (u.b + u.h));
  let fb = hue(fbk(uv, 0.985 - u.b * 0.012, 0.004 + u.m * 0.012), 0.01 + u.h * 0.03) * 0.965;
  col = mix(col, max(col, fb), u.trail);
  return col;
}
