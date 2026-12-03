// Spectral (família Câmera): a filmagem "lida por uma máquina". Fundo preto,
// corpos em lilás por limiar local (o claro em relação à vizinhança), miolo
// branco nos detalhes, caixas tremidas com rótulo e esqueleto quando há
// detecção (u.vis, preenchido pelo app). Dentro das caixas o recheio muda:
// contorno, espelho cinza ou fluido colorido (mais no drop). Extra: recheio.
//
// u.vis[0] = (caixas, corpos, 1 = detecção real, isolar fora das caixas)
// u.vis[1+i] = caixa (x0, y0, x1, y1), y para baixo; u.vis[9+i] = (conf, papel, alfa, id)
// u.vis[17 + c*12 + k] = ponto k do corpo c (x, y, conf, 0)

fn proc_(p: vec2f) -> vec3f { return cam_proc(p); }

// uv (y para cima) -> p do tema
fn uv_p(uv: vec2f) -> vec2f { return vec2f((uv.x - 0.5) * u.res.x / u.res.y, uv.y - 0.5); }

// coordenada do quadro da câmera (0..1, y para baixo) -> tela (0..1, y para baixo),
// com o mesmo enquadramento e espelho de src()
fn tex2scr(t: vec2f) -> vec2f {
  var c = vec2f(t.x - 0.5, 0.5 - t.y);
  if (u.mir > 0.5) { c.x = -c.x; }
  let ra = u.res.x / u.res.y;
  let ta = u.texres.x / max(u.texres.y, 1.0);
  let p = select(vec2f(c.x * ta, c.y), vec2f(c.x * ra, c.y * ra / ta), ra > ta);
  return vec2f(p.x / ra + 0.5, 0.5 - p.y);
}

// (corpo, detalhe) pelo limiar local
fn ilum(c: vec3f) -> f32 { return mix(lum(c), 1.0 - lum(c), u.vis[56].x); }
fn spec_mask(p: vec2f, dth: f32) -> vec2f {
  let l = ilum(src(p));
  let r = 0.035;
  var m = 0.0;
  for (var k = 0; k < 6; k++) {
    let a = f32(k) * 1.0472;
    m += ilum(src(p + vec2f(cos(a), sin(a)) * r));
  }
  m /= 6.0;
  let th = max(dth + 0.04 + tension() * 0.08 - drop_k() * 0.03 - u.b * u.zoom * 0.03, 0.014);
  // só contraste local: parede lisa (clara ou escura) fica preta, como no vídeo
  var body = smoothstep(0.0, 0.03, l - m - th * 0.5) * smoothstep(0.03, 0.08, l);
  // cena clara (parede branca): só o que passa da luz média do quadro
  let g = mix(u.vis[63].x, 1.0 - u.vis[63].x, u.vis[56].x);
  _ = g;
  let det = smoothstep(0.1, 0.25, l - m) * body;
  return vec2f(body, det);
}

// letras do rótulo: 0 DANCER, 1 DJ, 2 IDENTIFYING
fn lbl_len(k: u32) -> u32 { return select(select(11u, 2u, k == 1u), 6u, k == 0u); }
fn lbl_ch(k: u32, i: u32) -> u32 {
  if (k == 0u) {
    switch i { case 0u: { return 24u; } case 1u: { return 17u; } case 2u: { return 25u; } case 3u: { return 14u; } case 4u: { return 13u; } default: { return 12u; } }
  }
  if (k == 1u) { return select(26u, 24u, i == 0u); }
  switch i {
    case 0u, 5u, 8u: { return 27u; }
    case 1u: { return 24u; } case 2u: { return 13u; } case 3u, 9u: { return 25u; }
    case 4u: { return 20u; } case 6u: { return 28u; } case 7u: { return 22u; }
    default: { return 29u; }
  }
}
fn label(org: vec2f, sc: f32, k: u32) -> f32 {
  var a = 0.0;
  for (var i = 0u; i < lbl_len(k); i++) { a = max(a, chr(org + vec2f(f32(i) * 4.0 * sc, 0.0), sc, lbl_ch(k, i))); }
  return a;
}

