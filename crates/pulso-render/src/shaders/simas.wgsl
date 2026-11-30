// Tema like simas: lente grande-angular + mapa de calor. Partiu do index.html;
// no nativo a lente é mais suave (sem o olho de peixe forte) e sem os pixels
// pretos de dropout (o rastro os arrastava em linhas pontilhadas).

fn proc_(p: vec2f) -> vec3f {
  let n = noise(p * 2.2 + vec2f(u.t * 0.12, -u.t * 0.07)) * 0.7 + noise(p * 7.0 + u.t * 0.2) * 0.3;
  return vec3f(smoothstep(0.2, 0.85, n));
}

fn heat(h: f32) -> vec3f {
  let c0 = vec3f(0.015, 0.0, 0.0);
  var c = mix(c0, u.cb.rgb, smoothstep(0.0, 0.3, h));
  c = mix(c, u.cm.rgb, smoothstep(0.28, 0.55, h));
  c = mix(c, u.ch.rgb, smoothstep(0.52, 0.8, h));
  return mix(c, vec3f(1.0, 0.98, 0.9), smoothstep(0.9, 1.12, h));
}

fn theme(uv: vec2f, p: vec2f) -> vec3f {
  let r = length(p);
  // lente suave: barril leve que respira com o grave (antes: olho de peixe forte)
  let k = u.zoom * (0.25 + u.b * 0.35 + u.beat * 0.15);
  var q = p * (1.0 + k * r * r) / (1.0 + k * 0.25);
  q += vec2f(sin(q.y * 14.0 + u.t * 9.0), cos(q.x * 12.0 - u.t * 7.0)) * 0.03 * u.glitch * u.sn;
  q = rot(u.rot * 0.3) * q;
  q = kal(q);
  let c = src(q);
  let rad = 0.018 * (1.0 + u.b * 1.5);
  var gsum = vec3f(0.0);
  for (var i = 0; i < 8; i++) {
    let a = f32(i) * 0.785398;
    gsum += src(q + vec2f(cos(a), sin(a)) * rad);
  }
  gsum /= 8.0;
  let l = lum(c);
  let lg = lum(gsum);
  var h = l * 0.85 + smoothstep(0.35, 1.0, lg) * 0.55 * (0.5 + u.b * u.zoom);
  h = h * (1.0 + 0.35 * u.b * u.zoom) + u.warp * (0.08 * sin(u.t * 0.6) + 0.25 * (u.m - 0.4));
  h = (h - 0.5) * 1.35 + 0.5;
  h += u.solar * 0.22 * sin(h * 10.0 + u.t * 0.8 + r * 4.0);
  let gp = floor(FC / 2.0);
  let gn = hash(gp + floor(u.t * (10.0 + u.h * u.rgb * 30.0)) * vec2f(13.0, 7.0));
  h += (gn - 0.5) * (0.16 + 0.14 * min(1.0, u.h * u.rgb));
  h += u.beat * u.zoom * 0.18;
  let L = mix(48.0, 5.0, min(1.0, u.h * u.rgb * 1.2));
  h = floor(h * L + 0.5) / L;
  var col = mix(c, heat(h), u.mix);
  col *= smoothstep(0.05, 0.22, h) * 0.8 + 0.2 * step(0.05, h);
  // vinheta larga e macia no lugar do círculo duro da lente
  let edge = 1.0 - smoothstep(0.55, 1.05 + 0.05 * u.b * u.zoom, r);
  col = mix(col, max(col, fbk(uv, 0.985 - u.b * 0.01, 0.0) * 0.9), u.trail);
  col *= mix(1.0, edge, 0.85);
  return col;
}
