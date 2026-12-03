// Biblioteca da família Câmera: cena escura procedural (quando não há câmera),
// duotone de três pontos, grão de sensor e uma fonte 3×5 para carimbos
// (REC, hora, data). Incluída antes do shader de cada tema de câmera.
//
// u.ext = (tensão, s desde o drop, s desde o corte de câmera, relógio do dia)
// u.ext2 = (ano 2 dígitos, mês, dia, índice da câmera)

fn cam_proc(p: vec2f) -> vec3f {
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

// preto → meio → claro
fn duo3(l: f32) -> vec3f {
  let lo = mix(u.cb.rgb, u.cm.rgb, smoothstep(0.0, 0.5, l));
  return mix(lo, u.ch.rgb, smoothstep(0.45, 1.0, l));
}

// grão de sensor a 24 q/s, duas escalas; `size` em pixels
fn sensor(size: f32) -> f32 {
  let fr = floor(u.t * 24.0);
  let g1 = hash(floor(FC / size) + fr * vec2f(17.0, 29.0)) - 0.5;
  let g2 = hash(floor(FC / (size * 2.0)) + fr * vec2f(3.0, 7.0)) - 0.5;
  return g1 * 0.7 + g2 * 0.5;
}

// glifos 3×5 (bit = linha*3 + coluna, linha 0 no topo)
fn glyph(c: u32) -> u32 {
  switch c {
    case 0u: { return 31599u; }  // 0
    case 1u: { return 29850u; }   // 1
    case 2u: { return 29671u; }  // 2
    case 3u: { return 31207u; }  // 3
    case 4u: { return 18925u; }  // 4
    case 5u: { return 31183u; }  // 5
    case 6u: { return 31695u; }  // 6
    case 7u: { return 9383u; }  // 7
    case 8u: { return 31727u; }  // 8
    case 9u: { return 31215u; }  // 9
    case 10u: { return 1040u; }  // :
    case 11u: { return 8192u; }  // .
    case 12u: { return 23275u; } // R
    case 13u: { return 29391u; } // E
    case 14u: { return 29263u; } // C
    case 15u: { return 4843u; }  // P
    case 16u: { return 23549u; } // M (aprox.)
    case 17u: { return 23530u; } // A
    case 18u: { return 0u; }     // (livre)
    case 19u: { return 18u; }  // ' (apóstrofo)
    case 20u: { return 9367u; }  // T
    case 21u: { return 29257u; } // L
    case 22u: { return 9389u; } // Y (aprox.)
    case 23u: { return 448u; }   // -
    case 24u: { return 15211u; } // D
    case 25u: { return 23403u; } // N
    case 26u: { return 11044u; } // J
    case 27u: { return 29847u; } // I
    case 28u: { return 4815u; }  // F
    case 29u: { return 31567u; } // G
    default: { return 0u; }
  }
}

// um glifo com o canto inferior esquerdo em `org` (pixels, origem embaixo)
fn chr(org: vec2f, sc: f32, c: u32) -> f32 {
  let q = (FC - org) / sc;
  if (q.x < 0.0 || q.y < 0.0 || q.x >= 3.0 || q.y >= 5.0) { return 0.0; }
  let col = u32(q.x);
  let row = 4u - u32(q.y);
  return f32((glyph(c) >> (row * 3u + col)) & 1u);
}

// número de 2 dígitos
fn num2(org: vec2f, sc: f32, v: f32) -> f32 {
  let n = u32(max(v, 0.0)) % 100u;
  return max(chr(org, sc, n / 10u), chr(org + vec2f(4.0 * sc, 0.0), sc, n % 10u));
}

// hora:min:seg a partir de segundos do dia
fn clock(org: vec2f, sc: f32, secs: f32) -> f32 {
  let s = max(secs, 0.0);
  let h = floor(s / 3600.0) % 24.0;
  let m = floor(s / 60.0) % 60.0;
  let ss = floor(s) % 60.0;
  let w = 4.0 * sc;
  var a = num2(org, sc, h);
  a = max(a, chr(org + vec2f(2.0 * w, 0.0), sc, 10u));
  a = max(a, num2(org + vec2f(3.0 * w, 0.0), sc, m));
  a = max(a, chr(org + vec2f(5.0 * w, 0.0), sc, 10u));
  return max(a, num2(org + vec2f(6.0 * w, 0.0), sc, ss));
}

// dia.mês.ano
fn date(org: vec2f, sc: f32) -> f32 {
  let w = 4.0 * sc;
  var a = num2(org, sc, u.ext2.z);
  a = max(a, chr(org + vec2f(2.0 * w, 0.0), sc, 11u));
  a = max(a, num2(org + vec2f(3.0 * w, 0.0), sc, u.ext2.y));
  a = max(a, chr(org + vec2f(5.0 * w, 0.0), sc, 11u));
  return max(a, num2(org + vec2f(6.0 * w, 0.0), sc, u.ext2.x));
}

// escala dos carimbos: ~1/120 da altura
fn stamp_scale() -> f32 { return max(2.0, floor(u.res.y / 150.0)); }

// tensão e impacto do drop (1 no drop, some em ~2 s)
fn tension() -> f32 { return clamp(u.ext.x, 0.0, 1.0); }
fn drop_k() -> f32 { return exp(-max(u.ext.y, 0.0) * 1.4); }