fn box_col(id: f32) -> vec3f {
  let k = u32(id) % 5u;
  switch k {
    case 0u: { return vec3f(0.55, 1.0, 0.45); }
    case 1u: { return vec3f(1.0, 0.6, 0.25); }
    case 2u: { return vec3f(0.95, 0.95, 0.95); }
    case 3u: { return vec3f(1.0, 0.3, 0.3); }
    default: { return vec3f(0.7, 0.55, 1.0); }
  }
}

fn seg(q: vec2f, a: vec2f, b: vec2f) -> f32 {
  let ab = b - a;
  let t = clamp(dot(q - a, ab) / max(dot(ab, ab), 1e-6), 0.0, 1.0);
  return length(q - a - ab * t);
}

// máscara do corpo pelo esqueleto (fase 4, sem modelo extra): tronco
// (ombros + quadris) e braços como cápsulas. -1 = sem esqueleto.
fn body_mask(qp: vec2f) -> f32 {
  let nb = i32(u.vis[0].y);
  if (nb == 0) { return -1.0; }
  var m = 0.0;
  for (var c = 0; c < 3; c++) {
    if (c >= nb) { break; }
    let base = 17 + c * 12;
    let ls = u.vis[base]; let rs = u.vis[base + 1];
    if (ls.z < 0.3 || rs.z < 0.3) { continue; }
    let a = tex2scr(ls.xy) * u.res;
    let b = tex2scr(rs.xy) * u.res;
    let w = length(a - b);
    var lh = u.vis[base + 6]; var rh = u.vis[base + 7];
    // sem quadril visível (atrás da mesa): tronco desce 1,3 ombro
    let down = vec2f(0.0, w * 1.3);
    let c3 = select(b + down, tex2scr(rh.xy) * u.res, rh.z >= 0.3);
    let c4 = select(a + down, tex2scr(lh.xy) * u.res, lh.z >= 0.3);
    // tronco: duas cápsulas grossas (meio dos ombros → meio dos quadris)
    let top = (a + b) * 0.5;
    let bot = (c3 + c4) * 0.5;
    let top2 = top + vec2f(0.0, w * 0.3);
    m = max(m, 1.0 - smoothstep(w * 0.4, w * 0.5, seg(qp, top2, bot)));
    m = max(m, 1.0 - smoothstep(w * 0.12, w * 0.18, seg(qp, a, b)));
    // cabeça (nariz) e pernas (quadril → joelho)
    let nose = u.vis[base + 10];
    if (nose.z >= 0.3) {
      let hc = tex2scr(nose.xy) * u.res;
      m = max(m, 1.0 - smoothstep(w * 0.32, w * 0.42, length(qp - hc)));
      m = max(m, 1.0 - smoothstep(w * 0.14, w * 0.2, seg(qp, hc, top)));
    }
    for (var s = 0; s < 2; s++) {
      let hp = u.vis[base + 6 + s]; let kn = u.vis[base + 8 + s];
      if (hp.z >= 0.3 && kn.z >= 0.3) {
        m = max(m, 1.0 - smoothstep(w * 0.2, w * 0.28, seg(qp, tex2scr(hp.xy) * u.res, tex2scr(kn.xy) * u.res)));
      }
    }
    // braços
    for (var s = 0; s < 2; s++) {
      let sh = u.vis[base + s]; let el = u.vis[base + 2 + s]; let wr = u.vis[base + 4 + s];
      let r = w * 0.16;
      if (el.z >= 0.3) {
        m = max(m, 1.0 - smoothstep(r, r * 1.5, seg(qp, tex2scr(sh.xy) * u.res, tex2scr(el.xy) * u.res)));
        if (wr.z >= 0.3) {
          m = max(m, 1.0 - smoothstep(r, r * 1.5, seg(qp, tex2scr(el.xy) * u.res, tex2scr(wr.xy) * u.res)));
        }
      }
    }
  }
  return m;
}

// tela (0..1, y para baixo) -> quadro da câmera (inverso de tex2scr)
fn scr2tex(s: vec2f) -> vec2f {
  let ra = u.res.x / u.res.y;
  let ta = u.texres.x / max(u.texres.y, 1.0);
  let p = vec2f((s.x - 0.5) * ra, 0.5 - s.y);
  var c = select(vec2f(p.x / ta, p.y), vec2f(p.x / ra, p.y * ta / ra), ra > ta);
  if (u.mir > 0.5) { c.x = -c.x; }
  return vec2f(c.x + 0.5, 0.5 - c.y);
}

