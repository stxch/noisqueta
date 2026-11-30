// VHS (família Câmera): fita de filmadora — cor lavada com o croma vazando,
// linhas de tracking passando, chiado na troca de cabeça no rodapé e o
// carimbo da filmadora (PLAY, hora e data). O kick dá um tranco de tracking,
// a caixa um salto vertical curto. Extra: quanto a fita está gasta.

fn proc_(p: vec2f) -> vec3f { return cam_proc(p); }

fn theme(uv: vec2f, p_in: vec2f) -> vec3f {
  var p = p_in;
  let wear = 0.3 + u.solar * 0.7;
  // salto vertical na caixa
  p.y += step(1.0 - u.glitch * 0.6, u.sn) * 0.015 * sign(hash(vec2f(u.sc, 1.0)) - 0.5);
  // ondulação horizontal da fita
  let line = floor(uv.y * u.res.y / 2.0);
  p.x += (noise(vec2f(line * 0.05, u.t * 3.0)) - 0.5) * 0.006 * wear;
  // faixa de tracking que desce; o kick a engrossa
  let band_y = fract(u.t * 0.07);
  let band = 1.0 - smoothstep(0.0, 0.02 + 0.05 * u.beat * u.zoom, abs(uv.y - band_y));
  p.x += band * (hash(vec2f(line, floor(u.t * 30.0))) - 0.5) * 0.05 * wear;
  p = kal(p);
  // croma vazando: vermelho e azul deslocados
  let ca = 0.004 + 0.006 * wear + 0.004 * u.rgb * u.h;
  var c = vec3f(src(p + vec2f(ca, 0.0)).r, src(p).g, src(p - vec2f(ca, 0.0)).b);
  let l0 = lum(c);
  c = mix(vec3f(l0), c, 0.55);                 // cor lavada
  c = c * (1.05 + u.zoom * u.b * 0.25) + 0.03; // pretos levantados de fita
  c += band * 0.25 * (hash(FC + u.t) - 0.4);
  // chiado da troca de cabeça
  let head = 1.0 - smoothstep(0.0, 0.035, uv.y);
  c = mix(c, vec3f(hash(vec2f(floor(FC.x / 4.0), floor(u.t * 60.0) + line))), head * 0.8);
  c += sensor(1.5) * 0.06 * wear;
  // identidade da família por cima
  c = mix(c, duo3(lum(c)) * 1.1, u.mix);
  c = mix(c, max(c, fbk(uv, 1.0, 0.0) * 0.75), u.trail);
  // carimbo: PLAY ▶ no alto, hora e data embaixo
  let sc = stamp_scale();
  let m = 4.0 * sc;
  var txt = 0.0;
  let top = u.res.y - m - 5.0 * sc;
  txt = max(txt, chr(vec2f(m, top), sc, 15u));
  txt = max(txt, chr(vec2f(m + 4.0 * sc, top), sc, 21u));
  txt = max(txt, chr(vec2f(m + 8.0 * sc, top), sc, 17u));
  txt = max(txt, chr(vec2f(m + 12.0 * sc, top), sc, 22u));
  txt = max(txt, clock(vec2f(m, m + 7.0 * sc), sc, u.ext.w));
  txt = max(txt, date(vec2f(m, m), sc));
  c = mix(c, vec3f(0.92, 0.92, 0.85), txt * 0.9);
  let v = uv - 0.5;
  c *= 1.0 - dot(v, v) * 0.8;
  return c;
}
