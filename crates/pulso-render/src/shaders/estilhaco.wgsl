// Estilhaço: vidro quebrado por cima da imagem. Células de Voronoi viram cacos
// que deslocam e giram a imagem; o kick trinca mais, a caixa troca o padrão,
// o build-up junta os cacos (a imagem quase inteira) e o drop explode tudo
// para fora. Extra: tamanho dos cacos.

fn proc_(p: vec2f) -> vec3f {
  let r = length(p);
  let l = 0.15 + 0.6 * exp(-r * 3.0) + noise(p * 5.0 + u.t * 0.1) * 0.15;
  return vec3f(l);
}

fn cell2(p: vec2f, seed: f32) -> vec4f {
  // devolve (centro.xy, distância à borda, id)
  let i = floor(p);
  let f = p - i;
  var best = 8.0;
  var second = 8.0;
  var bc = vec2f(0.0);
  var bid = 0.0;
  for (var y = -1; y <= 1; y++) {
    for (var x = -1; x <= 1; x++) {
      let g = vec2f(f32(x), f32(y));
      let o = vec2f(hash(i + g + seed), hash(i + g + seed + 17.0));
      let d = length(g + o - f);
      if (d < best) { second = best; best = d; bc = i + g + o; bid = hash(i + g + seed + 5.0); }
      else if (d < second) { second = d; }
    }
  }
  return vec4f(bc, second - best, bid);
}

fn theme(uv: vec2f, p_in: vec2f) -> vec3f {
  let p = p_in;
  let ten = tension();
  let dk = drop_k();
  let scale = mix(3.0, 12.0, u.solar) * (1.0 + u.glitch * u.sn * 0.3);
  let c = cell2(p * scale, floor(u.sc * 0.5));
  let id = c.w;
  let ctr = c.xy / scale;
  // deslocamento do caco: kick empurra, build-up junta, drop explode
  let dir = normalize(ctr + 1e-4);
  let force = (u.beat * 0.03 * u.zoom + u.b * 0.015) * (1.0 - ten) + dk * 0.25 * (0.5 + id);
  let ang = (id - 0.5) * (u.m * 0.15 * u.warp + dk * 0.6);
  var q = p - ctr;
  q = vec2f(q.x * cos(ang) - q.y * sin(ang), q.x * sin(ang) + q.y * cos(ang)) + ctr - dir * force;
  q = kal(q);
  var l = lum(src(q));
  // brilho de vidro em cada caco e borda trincada
  l *= 0.8 + id * 0.35;
  let edge = smoothstep(0.06 + u.beat * 0.04, 0.0, c.z) * (1.0 - ten * 0.8);
  l = mix(l, 1.0, edge * 0.4);
  l += (hash(FC + floor(u.t * 30.0)) - 0.5) * 0.1 * u.rgb * u.h;
  l = smoothstep(0.04, 0.95, l);
  var col = mix(vec3f(l), duo3(l), u.mix);
  // aberração cromática nas bordas
  col += vec3f(edge * u.rgb * 0.3, 0.0, -edge * u.rgb * 0.2) * u.h;
  col = mix(col, max(col, fbk(uv, 0.996, 0.0) * 0.85), u.trail);
  col *= 1.0 - smoothstep(0.6, 1.2, length(p)) * 0.6;
  return col;
}
