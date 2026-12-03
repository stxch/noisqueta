//! Tema Spectral: caixas e esqueletos sobre a câmera no ar.
//!
//! Duas origens de detecção, o mesmo rastreador:
//! - **ornamento** (sem IA): manchas claras grandes do quadro (grade 40×22),
//!   sem número de confiança — não finge ser detecção;
//! - **IA** (`detect.rs`, opcional): caixas de pessoa e pontos do corpo reais.
//!
//! O rastreador associa por sobreposição (IoU), suaviza, apaga caixa perdida
//! em ~0,4 s e entrega tudo empacotado para `ThemeUniforms::vis`.

/// Pontos do corpo usados (subconjunto do COCO): ombro E/D, cotovelo E/D,
/// punho E/D, quadril E/D, joelho E/D, nariz, pescoço (meio dos ombros).
pub const KP: usize = 12;

#[derive(Clone, Copy, Debug)]
pub struct Det {
    /// x0, y0, x1, y1 no quadro da câmera (0..1, y para baixo).
    pub b: [f32; 4],
    pub conf: f32,
    pub kp: Option<[[f32; 3]; KP]>,
}

#[derive(Clone, Debug)]
struct Track {
    id: u32,
    b: [f32; 4],
    conf: f32,
    alpha: f32,
    age: f32,
    kp: Option<[[f32; 3]; KP]>,
    // entre análises (6/s) o esqueleto anda sozinho: alvo previsto pela
    // velocidade da última leitura e o desenhado segue o alvo suave a 60 fps
    rk: Option<[[f32; 3]; KP]>,
    tk: [[f32; 2]; KP],
    vk: [[f32; 2]; KP],
    tb: [f32; 4],
    vb: [f32; 4],
}

#[derive(Default)]
pub struct Vision {
    /// Máscara do corpo 96×54 (coordenadas da câmera) em bits, para a constelação.
    pub bits: Vec<u32>,
    pub mask_ok: bool,
    /// Luz média do último quadro analisado (o shader apaga o que está abaixo).
    pub mean: f32,
    tracks: Vec<Track>,
    next_id: u32,
    grid: Vec<f32>,
    seen: Vec<i32>,
    stack: Vec<usize>,
}

fn iou(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    let ix = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
    let iy = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
    let i = ix * iy;
    let u = (a[2] - a[0]) * (a[3] - a[1]) + (b[2] - b[0]) * (b[3] - b[1]) - i;
    if u > 0.0 { i / u } else { 0.0 }
}

fn hash(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65535.0
}

pub const MW: usize = 96;
pub const MH: usize = 54;
const GW: usize = 40;
const GH: usize = 22;

impl Vision {
    /// Manchas claras grandes do quadro (sem IA). RGBA ou NV12.
    pub fn ornament(&mut self, buf: &[u8], w: u32, h: u32, nv12: bool, out: &mut Vec<Det>) {
        out.clear();
        let (w, h) = (w as usize, h as usize);
        if w < GW || h < GH || buf.len() < if nv12 { w * h } else { w * h * 4 } {
            return;
        }
        let lum = |x: usize, y: usize| -> f32 {
            if nv12 {
                ((buf[y * w + x] as f32 - 16.0) / 219.0).clamp(0.0, 1.0)
            } else {
                let o = (y * w + x) * 4;
                (0.299 * buf[o] as f32 + 0.587 * buf[o + 1] as f32 + 0.114 * buf[o + 2] as f32) / 255.0
            }
        };
        self.grid.clear();
        let mut mean = 0.0;
        for gy in 0..GH {
            for gx in 0..GW {
                // 4 amostras por célula
                let (cw, ch) = (w / GW, h / GH);
                let (x0, y0) = (gx * cw, gy * ch);
                let l = (lum(x0 + cw / 4, y0 + ch / 4) + lum(x0 + 3 * cw / 4, y0 + ch / 4) + lum(x0 + cw / 4, y0 + 3 * ch / 4) + lum(x0 + 3 * cw / 4, y0 + 3 * ch / 4)) * 0.25;
                self.grid.push(l);
                mean += l;
            }
        }
        mean /= (GW * GH) as f32;
        self.mean = mean;
        let th = (mean * 1.6).max(0.14);
        self.seen.clear();
        self.seen.resize(GW * GH, -1);
        let mut comp = 0;
        for start in 0..GW * GH {
            if self.seen[start] >= 0 || self.grid[start] < th {
                continue;
            }
            let (mut x0, mut y0, mut x1, mut y1, mut area) = (GW, GH, 0, 0, 0);
            self.stack.clear();
            self.stack.push(start);
            self.seen[start] = comp;
            while let Some(i) = self.stack.pop() {
                let (x, y) = (i % GW, i / GW);
                area += 1;
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
                let mut push = |j: usize| {
                    if self.seen[j] < 0 && self.grid[j] >= th {
                        self.seen[j] = comp;
                        self.stack.push(j);
                    }
                };
                if x > 0 { push(i - 1); }
                if x + 1 < GW { push(i + 1); }
                if y > 0 { push(i - GW); }
                if y + 1 < GH { push(i + GW); }
            }
            comp += 1;
            // pessoa: mancha com algum tamanho, mais alta que um risco, não a tela inteira
            let (bw, bh) = (x1 + 1 - x0, y1 + 1 - y0);
            if area >= 5 && bh >= 3 && bw <= GW * 2 / 3 && bh <= GH - 1 {
                let b = [(x0 as f32 - 0.4) / GW as f32, (y0 as f32 - 0.4) / GH as f32, (x1 as f32 + 1.4) / GW as f32, (y1 as f32 + 1.4) / GH as f32];
                out.push(Det { b: b.map(|v| v.clamp(0.0, 1.0)), conf: 0.0, kp: None });
            }
        }
        out.sort_by(|a, b| {
            let ar = |d: &Det| (d.b[2] - d.b[0]) * (d.b[3] - d.b[1]);
            ar(b).total_cmp(&ar(a))
        });
        out.truncate(6);
    }

