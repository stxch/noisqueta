// Found Footage (família Câmera): câmera na mão de alguém no meio da pista —
// tremida suave que cresce com a tensão, obturador "rolando", foco que
// respira, REC piscando e o tempo de gravação. A caixa congela um quadro por
// um instante (perda de quadros). Extra: força da tremida.

fn proc_(p: vec2f) -> vec3f { return cam_proc(p); }

fn theme(uv: vec2f, p_in: vec2f) -> vec3f {
  var p = p_in;
  // mão: tremida lenta + passos no kick
  let shake = (0.006 + u.solar * 0.02) * (1.0 + tension() * 2.0);
  p += (vec2f(noise(vec2f(u.t * 1.7, 3.0)), noise(vec2f(u.t * 1.9, 9.0))) - 0.5) * shake * 2.0;
  p.y += u.beat * u.zoom * 0.008;
  // obturador rolando: as linhas de cima chegam antes
  p.x += (uv.y - 0.5) * (noise(vec2f(u.t * 2.3, 1.0)) - 0.5) * shake * 3.0;
  p = rot(u.rot * 0.2) * p;
  p = kal(p);
  // foco respirando: mistura com uma versão borrada
  let bl = (src(p + vec2f(0.006, 0.0)) + src(p - vec2f(0.006, 0.0)) + src(p + vec2f(0.0, 0.006)) + src(p - vec2f(0.0, 0.006))) * 0.25;
  let focus = 0.25 + 0.25 * sin(u.t * 0.4) + drop_k() * 0.3;
  var c = mix(src(p), bl, clamp(focus, 0.0, 0.8));
  // exposição automática atrasada: o grave "estoura" e volta
  c *= 1.0 + u.zoom * u.b * 0.3;
  let l = smoothstep(0.03, 0.97, lum(c));
  c = mix(vec3f(l) * vec3f(0.92, 0.97, 1.0), duo3(l), u.mix);
  c = clamp(c + sensor(1.5) * (0.1 + u.rgb * u.h * 0.12), vec3f(0.0), vec3f(1.0));
  // perda de quadro na caixa: segura o quadro anterior
  let freeze = step(1.0 - u.glitch * 0.5, u.sn);
  c = mix(c, tfb(uv), freeze * 0.85);
  c = mix(c, max(c, fbk(uv, 1.0, 0.0) * 0.7), u.trail * (1.0 - freeze));
  // REC piscando e tempo de gravação
  let sc = stamp_scale();
  let m = 4.0 * sc;
  let top = u.res.y - m - 5.0 * sc;
  let blink = step(0.5, fract(u.t * 0.8));
  let dot_c = 1.0 - smoothstep(1.6 * sc, 2.0 * sc, length(FC - vec2f(m + 2.0 * sc, top + 2.5 * sc)));
  var txt = chr(vec2f(m + 6.0 * sc, top), sc, 12u);
  txt = max(txt, chr(vec2f(m + 10.0 * sc, top), sc, 13u));
  txt = max(txt, chr(vec2f(m + 14.0 * sc, top), sc, 14u));
  txt = max(txt, clock(vec2f(u.res.x - m - 31.0 * sc, top), sc, u.t));
  c = mix(c, vec3f(0.95), txt);
  c = mix(c, vec3f(0.95, 0.12, 0.12), dot_c * blink);
  let v = uv - 0.5;
  c *= 1.0 - dot(v, v) * 1.2;
  return c;
}
