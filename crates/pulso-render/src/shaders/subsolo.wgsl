// Subsolo: porão de festa. Escuro quase total, um tubo de LED de uma cor só
// varrendo a cena, fumaça baixa e o teto pesando. A imagem (câmera/mídia) só
// aparece onde a luz bate. O kick acende o tubo, a caixa pisca o estroboscópio
// do fundo (≤ limitador), o build-up abaixa o teto e o drop acende tudo de uma vez.
// Extra: quantidade de fumaça.

fn proc_(p: vec2f) -> vec3f {
  // corredor de concreto com pilares
  let pil = smoothstep(0.02, 0.0, abs(fract(p.x * 2.5 + 0.5) - 0.5) - 0.06);
  let floor_ = smoothstep(-0.1, -0.5, p.y) * 0.35;
  let wall = 0.12 + noise(p * 9.0) * 0.08;
  return vec3f(wall * (1.0 - pil * 0.7) + floor_);
}

fn theme(uv: vec2f, p_in: vec2f) -> vec3f {
  var p = p_in;
  let ten = tension();
  let dk = drop_k();
  // teto pesando: build-up comprime de cima
  p.y += ten * 0.18 * smoothstep(-0.2, 0.6, p.y);
  let q = kal(p * (1.0 - u.zoom * u.b * 0.04));
  let img = src(q);
  // tubo de LED varrendo (posição anda com o tempo e pula no kick)
  let lx = sin(u.t * 0.35 + floor(u.bc / 8.0) * 1.7) * 0.6;
  let tube = exp(-abs(p.x - lx) * (9.0 - u.b * 4.0));
  let glow = tube * (0.35 + u.beat * 0.9 * u.zoom + u.b * 0.4);
  // fumaça baixa iluminada pelo tubo
  let sm = noise(vec2f(p.x * 2.0 + u.t * 0.15, p.y * 3.0 - u.t * 0.08)) * 0.6 + noise(p * 6.0 - u.t * 0.2) * 0.4;
  let smoke = sm * smoothstep(0.4, -0.5, p.y) * (0.3 + u.solar * 0.9);
  // estrobo do fundo na caixa (curto)
  let strobe = u.sn * u.glitch * 0.5 * step(0.6, hash(vec2f(u.sc, 3.0)));
  // drop: acende tudo
  let light = clamp(glow + smoke * tube * 1.5 + strobe * 0.6 + dk * 0.9 + 0.04, 0.0, 1.6);
  var l = lum(img) * light + smoke * glow * 0.5;
  l += (hash(FC + floor(u.t * 24.0)) - 0.5) * 0.08 * u.rgb * u.h;
  l = smoothstep(0.03, 0.9, l);
  var col = mix(vec3f(l), duo3(l), u.mix);
  col += u.ch.rgb * tube * 0.25 * (0.5 + u.beat);
  col = mix(col, max(col, fbk(uv, 0.998, 0.0) * 0.9), u.trail);
  col *= 1.0 - smoothstep(0.5, 1.2, length(p)) * 0.75;
  return col;
}