    /// Um passo do rastreador. `fresh` = chegaram detecções novas neste quadro.
    pub fn update(&mut self, dets: &[Det], fresh: bool, dt: f32, ttl: f32) {
        if fresh {
            let mut used = [false; 16];
            for d in dets.iter().take(16) {
                let best = self
                    .tracks
                    .iter_mut()
                    .enumerate()
                    .filter(|(i, _)| !used[*i])
                    .map(|(i, t)| (i, iou(&t.b, &d.b)))
                    .filter(|(_, v)| *v > 0.15)
                    .max_by(|a, b| a.1.total_cmp(&b.1));
                match best {
                    Some((i, _)) => {
                        used[i] = true;
                        let t = &mut self.tracks[i];
                        let gap = (t.age + dt).clamp(0.05, 0.5);
                        for k in 0..4 {
                            let v = ((d.b[k] - t.tb[k]) / gap).clamp(-1.5, 1.5);
                            t.vb[k] += (v - t.vb[k]) * 0.5;
                            t.tb[k] = d.b[k];
                        }
                        t.conf = d.conf;
                        t.age = 0.0;
                        match (t.rk, d.kp) {
                            (Some(a), Some(b)) => {
                                for k in 0..KP {
                                    for c in 0..2 {
                                        // ponto que pulou longe (erro da IA): sem velocidade
                                        let v = (b[k][c] - a[k][c]) / gap;
                                        let v = if v.abs() > 2.0 || b[k][2] < 0.3 { 0.0 } else { v };
                                        t.vk[k][c] += (v - t.vk[k][c]) * 0.5;
                                        t.tk[k][c] = b[k][c];
                                    }
                                }
                                let mut kp = t.kp.unwrap_or(b);
                                for k in 0..KP {
                                    kp[k][2] = b[k][2];
                                }
                                t.kp = Some(kp);
                            }
                            (_, Some(b)) => {
                                for k in 0..KP {
                                    t.tk[k] = [b[k][0], b[k][1]];
                                    t.vk[k] = [0.0; 2];
                                }
                                t.kp = Some(b);
                            }
                            _ => t.kp = None,
                        }
                        t.rk = d.kp;
                    }
                    None if self.tracks.len() < 8 => {
                        self.next_id = self.next_id.wrapping_add(1);
                        let mut tk = [[0.0; 2]; KP];
                        if let Some(k) = &d.kp {
                            for i in 0..KP {
                                tk[i] = [k[i][0], k[i][1]];
                            }
                        }
                        self.tracks.push(Track { id: self.next_id, b: d.b, conf: d.conf, alpha: 0.0, age: 0.0, kp: d.kp, rk: d.kp, tk, vk: [[0.0; 2]; KP], tb: d.b, vb: [0.0; 4] });
                        if used.len() > self.tracks.len() - 1 {
                            used[self.tracks.len() - 1] = true;
                        }
                    }
                    None => {}
                }
            }
            for (i, t) in self.tracks.iter_mut().enumerate() {
                if i < 16 && !used[i] {
                    t.age += dt;
                }
            }
        } else {
            for t in &mut self.tracks {
                t.age += dt;
            }
        }
        // previsão (até 0,3 s depois da leitura) + perseguição suave
        let follow = 1.0 - (-dt * 16.0).exp();
        for t in &mut self.tracks {
            if t.age < 0.3 {
                for k in 0..4 {
                    t.tb[k] += t.vb[k] * dt;
                }
                for k in 0..KP {
                    t.tk[k][0] += t.vk[k][0] * dt;
                    t.tk[k][1] += t.vk[k][1] * dt;
                }
            }
            for k in 0..4 {
                t.b[k] += (t.tb[k] - t.b[k]) * follow;
            }
            if let Some(kp) = &mut t.kp {
                for k in 0..KP {
                    kp[k][0] += (t.tk[k][0] - kp[k][0]) * follow;
                    kp[k][1] += (t.tk[k][1] - kp[k][1]) * follow;
                }
            }
        }
        for t in &mut self.tracks {
            let target = if t.age < ttl * 0.5 { 1.0 } else { 0.0 };
            t.alpha += (target - t.alpha) * (dt * 10.0).min(1.0);
        }
        self.tracks.retain(|t| t.age < ttl);
    }

