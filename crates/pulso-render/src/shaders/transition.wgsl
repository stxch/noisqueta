// Transições entre temas (FS_TR do index.html), 12 modos.
// uOld = tema antigo, uNew = tema novo; p é o progresso já suavizado.

struct TR {
  res: vec2f, p: f32, mode: f32,
  t: f32, bt: f32, pad0: f32, pad1: f32,
  c1: vec4f, c2: vec4f, c3: vec4f,
};

@group(0) @binding(0) var<uniform> tr: TR;
@group(0) @binding(1) var t_old: texture_2d<f32>;
@group(0) @binding(2) var t_new: texture_2d<f32>;
@group(0) @binding(3) var smp: sampler;

fn A(u: vec2f) -> vec3f {
  let c = clamp(u, vec2f(0.0), vec2f(1.0));
  return textureSampleLevel(t_old, smp, vec2f(c.x, 1.0 - c.y), 0.0).rgb;
}
fn B(u: vec2f) -> vec3f {
  let c = clamp(u, vec2f(0.0), vec2f(1.0));
  return textureSampleLevel(t_new, smp, vec2f(c.x, 1.0 - c.y), 0.0).rgb;
}

@fragment
fn fs_main(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  FC = vec2f(pos.x, tr.res.y - pos.y);
  let uv = FC / tr.res;
  let p = tr.p;
  let e = 1.0 - abs(p * 2.0 - 1.0);
  let ra = tr.res.x / tr.res.y;
  var q = uv - 0.5;
  q.x *= ra;
  let r = length(q);
  let T = tr.t;
  let bt = tr.bt;
  var col: vec3f;
  if (tr.mode < 0.5) {
    // queima de flash
    var base = B(uv);
    if (p < 0.5) { base = A(uv); }
    let th = 1.0 - e * 1.05;
    let w = smoothstep(th - 0.2, th, lum(base) + e * 0.3);
    col = mix(base * (1.0 + e * 2.0), vec3f(1.0), max(w, smoothstep(0.82, 1.0, e)));
  } else if (tr.mode < 1.5) {
    // dissolução em grão
    let gp = floor(FC / 2.0);
    let n = mix(hash(gp), hash(gp + floor(T * 20.0)), 0.25);
    let tt = p * 1.1 - 0.05 + bt * 0.08 * e;
    col = mix(A(uv), B(uv), step(n, tt));
    col = mix(col, vec3f(step(0.5, hash(gp + fract(T) * 91.0))), step(abs(n - tt), 0.035) * 0.85);
  } else if (tr.mode < 2.5) {
    // derretimento de calor
    let a = A(uv);
    let b = B(uv);
    let key = lum(a) * 0.75 + noise(uv * 6.0 + T * 0.3) * 0.25;
    let tt = p * 1.3 - 0.15;
    let k = smoothstep(1.0 - tt - 0.04, 1.0 - tt + 0.04, key);
    let ed = abs(key - (1.0 - tt));
    col = mix(a, b, k) + mix(tr.c2.rgb, tr.c3.rgb, 0.5) * exp(-ed * 45.0) * 1.3 * e + tr.c1.rgb * exp(-ed * 15.0) * 0.4 * e;
  } else if (tr.mode < 3.5) {
    // rasgo de fita
    // Diferença conhecida: o sorteio das faixas (hash com constante literal) arredonda
    // diferente no compilador D3D11 do Chrome e no DXC; o comportamento é o mesmo
    // (18–47 faixas, novo sorteio 10x/s), só a sequência sorteada muda.
    let rows = 18.0 + floor(hash(vec2f(floor(T * 10.0), 3.0)) * 30.0);
    let sl = floor(uv.y * rows);
    let k = step(hash(vec2f(sl, 7.0)), p);
    let u2 = uv + vec2f((hash(vec2f(sl, floor(T * 25.0))) - 0.5) * 0.15 * e, 0.0);
    let ca = 0.012 * e;
    col = vec3f(
      mix(A(u2 + vec2f(ca, 0.0)), B(u2 + vec2f(ca, 0.0)), k).r,
      mix(A(u2), B(u2), k).g,
      mix(A(u2 - vec2f(ca, 0.0)), B(u2 - vec2f(ca, 0.0)), k).b);
    col += (hash(FC + fract(T) * 77.0) - 0.5) * 0.3 * e;
    col += vec3f(0.9) * exp(-abs(uv.y - fract(T * 0.9)) * 200.0) * e;
  } else if (tr.mode < 4.5) {
    // lente olho de peixe
    let qa = q * (1.0 - 0.85 * p) * (1.0 + 3.0 * p * r * r);
    let R = p * 1.15;
    let qb = q * (1.0 + (1.0 - p) * 2.5 * r * r) * (0.45 + 0.55 * p);
    let m = 1.0 - smoothstep(R - 0.03, R, r);
    col = mix(A(qa / vec2f(ra, 1.0) + 0.5) * (1.0 - 0.6 * p), B(qb / vec2f(ra, 1.0) + 0.5), m);
    col += tr.c2.rgb * exp(-abs(r - R) * 40.0) * e * 1.2;
  } else if (tr.mode < 5.5) {
    // onda de choque
    let R = p * 1.3;
    let dr = r - R;
    let dir = q / max(r, 1e-4);
    let off = dir * sin(dr * 60.0) * (0.02 + 0.03 * bt) * exp(-abs(dr) * 14.0) / vec2f(ra, 1.0);
    col = mix(A(uv + off), B(uv + off), step(r, R));
    col += vec3f(0.85) * exp(-abs(dr) * 35.0) * e * (0.5 + bt);
  } else if (tr.mode < 6.5) {
    // TV desligando
    if (p < 0.5) {
      let s = p * 2.0;
      let sc = vec2f(1.0 - smoothstep(0.65, 1.0, s) * 0.995, 1.0 - smoothstep(0.0, 0.7, s) * 0.995);
      let u2 = (uv - 0.5) / sc + 0.5;
      let inside = step(abs(u2.x - 0.5), 0.5) * step(abs(u2.y - 0.5), 0.5);
      col = A(u2) * inside * (1.0 + s * 2.5) + vec3f(1.0) * exp(-abs(uv.y - 0.5) * 300.0 * (1.0 + s)) * s * exp(-abs(uv.x - 0.5) * (1.0 + s * 20.0));
    } else {
      let s = (p - 0.5) * 2.0;
      let sc = vec2f(0.005 + smoothstep(0.0, 0.35, s) * 0.995, 0.005 + smoothstep(0.25, 1.0, s) * 0.995);
      let u2 = (uv - 0.5) / sc + 0.5;
      let inside = step(abs(u2.x - 0.5), 0.5) * step(abs(u2.y - 0.5), 0.5);
      col = B(u2) * inside * (1.0 + (1.0 - s) * 2.0);
    }
  } else if (tr.mode < 7.5) {
    // derretimento líquido
    let d = (vec2f(noise(uv * 4.0 + T * 0.5), noise(uv * 4.0 - T * 0.5 + 5.0)) - 0.5) * e * 0.25;
    let a = hue(A(uv + d), e * 0.4);
    let b = hue(B(uv - d), -e * 0.4);
    let k = smoothstep(0.0, 1.0, p * 1.6 - 0.3 + (noise(uv * 3.0 + T * 0.2) - 0.5) * 0.8);
    col = mix(a, b, k);
  } else if (tr.mode < 8.5) {
    // mosaico
    let px = max(1.0, floor(mix(1.0, 72.0, e * e) * (1.0 + bt * 0.3)));
    let cell = (floor(FC / px) + 0.5) * px / tr.res;
    if (p < 0.5) { col = A(cell); } else { col = B(cell); }
    col += (hash(floor(FC / px) + floor(T * 12.0)) - 0.5) * 0.15 * e;
  } else if (tr.mode < 9.5) {
    // respiração: a tela escurece e clareia no ritmo do kick, trocando no fôlego mais fundo
    let breath = 0.5 + 0.5 * cos(p * 6.2832 * 2.0);
    let dark = e * (0.55 + 0.45 * (1.0 - breath)) - bt * 0.25 * e;
    let k = smoothstep(0.4, 0.6, p);
    col = mix(A(uv), B(uv), k) * (1.0 - clamp(dark, 0.0, 0.92));
  } else if (tr.mode < 10.5) {
    // cortina de fumaça: fumaça sobe de baixo, cobre tudo e se dissipa no tema novo
    let s1 = noise(vec2f(uv.x * 3.0, uv.y * 2.0 - T * 0.6));
    let s2 = noise(vec2f(uv.x * 7.0 + 3.0, uv.y * 5.0 - T * 1.1));
    let sm = s1 * 0.65 + s2 * 0.35;
    let front = e * 1.6 - uv.y * 0.6 + sm * 0.5 - 0.3;
    let dens = smoothstep(0.0, 0.5, front);
    let off = vec2f(0.0, sm - 0.5) * 0.02 * e;
    var base = A(uv + off);
    if (p > 0.5) { base = B(uv + off); }
    let fog = mix(tr.c1.rgb * 0.15, vec3f(0.75), sm) * (0.6 + bt * 0.4);
    col = mix(base, fog, dens * 0.95);
  } else {
    // revelar no drop: o antigo afunda num túnel escuro e o novo estoura no fim
    let hold = smoothstep(0.0, 0.85, p);
    let z = 1.0 + hold * 0.35;
    let a = A((uv - 0.5) / z + 0.5) * (1.0 - hold * 0.9) * (1.0 - smoothstep(0.15, 0.75 - hold * 0.5, r));
    let pop = smoothstep(0.85, 0.9, p);
    let rad = (p - 0.85) * 12.0;
    let ring = exp(-abs(r - rad) * 18.0) * pop * (1.0 - smoothstep(0.95, 1.0, p));
    col = mix(a, B(uv) * (1.0 + (1.0 - smoothstep(0.88, 1.0, p)) * 1.5), pop) + vec3f(ring);
  }
  return vec4f(clamp(col, vec3f(0.0), vec3f(1.0)), 1.0);
}