// bit da máscara do corpo 96×54 (u.vis[64..118], 24 bits por número)
fn mbit(t: vec2f) -> f32 {
  if (t.x < 0.0 || t.y < 0.0 || t.x >= 1.0 || t.y >= 1.0) { return 0.0; }
  let i = u32(t.y * 54.0) * 96u + u32(t.x * 96.0);
  let c = i / 24u;
  let v = u32(u.vis[64u + c / 4u][c % 4u] + 0.5);
  return f32((v >> (i % 24u)) & 1u);
}

// máscara suave (bilinear entre 4 bits), sem degraus
fn msoft(t: vec2f) -> f32 {
  let g = t * vec2f(96.0, 54.0) - 0.5;
  let i = floor(g);
  let f = fract(g);
  let d = 1.0 / vec2f(96.0, 54.0);
  let c = (i + 0.5) * d;
  let a = mix(mbit(c), mbit(c + vec2f(d.x, 0.0)), f.x);
  let b = mix(mbit(c + vec2f(0.0, d.y)), mbit(c + d), f.x);
  return smoothstep(0.25, 0.75, mix(a, b, f.y));
}

// constelação: um ponto sorteado por célula, vivo só onde há corpo; linhas
// entre pontos vivos próximos (rede de plexo). Devolve (linhas, pontos).
fn constel(qp: vec2f, cell: f32, g: f32, dens: f32, reach: f32) -> vec2f {
  let c = floor(qp / cell);
  var pts: array<vec3f, 9>;
  for (var j = 0; j < 9; j++) {
    let id = c + vec2f(f32(j % 3) - 1.0, f32(j / 3) - 1.0);
    let h = vec2f(hash(id), hash(id + vec2f(17.3, 4.1)));
    // respira devagar; o kick dá um tranco
    let wob = vec2f(sin(u.t * 0.7 + h.x * 6.28), cos(u.t * 0.6 + h.y * 6.28)) * (0.08 + u.beat * 0.06);
    let pp = (id + 0.15 + 0.7 * h + wob) * cell;
    let inb = mbit(scr2tex(pp / u.res));
    let alive = inb * step(hash(id + vec2f(3.1, 9.7)), dens);
    pts[j] = vec3f(pp, alive);
  }
  var ln = 0.0;
  var dt = 0.0;
  for (var a = 0; a < 9; a++) {
    let pa = pts[a];
    if (pa.z < 0.5) { continue; }
    let dd = length(qp - pa.xy);
    // ponto + halo
    dt = max(dt, 1.0 - smoothstep(1.0, 2.4, dd) + exp(-dd / 4.0) * 0.35);
    for (var b = a + 1; b < 9; b++) {
      let pb = pts[b];
      if (pb.z < 0.5) { continue; }
      let L = length(pa.xy - pb.xy);
      if (L > cell * reach) { continue; }
      // linha mais fraca quanto mais longa
      let sd = seg(qp, pa.xy, pb.xy);
      let fade = 1.0 - L / (cell * reach);
      ln = max(ln, (line1(sd, 0.9) * 0.85 + exp(-sd / 2.5) * 0.25) * (0.35 + 0.65 * fade));
    }
  }
  return vec2f(ln, dt);
}

// arco-íris líquido com contorno fino escuro (como no vídeo)
fn fluid_rgb(q: vec2f) -> vec3f {
  let w = q * 6.0 + vec2f(noise(q * 5.0 + u.t * 0.4), noise(q * 5.0 - u.t * 0.3)) * 2.5;
  let nn = noise(w) * 3.0 + noise(w * 2.3 + 7.0) * 0.8 + u.t * 0.15 + u.hue;
  let band = fract(nn * 1.5);
  let edge = smoothstep(0.0, 0.05, band) * smoothstep(1.0, 0.95, band);
  return min(hue(vec3f(1.0, 0.15, 0.25), fract(nn * 0.35)) * 1.5 + vec3f(0.1), vec3f(1.0)) * (0.15 + 0.85 * edge);
}