    /// Máscara do corpo para a constelação: pelo esqueleto (tronco, braços,
    /// pernas, cabeça) quando houver; senão, onde o quadro é mais claro que a
    /// média. `frame` = (buf, w, h, nv12) da câmera no ar.
    pub fn build_mask(&mut self, frame: Option<(&[u8], u32, u32, bool)>) {
        self.bits.clear();
        self.bits.resize(MW * MH / 32, 0);
        self.mask_ok = false;
        let Some((buf, w, h, nv12)) = frame else { return };
        let (wf, hf) = (w as f32, h as f32);
        let bodies: Vec<&[[f32; 3]; KP]> = self.tracks.iter().filter(|t| t.alpha > 0.3).filter_map(|t| t.kp.as_ref()).collect();
        let set = |x: usize, y: usize, bits: &mut Vec<u32>| {
            let i = y * MW + x;
            bits[i / 32] |= 1 << (i % 32);
        };
        if !bodies.is_empty() {
            // cápsulas em pixels da câmera
            let px = |p: [f32; 3]| (p[0] * wf, p[1] * hf);
            let seg = |q: (f32, f32), a: (f32, f32), b: (f32, f32)| {
                let (abx, aby) = (b.0 - a.0, b.1 - a.1);
                let t = (((q.0 - a.0) * abx + (q.1 - a.1) * aby) / (abx * abx + aby * aby).max(1e-6)).clamp(0.0, 1.0);
                ((q.0 - a.0 - abx * t).powi(2) + (q.1 - a.1 - aby * t).powi(2)).sqrt()
            };
            for y in 0..MH {
                for x in 0..MW {
                    let q = ((x as f32 + 0.5) / MW as f32 * wf, (y as f32 + 0.5) / MH as f32 * hf);
                    let inside = bodies.iter().any(|k| {
                        let ok = |p: [f32; 3]| p[2] >= 0.3;
                        let (ls, rs) = (k[0], k[1]);
                        if !ok(ls) || !ok(rs) {
                            return false;
                        }
                        let (a, b) = (px(ls), px(rs));
                        let w = ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt().max(4.0);
                        let down = |p: (f32, f32)| (p.0, p.1 + w * 1.3);
                        let c3 = if ok(k[7]) { px(k[7]) } else { down(b) };
                        let c4 = if ok(k[6]) { px(k[6]) } else { down(a) };
                        let top = ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
                        let bot = ((c3.0 + c4.0) * 0.5, (c3.1 + c4.1) * 0.5);
                        // tronco: começa um pouco abaixo dos ombros (a ponta redonda não sobe na parede)
                        let top2 = (top.0, top.1 + w * 0.3);
                        if seg(q, top2, bot) < w * 0.45 || seg(q, a, b) < w * 0.15 {
                            return true;
                        }
                        if ok(k[10]) {
                            let hc = px(k[10]);
                            if ((q.0 - hc.0).powi(2) + (q.1 - hc.1).powi(2)).sqrt() < w * 0.4 || seg(q, hc, top) < w * 0.18 {
                                return true;
                            }
                        }
                        for s in 0..2 {
                            let (sh, el, wr, hp, kn) = (k[s], k[2 + s], k[4 + s], k[6 + s], k[8 + s]);
                            if ok(el) && (seg(q, px(sh), px(el)) < w * 0.2 || (ok(wr) && seg(q, px(el), px(wr)) < w * 0.18)) {
                                return true;
                            }
                            if ok(hp) && ok(kn) && seg(q, px(hp), px(kn)) < w * 0.25 {
                                return true;
                            }
                        }
                        false
                    });
                    if inside {
                        set(x, y, &mut self.bits);
                    }
                }
            }
        } else {
            let (wu, hu) = (w as usize, h as usize);
            if wu < MW || hu < MH || buf.len() < if nv12 { wu * hu } else { wu * hu * 4 } {
                return;
            }
            let th = (self.mean * 1.15 + 0.06).max(0.12);
            for y in 0..MH {
                for x in 0..MW {
                    let (sx, sy) = ((x * 2 + 1) * wu / (MW * 2), (y * 2 + 1) * hu / (MH * 2));
                    let l = if nv12 {
                        ((buf[sy * wu + sx] as f32 - 16.0) / 219.0).clamp(0.0, 1.0)
                    } else {
                        let o = (sy * wu + sx) * 4;
                        (0.299 * buf[o] as f32 + 0.587 * buf[o + 1] as f32 + 0.114 * buf[o + 2] as f32) / 255.0
                    };
                    if l >= th {
                        set(x, y, &mut self.bits);
                    }
                }
            }
        }
        self.mask_ok = true;
    }

