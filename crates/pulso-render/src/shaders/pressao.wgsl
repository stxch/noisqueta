// Pressão: membrana de sound system. Anéis concêntricos e massas escuras; o
// subgrave deforma a membrana, o kick dá um impulso físico que amortece, a
// caixa racha a imagem em raios, o build-up contrai tudo para o centro e o
// drop solta uma onda de pressão. A imagem (câmera/mídia) fica por baixo,
// empurrada pela membrana. Extra: quantidade de anéis.

fn proc_(p: vec2f) -> vec3f {
  // caixa de som: cone escuro com borda e poeira
  let r = length(p);
  let cone = smoothstep(0.42, 0.40, r) * (0.25 + 0.5 * smoothstep(0.0, 0.4, r));
  let dust = smoothstep(0.6, 1.0, noise(p * 6.0 + u.t * 0.1)) * 0.2;
  return vec3f(cone + dust);
}

fn theme(uv: vec2f, p_in: vec2f) -> vec3f {
  var p = p_in;
  let ten = tension();
  // build-up contrai para o centro; drop solta
  p *= 1.0 + ten * 0.35 - drop_k() * 0.25;
  let r = length(p);
  let a = atan2(p.y, p.x);
  // membrana: o grave empurra para fora (subgrave contínuo), o kick bate
  let push = u.zoom * (u.b * 0.06 + u.beat * 0.05);
  // ondulação de superfície no médio
  let ripple = sin(r * 38.0 - u.t * 6.0) * 0.004 * u.warp * u.m;
  // onda de pressão do drop: anel que corre do centro para fora
  let dk = drop_k();
  let front = (1.0 - dk) * 1.4;
  let wave = exp(-pow((r - front) * 9.0, 2.0)) * dk;
  var q = p * (1.0 - push * smoothstep(0.9, 0.0, r)) + normalize(p + 1e-5) * (ripple + wave * 0.05);
  // caixa: rachaduras radiais
  let crack = step(1.0 - u.glitch * u.sn * 0.7, hash(vec2f(floor(a * 24.0 / TAU), u.sc)));
  q += vec2f(-p.y, p.x) * crack * 0.02;
  q = kal(q);
  var l = lum(src(q));
  // anéis da membrana (o extra controla quantos)
  let rings = 10.0 + u.solar * 30.0;
  let ring = smoothstep(0.35, 0.5, abs(fract(r * rings - u.t * 0.4 - u.b * 0.8) - 0.5));
  l = l * (0.7 + 0.3 * ring);
  // agudo: microvibração nas bordas
  l += (hash(FC + floor(u.t * 30.0)) - 0.5) * 0.12 * u.rgb * u.h * smoothstep(0.3, 0.9, r);
  l = smoothstep(0.05, 0.95, l * (1.05 + u.beat * u.zoom * 0.15));
  var col = mix(vec3f(l), duo3(l), u.mix);
  col += u.ch.rgb * wave * 0.35;
  col = mix(col, max(col, fbk(uv, 0.995 - push * 0.2, 0.0) * 0.85), u.trail);
  col *= 1.0 - smoothstep(0.55, 1.1, r) * 0.65;
  return col;
}