fn theme(uv: vec2f, p_in: vec2f) -> vec3f {
  let p = kal(rot(u.rot * 0.2) * p_in);
  // algumas manchas vivas (~1/4): a região viva flutua devagar pela cena
  // (sem trocar de repente) e a própria forma pulsa no grave e no kick
  let drift = vec2f(u.t * 0.21, -u.t * 0.16) * (1.0 + drop_k() * 1.5) + vec2f(sin(u.t * 0.13), cos(u.t * 0.11)) * 1.7;
  let reg = noise(p * 2.2 + drift);
  let pick = smoothstep(0.58, 0.68, reg);
  let pw = clamp(u.b * 1.2 + u.beat * 0.8, 0.0, 1.5) * pick;
  let flw = vec2f(noise(p * 7.0 + vec2f(u.t * 1.5, 0.0)), noise(p * 7.0 + vec2f(9.1, -u.t * 1.3))) - 0.5;
  let mk = spec_mask(p + flw * pw * 0.04, -pw * 0.1);
  var body = mk.x;
  var det = mk.y;
  // caixa: contorno invertido por um instante
  let inv = step(0.6, u.sn * u.glitch);
  det = mix(det, body * (1.0 - det), inv);
  let px = 1.0 / u.res.y;
  let pulse = 1.0 + u.beat * u.zoom * 0.6;
  let bodyc = u.cm.rgb;
  let inb = 1.0;
  // constelação ligada: o corpo cheio apaga para a rede aparecer
  var cst = u.vis[63].y * (1.0 + drop_k() * 0.5);
  let fill = mix(1.0, max(u.vis[63].z, 0.6), clamp(u.vis[63].y, 0.0, 1.0));
  var col = u.cb.rgb;
  col = mix(col, bodyc * (0.85 + 0.3 * u.beat * u.zoom) * fill, body);
  col = mix(col, u.ch.rgb * 0.75, det * u.mix * fill * 0.7);
  // grão escuro
  col += sensor(2.0) * 0.03 * body;

  // cortes (como no vídeo): a cada 0,1–0,3 s um "plano" diferente.
  // 0 tudo, 1 só esqueleto, 2 caixas + esqueleto, 3 uma caixa vazia,
  // 4 fluido numa caixa, 5 preto, 6 só a câmera
  let cut = u.vis[56].y;
  // fora do drop: troca a cada 2 batidas e a câmera fica sempre; no drop: metralhado
  let indrop = drop_k() > 0.25;
  let st = select(floor(u.bc / 2.0), floor(u.t * 7.0) + u.bc * 7.0 + 500.0, indrop);
  var scn = 0u;
  if (hash(vec2f(st, 3.7)) < cut) { scn = 1u + min(u32(hash(vec2f(st, 8.1)) * 6.0), 5u); }
  let camL = select(0.0, 1.0, scn == 0u || scn == 6u || !indrop);
  let boxL = scn == 0u || scn == 2u || scn == 3u || scn == 4u;
  let skL = scn == 0u || scn == 1u || scn == 2u;
  let fluidL = scn == 4u;
  let nbx = i32(u.vis[0].x);
  let selb = select(-1, i32(hash(vec2f(st, 5.5)) * f32(max(nbx, 1))), scn == 3u || scn == 4u);
  col = mix(u.cb.rgb, col, camL);

  let n = i32(u.vis[0].x);
  let real = u.vis[0].z;
  let isolate = u.vis[0].w;
  let q = vec2f(uv.x, 1.0 - uv.y);
  let qp = q * u.res;
  var inside_any = 0.0;
  var over = vec3f(0.0);
  var over_a = 0.0;
  let sc = max(2.0, floor(u.res.y / 200.0));
  for (var i = 0; i < 8; i++) {
    if (i >= n) { break; }
    let b = u.vis[1 + i];
    let mt = u.vis[9 + i];
    let al = mt.z;
    if (al <= 0.01 || !boxL || (selb >= 0 && i != selb)) { continue; }
    let s0 = tex2scr(b.xy);
    let s1 = tex2scr(b.zw);
    let lo0 = min(s0, s1) * u.res;
    let hi0 = max(s0, s1) * u.res;
    let cc = (lo0 + hi0) * 0.5;
    let lo = cc + (lo0 - cc) * 0.7;
    let hi = cc + (hi0 - cc) * 0.7;
    let c = (lo + hi) * 0.5;
    let hs = max((hi - lo) * 0.5, vec2f(1.0));
    let d = abs(qp - c) - hs;
    let sd = length(max(d, vec2f(0.0))) + min(max(d.x, d.y), 0.0);
    let ins = step(sd, 0.0);
    inside_any = max(inside_any, ins * al);
    // longe da borda e fora da caixa: nada a desenhar (o rótulo fica acima, até 9 escalas)
    if (sd > 12.0 && !(qp.y < lo.y && qp.y > lo.y - 10.0 * sc && qp.x > lo.x - 4.0 && qp.x < max(hi.x, lo.x + 80.0 * sc))) { continue; }
    // recheio: troca a cada 8 batidas
    let mode = select(select(0u, 2u, fluidL), 2u, hash(vec2f(mt.w, floor(u.bc / 8.0))) > 0.7 - drop_k() * 0.5);
    if (ins > 0.5) {
      if (mode == 1u) {
        // espelho cinza com trama
        var m = q;
        let cx = (lo.x + hi.x) * 0.5 / u.res.x;
        m.x = cx - abs(m.x - cx);
        let mp = uv_p(vec2f(m.x, 1.0 - m.y));
        let g = lum(src(kal(mp)));
        let tr = 0.75 + 0.25 * step(0.5, fract(FC.x / 3.0)) * step(0.5, fract(FC.y / 3.0));
        col = mix(col, vec3f(smoothstep(0.1, 0.8, g) * tr), al * 0.9);
      } else if (mode == 2u) {
        // fluido colorido só no corpo
        let fl = fluid_rgb(q);
        // com esqueleto, o fluido segue o corpo (tronco e braços); sem, a mancha
        let bm = body_mask(qp);
        let shape = select(body, select(max(bm, body * 0.25), bm, fluidL), bm >= 0.0);
        let k = al * shape * select(clamp(u.solar * (0.6 + drop_k() * 1.2) + u.b * 0.2, 0.0, 1.0), 1.0, fluidL);
        col = mix(col, fl * 0.6, k * inb);
      }
    }
    // borda tremida
    let along = select(qp.x, qp.y, abs(d.x) > abs(d.y)) * px;
    let wob = (noise(vec2f(along * 40.0, u.t * 4.0 + mt.w * 7.0)) - 0.5) * 6.0 * (0.4 + u.glitch + u.sn * 0.5);
    let line = line1(abs(sd + wob), 1.2 * pulse) * al;
    let bc = box_col(mt.w);
    over = mix(over, bc, line);
    over_a = max(over_a, line);
    // rótulo acima
    let org = vec2f(lo.x, u.res.y - lo.y + sc * 2.0);
    var t = 0.0;
    let near_lbl = FC.y >= org.y && FC.y < org.y + 5.0 * sc && FC.x >= org.x && FC.x < org.x + 80.0 * sc;
    if (near_lbl) {
      t = label(org, sc, u32(mt.y));
    }
    if (near_lbl && real > 0.5) {
      let no = org + vec2f(f32(lbl_len(u32(mt.y)) + 1u) * 4.0 * sc, 0.0);
      t = max(t, chr(no, sc, 0u));
      t = max(t, chr(no + vec2f(4.0 * sc, 0.0), sc, 11u));
      t = max(t, num2(no + vec2f(8.0 * sc, 0.0), sc, mt.x * 100.0));
    }
    let iorg = vec2f(hi.x - 46.0 * sc, u.res.y - lo.y - 7.0 * sc);
    if (false && fract(u.t * 0.25 + mt.w * 0.37) < 0.5 && FC.y >= iorg.y && FC.y < iorg.y + 4.0 * sc && FC.x >= iorg.x) {
      t = max(t, label(vec2f(hi.x - 46.0 * sc, u.res.y - lo.y - 7.0 * sc), sc * 0.8, 2u));
    }
    over = mix(over, bc, t * al);
    over_a = max(over_a, t * al);
  }
  cst *= camL;
  if (cst > 0.01 && u.vis[63].w > 0.5) {
    let qp0 = vec2f(uv.x, 1.0 - uv.y) * u.res;
    let cell = u.res.y / 44.0;
    let k = constel(qp0, cell, u.vis[63].x, 0.45 + tension() * 0.2 + drop_k() * 0.25, 1.45 + tension() * 0.3);
    let lc = u.cm.rgb;
    col = mix(col, lc * 1.15, clamp(k.x * cst, 0.0, 1.0));
    // pontos com brilho
    col = mix(col, mix(u.ch.rgb, vec3f(1.0), 0.5), clamp(k.y * cst * (0.8 + u.beat * 0.4), 0.0, 1.0));
    col += u.cm.rgb * k.y * 0.3 * cst;
  }
  // isolar: fora das caixas some
  _ = isolate;

  // fantasma solto: em alguns trechos (4 batidas) o corpo colorido escapa
  // da caixa e desliza para o lado, com um rastro mais fraco
  let gseed = floor(u.bc / 4.0);
  let gfree = hash(vec2f(gseed, 2.2)) < 0.15 + drop_k() * 0.25 && u.vis[0].y > 0.5;
  if (gfree) {
    let dir = select(-1.0, 1.0, hash(vec2f(gseed, 4.4)) > 0.5);
    let ph = fract(u.t * 0.25 + hash(vec2f(gseed, 6.6)));
    let sway = sin(ph * 6.2832);
    for (var e = 0; e < 2; e++) {
      let f = select(1.0, 0.55, e == 1);
      let off = vec2f(dir * (0.05 + 0.12 * (0.5 + 0.5 * sway)), -0.03 * sway) * u.res.y * f;
      let bm = body_mask(qp - off);
      if (bm > 0.0) {
        let gq = q - off / u.res;
        col = mix(col, fluid_rgb(gq) * 0.6, bm * select(0.8, 0.35, e == 1) * clamp(0.6 + u.b * 0.6, 0.0, 1.0));
      }
    }
  }

  // esqueletos
  let nb = select(0, i32(u.vis[0].y), skL);
  for (var c = 0; c < 3; c++) {
    if (c >= nb) { break; }
    let base = 17 + c * 12;
    let bb = u.vis[53 + c];
    let b0 = tex2scr(bb.xy) * u.res;
    let b1 = tex2scr(bb.zw) * u.res;
    let mg = u.res.y * 0.03;
    if (qp.x < min(b0.x, b1.x) - mg || qp.x > max(b0.x, b1.x) + mg || qp.y < min(b0.y, b1.y) - mg || qp.y > max(b0.y, b1.y) + mg) { continue; }
    var sk = 0.0;
    var dots = 0.0;
    var hands = 0.0;
    for (var e = 0; e < 11; e++) {
      var a = 0; var bb = 1;
      switch e {
        case 0: { a = 0; bb = 1; } case 1: { a = 0; bb = 2; } case 2: { a = 2; bb = 4; }
        case 3: { a = 1; bb = 3; } case 4: { a = 3; bb = 5; } case 5: { a = 0; bb = 6; }
        case 6: { a = 1; bb = 7; } case 7: { a = 6; bb = 7; } case 8: { a = 6; bb = 8; }
        case 9: { a = 7; bb = 9; } default: { a = 10; bb = 11; }
      }
      let pa = u.vis[base + a];
      let pb = u.vis[base + bb];
      if (pa.z < 0.3 || pb.z < 0.3) { continue; }
      sk = max(sk, line1(seg(qp, tex2scr(pa.xy) * u.res, tex2scr(pb.xy) * u.res), 1.6 * pulse));
    }
    for (var k = 0; k < 12; k++) {
      let pk = u.vis[base + k];
      if (pk.z < 0.3) { continue; }
      let dd = length(qp - tex2scr(pk.xy) * u.res);
      let r = u.res.y * 0.008 * pulse;
      if (k == 4 || k == 5) {
        hands = max(hands, line1(abs(dd - r * 2.2), 1.5));
      } else {
        dots = max(dots, 1.0 - smoothstep(r * 0.7, r, dd));
      }
    }
    over = mix(over, vec3f(0.95), sk);
    over_a = max(over_a, sk);
    over = mix(over, vec3f(0.2, 0.95, 1.0), dots);
    over_a = max(over_a, dots);
    over = mix(over, vec3f(1.0, 0.35, 0.6), hands);
    over_a = max(over_a, hands);
  }
  col = mix(col, over, over_a);
  col = mix(col, max(col, fbk(uv, 1.0, 0.0) * 0.6), u.trail);
  return col;
}