    pub fn clear(&mut self) {
        self.tracks.clear();
    }

    /// Empacota para `ThemeUniforms::vis`.
    /// `density` 0..1 = quantas caixas aparecem (intermitência por 4 batidas);
    /// `boxes`/`skeleton` ligam cada camada; `isolate` 0..1 apaga fora das caixas.
    pub fn pack(&self, real: bool, density: f32, boxes: bool, skeleton: bool, isolate: f32, beat_count: u32) -> [[f32; 4]; 128] {
        let mut v = [[0.0f32; 4]; 128];
        // papel: DJ = a caixa mais central e baixa (atrás da mesa), uma só
        let dj = self
            .tracks
            .iter()
            .max_by(|a, b| {
                let s = |t: &Track| -((t.b[0] + t.b[2]) * 0.5 - 0.5).abs() + t.b[3] * 0.3 + (t.b[2] - t.b[0]) * (t.b[3] - t.b[1]);
                s(a).total_cmp(&s(b))
            })
            .map(|t| t.id);
        let phase = beat_count / 4;
        let mut n = 0;
        let mut nb = 0;
        for t in &self.tracks {
            let shown = boxes && hash(t.id, phase) < density;
            if shown && n < 8 {
                v[1 + n] = t.b;
                v[9 + n] = [t.conf, if Some(t.id) == dj { 1.0 } else { 0.0 }, t.alpha, (t.id % 97) as f32];
                n += 1;
            }
            if skeleton && nb < 3 {
                if let Some(kp) = &t.kp {
                    let mut bb = [1.0f32, 1.0, 0.0, 0.0];
                    for (k, p) in kp.iter().enumerate() {
                        v[17 + nb * KP + k] = [p[0], p[1], p[2] * t.alpha, 0.0];
                        if p[2] >= 0.3 {
                            bb = [bb[0].min(p[0]), bb[1].min(p[1]), bb[2].max(p[0]), bb[3].max(p[1])];
                        }
                    }
                    // caixa dos pontos (o shader pula o resto da tela)
                    v[53 + nb] = bb;
                    nb += 1;
                }
            }
        }
        v[63] = [self.mean, 0.0, 0.0, if self.mask_ok { 1.0 } else { 0.0 }];
        if self.mask_ok {
            // 24 bits por número (inteiro exato no f32; padrões de bits crus viram
            // denormais e o driver zera)
            let bit = |i: usize| (self.bits[i / 32] >> (i % 32)) & 1;
            for c in 0..(MW * MH).div_ceil(24) {
                let mut n = 0u32;
                for k in 0..24 {
                    let i = c * 24 + k;
                    if i < MW * MH {
                        n |= bit(i) << k;
                    }
                }
                v[64 + c / 4][c % 4] = n as f32;
            }
        }
        v[0] = [n as f32, nb as f32, if real { 1.0 } else { 0.0 }, isolate];
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ornamento_acha_mancha_e_rastreia() {
        // quadro escuro 320×180 com um "corpo" claro à direita
        let (w, h) = (320u32, 180u32);
        let mut buf = vec![10u8; (w * h * 4) as usize];
        for y in 40..170 {
            for x in 200..260 {
                let o = ((y * w + x) * 4) as usize;
                buf[o..o + 3].copy_from_slice(&[200, 200, 220]);
            }
        }
        let mut v = Vision::default();
        let mut d = Vec::new();
        v.ornament(&buf, w, h, false, &mut d);
        assert_eq!(d.len(), 1);
        let b = d[0].b;
        assert!(b[0] < 200.0 / 320.0 && b[2] > 260.0 / 320.0 && b[1] < 0.25 && b[3] > 0.9, "{b:?}");
        for _ in 0..10 {
            v.update(&d, true, 1.0 / 30.0, 0.4);
        }
        let p = v.pack(false, 1.0, true, true, 0.0, 0);
        assert_eq!(p[0][0], 1.0);
        assert!(p[9][2] > 0.9, "alfa sobe");
        assert_eq!(p[9][1], 1.0, "a única caixa é o DJ");
        // some depois do TTL
        for _ in 0..20 {
            v.update(&[], true, 1.0 / 30.0, 0.4);
        }
        assert_eq!(v.pack(false, 1.0, true, true, 0.0, 0)[0][0], 0.0);
    }
}

#[cfg(test)]
mod mask_tests {
    use super::*;
    #[test]
    fn mascara_do_esqueleto_fica_no_corpo() {
        let mut v = Vision::default();
        let pt = |x: f32, y: f32| [x, y, 0.9];
        let kp = [pt(0.4, 0.4), pt(0.6, 0.4), pt(0.35, 0.55), pt(0.65, 0.55), pt(0.33, 0.7), pt(0.67, 0.7), pt(0.45, 0.75), pt(0.55, 0.75), pt(0.45, 0.9), pt(0.55, 0.9), pt(0.5, 0.25), pt(0.5, 0.4)];
        let d = [Det { b: [0.3, 0.2, 0.7, 1.0], conf: 0.9, kp: Some(kp) }];
        for _ in 0..10 {
            v.update(&d, true, 1.0 / 30.0, 0.5);
        }
        let buf = vec![0u8; 320 * 180 * 4];
        v.build_mask(Some((&buf, 320, 180, false)));
        let bit = |x: usize, y: usize| (v.bits[(y * MW + x) / 32] >> ((y * MW + x) % 32)) & 1;
        let mut s = String::new();
        for y in (0..MH).step_by(3) {
            for x in (0..MW).step_by(2) {
                s.push(if bit(x, y) == 1 { '#' } else { '.' });
            }
            s.push('\n');
        }
        println!("{s}");
        assert_eq!(bit(MW / 2, MH * 6 / 10), 1, "tronco");
        assert_eq!(bit(2, MH / 2), 0, "borda esquerda vazia");
        assert_eq!(bit(MW - 3, MH / 2), 0, "borda direita vazia");
    }
}

#[cfg(test)]
mod fluido {
    use super::*;

