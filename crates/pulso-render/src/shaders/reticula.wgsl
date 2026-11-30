// Retícula: impressão offset, jornal, serigrafia. A imagem é refeita com
// pontos (ou linhas, ou quadrados — a caixa troca o padrão). O grave engorda
// os pontos, o médio gira a retícula, o agudo muda a resolução, o build-up
// abstrai (células maiores) e o drop revela a imagem por baixo.
// Extra: tamanho da célula.

fn proc_(p: vec2f) -> vec3f {
  let n = noise(p * 2.2 + u.t * 0.06) * 0.7 + noise(p * 7.0 - u.t * 0.1) * 0.3;
  return vec3f(smoothstep(0.2, 0.85, n));
}

fn theme(uv: vec2f, p_in: vec2f) -> vec3f {
  var p = kal(rot(u.rot * 0.3) * p_in);
  let ten = tension();
  let dk = drop_k();
  // tamanho da célula em pixels
  let cell = (6.0 + u.solar * 18.0) * (1.0 + ten * 1.2) / (1.0 + u.rgb * u.h * 0.6);
  // ângulo da retícula: 15° base + médio
  let ang = 0.26 + u.warp * u.m * 0.9 + u.t * 0.02;
  let rp = rot(ang) * FC;
  let ci = floor(rp / cell);
  let f = fract(rp / cell) - 0.5;
  // amostra a imagem no centro da célula
  let cc = (rot(-ang) * ((ci + 0.5) * cell)) / u.res - 0.5;
  var cp = vec2f(cc.x * u.res.x / u.res.y, cc.y);
  let l = lum(src(cp));
  let ink = clamp(l * (1.0 + u.zoom * (u.b * 0.5 + u.beat * 0.3)), 0.0, 1.2);
  let pat = u32(u.sc) % 3u;
  var dotv = 0.0;
  if (pat == 0u) {
    dotv = smoothstep(0.05, -0.05, length(f) - 0.55 * sqrt(ink));          // pontos
  } else if (pat == 1u) {
    dotv = smoothstep(0.05, -0.05, abs(f.y) - 0.5 * ink);                  // linhas
  } else {
    dotv = step(max(abs(f.x), abs(f.y)), 0.48 * sqrt(ink));                // quadrados
  }
  // papel escuro, tinta clara (app em dark)
  var col = mix(u.cb.rgb, mix(u.cm.rgb, u.ch.rgb, step(0.6, ink)), dotv);
  col = mix(vec3f(dotv * ink), col, u.mix);
  // drop: a imagem aparece por trás da retícula por um instante
  col = mix(col, src(p) * 1.1, dk * 0.6);
  col = mix(col, max(col, fbk(uv, 1.0, 0.0) * 0.6), u.trail * 0.6);
  return col;
}
