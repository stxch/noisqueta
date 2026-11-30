// Sangria: tinta escorrendo. A imagem vira impressão em uma cor que sangra
// para baixo como tinta molhada; o grave aumenta o escorrido, o kick pinga
// gotas, a caixa borra lateralmente, o build-up deixa tudo escorrer e o drop
// lava a imagem limpa de volta. Extra: viscosidade (menos = escorre mais).

fn proc_(p: vec2f) -> vec3f {
  let n = noise(p * 3.0 + vec2f(0.0, u.t * 0.05)) * 0.7 + noise(p * 11.0) * 0.3;
  return vec3f(smoothstep(0.35, 0.75, n));
}

fn theme(uv: vec2f, p_in: vec2f) -> vec3f {
  let p = p_in;
  let ten = tension();
  let dk = drop_k();
  let visc = mix(1.0, 0.25, u.solar);
  // colunas de escorrido com comprimento próprio
  let colx = floor(FC.x / 3.0);
  let len = hash(vec2f(colx, 1.0));
  let run = (u.b * 0.06 * u.zoom + ten * 0.18 + 0.01) * len / visc * (1.0 - dk);
  // borrado lateral na caixa
  let side = (hash(vec2f(floor(FC.y / 6.0), u.sc)) - 0.5) * u.sn * u.glitch * 0.04;
  var best = 0.0;
  // tinta escorre: pega o mais escuro (tinta) acima
  for (var i = 0; i < 6; i++) {
    let k = f32(i) / 5.0;
    let q = kal(p + vec2f(side, run * k));
    best = max(best, (1.0 - lum(src(q))) * (1.0 - k * 0.35));
  }
  var ink = smoothstep(0.35, 0.75, best);
  // gotas no kick
  let drip = step(0.985 - u.beat * 0.02 * u.zoom, hash(vec2f(colx, floor(u.bc)))) * smoothstep(0.0, -0.6, p.y + fract(u.t * 0.3 + len) - 0.5);
  ink = max(ink, drip);
  // papel com textura
  let paper = 0.9 + noise(FC * 0.35) * 0.1;
  var l = paper * (1.0 - ink);
  l += (hash(FC + floor(u.t * 20.0)) - 0.5) * 0.08 * u.rgb * u.h;
  // tinta na cor do tema, papel claro; mix leva para o duotone
  var col = mix(u.ch.rgb * paper, u.cm.rgb * 0.6, ink);
  col = mix(vec3f(l), col, u.mix);
  col = mix(col, min(col, fbk(uv, 1.0, -0.002 * (1.0 + u.b)) * 1.02), u.trail * 0.8);
  col *= 1.0 - smoothstep(0.7, 1.3, length(p)) * 0.5;
  return col;
}
