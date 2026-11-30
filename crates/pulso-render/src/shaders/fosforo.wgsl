// Fósforo: monitor CRT monocromático, como se o feixe desenhasse a imagem.
// Curvatura de tubo, linhas de varredura, máscara de fósforo e persistência.
// O grave entorta a geometria, o médio desloca o feixe, o agudo interfere
// nas linhas, a caixa perde o sincronismo (a imagem rola), o kick engrossa o
// traço, o build-up deixa instável e o drop sincroniza de novo.
// Extra: níveis de brilho (quantização). Paleta verde; âmbar e branco nas cores.

fn proc_(p: vec2f) -> vec3f { return cam_proc(p); }

fn theme(uv: vec2f, p_in: vec2f) -> vec3f {
  let ten = tension();
  // tubo: curvatura que cresce com o grave
  var q = uv - 0.5;
  let bend = 0.12 + u.zoom * u.b * 0.12 + ten * 0.06;
  q *= 1.0 + bend * dot(q, q);
  // perda de sincronismo: a imagem rola na caixa e no build-up avançado
  let roll = step(1.0 - u.glitch * 0.6, u.sn) * 0.08 + step(0.7, ten) * fract(u.t * 0.7) * 0.1 * ten;
  q.y = fract(q.y + 0.5 + roll) - 0.5;
  // feixe desloca no médio; instabilidade no build-up
  let line = floor((q.y + 0.5) * u.res.y / 2.0);
  q.x += (sin(line * 0.07 + u.t * 3.0) * 0.003 * u.warp * u.m) + (hash(vec2f(line, floor(u.t * 20.0))) - 0.5) * 0.01 * ten;
  let out_tube = step(0.5, max(abs(q.x), abs(q.y)));
  var p = vec2f(q.x * u.res.x / u.res.y, q.y);
  p = kal(rot(u.rot * 0.3) * p);
  var l = lum(src(p));
  // quantização de luminância (o extra controla os níveis)
  let lv = 4.0 + (1.0 - u.solar) * 12.0;
  l = floor(l * lv + 0.5) / lv;
  // traço mais grosso e brilhante no kick
  l = pow(l, 1.2 - u.beat * u.zoom * 0.4);
  // linhas de varredura com interferência no agudo
  let sl = 0.65 + 0.35 * sin((q.y + 0.5) * u.res.y * 3.14159 + u.h * u.rgb * sin(u.t * 40.0) * 2.0);
  // máscara de fósforo (tríade)
  let m = fract(FC.x / 3.0);
  let mask = vec3f(step(m, 0.34), step(0.33, m) * step(m, 0.67), step(0.66, m)) * 0.25 + 0.75;
  var col = duo3(l * sl) * mask;
  col = mix(vec3f(l * sl), col, u.mix);
  // persistência do fósforo (aditiva)
  col = max(col, fbk(uv, 1.0, 0.0) * (0.55 + 0.4 * u.trail));
  // drop: brilho de sincronização
  col += u.ch.rgb * drop_k() * 0.15;
  col *= 1.0 - out_tube;
  let v = uv - 0.5;
  col *= 1.0 - dot(v, v) * 1.4;
  return col;
}
