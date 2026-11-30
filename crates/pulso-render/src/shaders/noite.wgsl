// Tema Visão Noturna (família Câmera): a imagem real do set (webcam, celular,
// vídeo) como câmera de visão noturna — duotone lilás sobre preto esverdeado,
// grão de sensor pesado, pretos esmagados e luzes estourando. Não mexe na
// geometria: o DJ, a controladora e o público continuam reconhecíveis.
//
// Grave/kick: a exposição abre e o brilho espalha. Médio: o ponto de corte do
// preto. Agudo: o grão ferve. Caixa: perda de sinal curta (linhas deslocam
// pouco). Extra: tamanho do grão. Força das cores: duotone ↔ preto e branco.

fn proc_(p: vec2f) -> vec3f {
  // sem câmera: um salão escuro com luzes que passeiam e a faixa da controladora
  var l = smoothstep(0.5, 0.95, noise(p * 1.8 + vec2f(u.t * 0.05, 0.0))) * 0.45;
  for (var i = 0; i < 4; i++) {
    let fi = f32(i);
    let c = vec2f(sin(u.t * 0.3 + fi * 1.7) * 0.6, 0.15 + cos(u.t * 0.23 + fi * 2.3) * 0.25);
    l += 0.35 * exp(-length(p - c) * 9.0);
  }
  let deck = 1.0 - smoothstep(0.0, 0.02, abs(p.y + 0.3) - 0.05);
  l += deck * 0.3 * (0.5 + 0.5 * smoothstep(0.4, 0.8, noise(vec2f(p.x * 18.0, u.t * 2.0))));
  return vec3f(l);
}

fn theme(uv: vec2f, p_in: vec2f) -> vec3f {
  var p = p_in;
  // perda de sinal na caixa: poucas linhas deslocam um pouco
  let sl = floor(uv.y * 48.0);
  if (hash(vec2f(sl, u.sc)) > 1.0 - u.glitch * u.sn * 0.6) {
    p.x += (hash(vec2f(sl, u.sc + 3.0)) - 0.5) * 0.06;
  }
  p = rot(u.rot * 0.3) * p;
  p = kal(p);
  var l = lum(src(p));

  // brilho espalhado em volta das luzes (6 amostras num anel)
  var glow = 0.0;
  let r = 0.012 + 0.012 * u.b * u.zoom;
  for (var i = 0; i < 6; i++) {
    let a = f32(i) * TAU / 6.0 + u.t * 0.2;
    glow += max(lum(src(p + vec2f(cos(a), sin(a)) * r)) - 0.6, 0.0);
  }
  glow = glow / 6.0 * 2.5 * (0.7 + 0.6 * u.b * u.zoom);

  // exposição: o grave e o kick abrem; preto esmagado com o corte no médio
  l *= 1.15 + u.zoom * (u.b * 0.45 + u.beat * 0.25);
  l = smoothstep(0.05 + 0.06 * (1.0 - u.m * u.warp), 0.95, l);
  l = pow(l, 0.85);

  // grão de sensor: duas escalas, mais forte nas sombras, a 24 quadros por segundo
  let gs = 1.0 + u.solar * 2.5;
  let fr = floor(u.t * 24.0);
  let g1 = hash(floor(FC / gs) + fr * vec2f(17.0, 29.0)) - 0.5;
  let g2 = hash(floor(FC / (gs * 2.0)) + fr * vec2f(3.0, 7.0)) - 0.5;
  let amp = 0.22 + u.rgb * (u.h * 0.22 + u.b * 0.06);
  l = clamp(l + (g1 * 0.7 + g2 * 0.5) * amp * (1.2 - l * 0.6), 0.0, 1.0) + glow;

  // duotone de três pontos: preto esverdeado → lilás escuro → lilás claro
  let lo = mix(u.cb.rgb, u.cm.rgb, smoothstep(0.0, 0.5, l));
  var col = mix(lo, u.ch.rgb, smoothstep(0.45, 1.0, l));
  col = mix(vec3f(l), col, u.mix);

  // rastro de movimento e vinheta de lente
  col = mix(col, max(col, fbk(uv, 1.0, 0.0) * 0.85), u.trail);
  let q = uv - 0.5;
  col *= 1.0 - dot(q, q) * 1.1;
  return col;
}