    // pessoa andando para a direita a 0,3/s; IA a 6/s, tela a 60 fps:
    // entre leituras o esqueleto precisa continuar andando (sem degraus)
    #[test]
    fn esqueleto_anda_entre_leituras() {
        let mut v = Vision::default();
        let det = |x: f32| {
            let kp = [[x, 0.4, 0.9]; KP];
            Det { b: [x - 0.1, 0.2, x + 0.1, 0.9], conf: 0.9, kp: Some(kp) }
        };
        let dt = 1.0 / 60.0;
        let mut last = 0.0;
        let mut steps = Vec::new();
        for f in 0..120 {
            let t = f as f32 * dt;
            let fresh = f % 10 == 0;
            let d = [det(0.3 + 0.3 * t)];
            v.update(if fresh { &d } else { &[] }, fresh, dt, 0.45);
            let x = v.tracks[0].kp.unwrap()[0][0];
            if f > 30 {
                steps.push(x - last);
                // atraso pequeno em relação à posição real
                assert!((0.3 + 0.3 * t - x).abs() < 0.03, "f{f}: {x}");
            }
            last = x;
        }
        // nenhum quadro parado nem salto grande
        let max = steps.iter().cloned().fold(0.0f32, f32::max);
        let min = steps.iter().cloned().fold(1.0f32, f32::min);
        assert!(min > 0.0005 && max < 0.02, "min {min} max {max}");
    }
}
