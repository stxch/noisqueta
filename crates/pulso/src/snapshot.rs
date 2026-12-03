//! `pulso --snapshot`: renderiza um quadro com tempo, sinais e imagem fixos e
//! salva em PNG, para comparar lado a lado com a versão web
//! (`tools/ref-web.html` com os mesmos valores).
//!
//! Exemplo:
//! pulso --snapshot --theme xerox --image refs/ref-01.jpg --size 1280x720
//!       --t 12.5 --b 0.8 --m 0.4 --h 0.6 --beat 1 --sn 0 --out snapshots/xerox.png

use anyhow::{anyhow, Context, Result};
use pulso_core::{Params, Signals, ThemeId};
use pulso_render::{headless_device, Frame, Renderer, SafetyFrame, TrFrame};

pub struct Snap {
    pub theme: ThemeId,
    pub image: Option<String>,
    pub w: u32,
    pub h: u32,
    pub t: f32,
    pub sig: Signals,
    pub hue: f32,
    pub rot: f32,
    pub frames: u32,
    /// Segundos desde o drop (temas de câmera; 1e4 = nenhum).
    pub drop_age: f32,
    /// Lente: tipo, intensidade, dinamismo; e segundos desde o corte.
    pub lens: [f32; 4],
    pub cut_age: f32,
    /// Sobe a imagem como NV12 (testa a câmera em NV12 sem ligar webcam).
    pub nv12: bool,
    /// Transição com o tema antigo congelado (mede o custo).
    pub freeze: bool,
    pub out: String,
    /// Transição: tema antigo, modo 0–8 e progresso linear 0..1.
    pub from: Option<ThemeId>,
    pub mode: u8,
    pub p: f32,
    /// Estado da FLX4 para o passe final (`--ms "a1=1,p1=2,..."`).
    pub ms: pulso_midi::Ms,
}

/// Lê `--ms`: chaves com os nomes do `MS` do web.
fn parse_ms(s: &str, ms: &mut pulso_midi::Ms) -> Result<()> {
    for kv in s.split(',').filter(|x| !x.is_empty()) {
        let (k, v) = kv.split_once('=').ok_or_else(|| anyhow!("--ms: use chave=valor"))?;
        let v: f32 = v.parse().with_context(|| format!("--ms {k}"))?;
        match k {
            "filt" => ms.filt = v,
            "tens" => ms.tens = v,
            "int" => ms.int = v,
            "boom" => ms.boom = v,
            "hit" => ms.hit = v,
            "rot" => ms.rot = v,
            "rad" => ms.rad = v,
            "hueJ" => ms.hue_j = v,
            "mirX" => ms.mir_x = v > 0.5,
            "mirY" => ms.mir_y = v > 0.5,
            "p1" => ms.p1 = v as u8,
            "a1" => ms.a1 = v,
            "fxType" => ms.fx.kind = v as u8,
            "fxA" => ms.fx.a = v,
            "rate" => ms.rate = v,
            "blackS" => ms.black_s = v,
            "offX" => ms.off_x = v,
            "trimC" => ms.trim_c = v,
            "grainB" => ms.grain_b = v,
            _ => return Err(anyhow!("--ms: chave desconhecida {k}")),
        }
    }
    Ok(())
}

pub fn parse(args: &[String]) -> Result<Snap> {
    let mut s = Snap {
        theme: ThemeId::Xerox,
        image: None,
        w: 1280,
        h: 720,
        t: 12.5,
        sig: Signals::default(),
        hue: 0.0,
        rot: 0.0,
        frames: 30,
        drop_age: 1.0e4,
        lens: [0.0; 4],
        cut_age: 1.0e4,
        nv12: false,
        freeze: false,
        out: "snapshots/snapshot.png".into(),
        from: None,
        mode: 0,
        p: 0.5,
        ms: pulso_midi::Ms::default(),
    };
    let mut it = args.iter();
    while let Some(k) = it.next() {
        let mut v = || it.next().cloned().ok_or_else(|| anyhow!("faltou o valor de {k}"));
        let f = |x: String| x.parse::<f32>().with_context(|| format!("número inválido: {x}"));
        match k.as_str() {
            "--theme" => {
                let x = v()?;
                s.theme = ThemeId::from_key(&x).ok_or_else(|| anyhow!("tema desconhecido: {x}"))?;
            }
            "--image" => s.image = Some(v()?),
            "--size" => {
                let x = v()?;
                let (a, b) = x.split_once('x').ok_or_else(|| anyhow!("use --size LxA"))?;
                s.w = a.parse()?;
                s.h = b.parse()?;
            }
            "--t" => s.t = f(v()?)?,
            "--b" => s.sig.bass = f(v()?)?,
            "--m" => s.sig.mid = f(v()?)?,
            "--h" => s.sig.high = f(v()?)?,
            "--beat" => s.sig.beat = f(v()?)?,
            "--sn" => s.sig.sn = f(v()?)?,
            "--sc" => s.sig.sn_count = v()?.parse()?,
            "--bc" => s.sig.beat_count = v()?.parse()?,
            "--hue" => s.hue = f(v()?)?,
            "--rot" => s.rot = f(v()?)?,
            "--frames" => s.frames = v()?.parse()?,
            "--tens" => s.sig.tension = f(v()?)?,
            "--drop" => s.drop_age = f(v()?)?,
            "--cut" => s.cut_age = f(v()?)?,
            "--nv12" => s.nv12 = true,
            "--congelar" => s.freeze = true,
            "--lens" => {
                let x = v()?;
                for (i, n) in x.split(',').take(3).enumerate() {
                    s.lens[i] = f(n.to_string())?;
                }
            }
            "--out" => s.out = v()?,
            "--from" => {
                let x = v()?;
                s.from = Some(ThemeId::from_key(&x).ok_or_else(|| anyhow!("tema desconhecido: {x}"))?);
            }
            "--mode" => s.mode = v()?.parse()?,
            "--p" => s.p = f(v()?)?,
            "--ms" => parse_ms(&v()?, &mut s.ms)?,
            _ => return Err(anyhow!("opção desconhecida: {k}")),
        }
    }
    Ok(s)
}

/// `pulso --compare a.png b.png [diff.png]`: diferença média por canal (0–255),
/// % de pixels que mudam mais de 32 e diferença das imagens reduzidas (forma geral,
/// sem o grão aleatório). Grava a imagem da diferença se pedida.
pub fn compare(args: &[String]) -> Result<()> {
    let (a, b) = match args {
        [a, b, ..] => (a, b),
        _ => return Err(anyhow!("uso: pulso --compare a.png b.png [diff.png]")),
    };
    let ia = image::open(a).with_context(|| a.clone())?.to_rgb8();
    let ib = image::open(b).with_context(|| b.clone())?.to_rgb8();
    if ia.dimensions() != ib.dimensions() {
        return Err(anyhow!("tamanhos diferentes: {:?} x {:?}", ia.dimensions(), ib.dimensions()));
    }
    let (w, h) = ia.dimensions();
    let mut sum = 0u64;
    let mut big = 0u64;
    let mut diff = image::RgbImage::new(w, h);
    for (x, y, pa) in ia.enumerate_pixels() {
        let pb = ib.get_pixel(x, y);
        let d = [0, 1, 2].map(|i| (pa[i] as i32 - pb[i] as i32).unsigned_abs() as u8);
        sum += d.iter().map(|&v| v as u64).sum::<u64>();
        if d.iter().any(|&v| v > 32) {
            big += 1;
        }
        diff.put_pixel(x, y, image::Rgb(d));
    }
    let n = (w * h) as f64;
    // forma geral: reduz para 1/16 e compara (o grão estocástico some na média)
    let sa = image::imageops::resize(&ia, w / 16, h / 16, image::imageops::FilterType::Triangle);
    let sb = image::imageops::resize(&ib, w / 16, h / 16, image::imageops::FilterType::Triangle);
    let coarse: f64 = sa.pixels().zip(sb.pixels()).map(|(p, q)| (0..3).map(|i| (p[i] as f64 - q[i] as f64).abs()).sum::<f64>()).sum::<f64>()
        / (sa.width() * sa.height() * 3) as f64;
    println!("diferença média por canal: {:.2} / 255", sum as f64 / (n * 3.0));
    println!("pixels com diferença > 32: {:.2}%", big as f64 / n * 100.0);
    println!("diferença da forma geral (1/16): {coarse:.2} / 255");
    if let Some(out) = args.get(2) {
        diff.save(out)?;
        println!("diferença salva em {out}");
    }
    Ok(())
}

pub fn run(args: &[String]) -> Result<()> {
    let s = parse(args)?;
    let (device, queue, info) = headless_device()?;
    println!("GPU: {} ({:?})", info.name, info.backend);
    let mut r = Renderer::new(device, queue, s.w, s.h)?;
    if !r.has_theme(s.theme) {
        return Err(anyhow!("o tema {} ainda não foi portado", s.theme.key()));
    }
    if let Some(path) = &s.image {
        let img = image::open(path).with_context(|| format!("abrir {path}"))?.to_rgba8();
        if s.nv12 {
            let (w, h) = (img.width() / 2 * 2, img.height() / 2 * 2);
            r.set_media_nv12(w, h, &rgba_to_nv12(img.as_raw(), img.width(), w, h));
        } else {
            r.set_media_rgba(img.width(), img.height(), img.as_raw());
        }
    }
    let p = Params::default().params_of(s.theme);
    let vis = crate::vis::Vis { t: s.t, hue: s.hue, rot: s.rot, ..Default::default() };
    let tr = s.from.map(|from| {
        let x = s.p.clamp(0.0, 1.0);
        TrFrame {
            from,
            from_tu: vis.theme_uniforms(&s.sig, &Params::default().params_of(from), false, 0.0),
            mode: s.mode.min(11),
            p: x * x * (3.0 - 2.0 * x),
            t: s.t % 3600.0,
            beat: s.sig.beat,
            c: [&p.c_b, &p.c_m, &p.c_h].map(|h| {
                let v = pulso_core::hex_rgb(h);
                [v[0], v[1], v[2], 1.0]
            }),
            freeze_old: s.freeze,
        }
    });
    let mut tu = vis.theme_uniforms(&s.sig, &p, false, 0.0);
    tu.lens = s.lens;
    tu.ext = [s.sig.tension, s.drop_age, s.cut_age, 23.0 * 3600.0 + 41.0 * 60.0 + 7.0];
    tu.ext2 = [26.0, 11.0, 30.0, 0.0];
    if s.theme == pulso_core::ThemeId::Spectral {
        // caixas pelas manchas da própria imagem; --ms não se aplica aqui.
        // Esqueleto de demonstração na maior caixa (só para conferir o desenho).
        if let Some(path) = &s.image {
            let img = image::open(path)?.to_rgba8();
            let mut v = crate::vision::Vision::default();
            let mut d = Vec::new();
            v.ornament(img.as_raw(), img.width(), img.height(), false, &mut d);
            let ia = std::env::var("NOISQUETA_IA").ok();
            if let Some(dir) = &ia {
                // detecção real (pulso --snapshot … com NOISQUETA_IA=<pasta dos modelos>)
                let det = crate::detect::Detector::start(dir.into(), 30.0, false);
                let t0 = std::time::Instant::now();
                while det.with_output(|o| o.seq) == 0 && t0.elapsed().as_secs() < 60 {
                    if let Some(e) = det.with_output(|o| o.err.clone()) {
                        return Err(anyhow!(e));
                    }
                    det.offer(img.as_raw(), img.width(), img.height(), false);
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                d = det.with_output(|o| o.dets.clone());
            }
            if let Some(b) = d.first().map(|x| x.b).filter(|_| ia.is_none()) {
                let (cx, w, y0, h) = ((b[0] + b[2]) * 0.5, b[2] - b[0], b[1], b[3] - b[1]);
                let pt = |x: f32, y: f32| [cx + x * w, y0 + y * h, 0.9];
                d[0].kp = Some([pt(-0.25, 0.25), pt(0.25, 0.25), pt(-0.35, 0.45), pt(0.35, 0.45), pt(-0.2, 0.6), pt(0.3, 0.62), pt(-0.15, 0.7), pt(0.15, 0.7), pt(-0.15, 0.85), pt(0.15, 0.85), pt(0.0, 0.1), pt(0.0, 0.22)]);
                d[0].conf = 0.86;
            }
            for _ in 0..12 {
                v.update(&d, true, 1.0 / 30.0, 0.8);
            }
            if ia.is_none() {
                for x in &mut d {
                    x.kp = None;
                }
                for _ in 0..12 {
                    v.update(&d, true, 1.0 / 30.0, 0.8);
                }
            }
            v.build_mask(Some((img.as_raw(), img.width(), img.height(), false)));
            tu.vis = v.pack(ia.is_some(), 1.0, true, true, 0.0, s.sig.beat_count);
            let sp = pulso_core::params::SpectralConfig::default();
            let env = |k: &str, d: f32| std::env::var(k).ok().and_then(|x| x.parse().ok()).unwrap_or(d);
            tu.vis[63][1] = env("NOISQUETA_CONSTEL", sp.constelacao);
            tu.vis[63][2] = env("NOISQUETA_CORPO", sp.corpo);
            tu.vis[56][1] = env("NOISQUETA_CORTES", sp.cortes);
            tu.vis[56][0] = env("NOISQUETA_INVERTER", if sp.inverter { 1.0 } else { 0.0 });
            if env("NOISQUETA_CAIXAS", 1.0) < 0.5 {
                tu.vis[0][0] = 0.0;
            }
        }
    }
    let frame = Frame { theme: s.theme, tu, ou: vis.out_uniforms(&s.sig, &p, &s.ms), tr, safety: SafetyFrame::default() };
    // vários quadros congelados: o rastro (feedback) converge como no web congelado
    let t0 = std::time::Instant::now();
    for _ in 0..s.frames.max(1) {
        let mut enc = r.device().create_command_encoder(&Default::default());
        r.render(&mut enc, &frame);
        r.queue().submit([enc.finish()]);
    }
    let rgba = r.read_final()?;
    if s.frames >= 100 {
        let ms = t0.elapsed().as_secs_f64() * 1000.0 / s.frames as f64;
        println!("{}: {ms:.2} ms por quadro na GPU ({:.0} quadros/s possíveis) a {}×{}", s.theme.key(), 1000.0 / ms, s.w, s.h);
    }
    let img = image::RgbaImage::from_raw(s.w, s.h, rgba).ok_or_else(|| anyhow!("tamanho do quadro"))?;
    if let Some(dir) = std::path::Path::new(&s.out).parent() {
        std::fs::create_dir_all(dir).ok();
    }
    img.save(&s.out).with_context(|| format!("salvar {}", s.out))?;
    println!("salvo: {}", s.out);
    Ok(())
}

/// Room Mapping, Fase 0: custo de projetar o quadro em 1, 3 e 6 superfícies
/// com perspectiva + segundo limitador de flash, a 1080p, com uma imagem de
/// câmera e o tema Analógico (pesado).
pub fn poc_mapping() -> Result<()> {
    let (device, queue, info) = headless_device()?;
    println!("GPU: {} ({:?})", info.name, info.backend);
    let mut r = Renderer::new(device, queue, 1920, 1080)?;
    let img = image::RgbaImage::from_pixel(1280, 720, image::Rgba([90, 70, 110, 255]));
    r.set_media_rgba(1280, 720, img.as_raw());
    let vis = crate::vis::Vis { t: 3.0, ..Default::default() };
    let sig = pulso_core::Signals { bass: 0.6, mid: 0.5, high: 0.4, beat: 0.5, ..Default::default() };
    for theme in [ThemeId::Xerox, ThemeId::Analog] {
        let p = Params::default().params_of(theme);
        let frame = Frame { theme, tu: vis.theme_uniforms(&sig, &p, false, 0.0), ou: vis.out_uniforms(&sig, &p, &pulso_midi::Ms::default()), tr: None, safety: SafetyFrame::default() };
        for n in [1usize, 3, 6] {
            let (off, on) = pulso_render::poc_mapping::bench(&mut r, &frame, n, 60)?;
            println!("{:<7} {n} superfície(s): sem mapping {off:.2} ms · com mapping {on:.2} ms · custo {:.2} ms por quadro", theme.key(), on - off);
        }
    }
    Ok(())
}

/// `pulso --mapping-png <imagem> <saida-prefixo>`: projeção do Room Mapping
/// (3 superfícies em perspectiva + 1 máscara) numa textura fora da tela, com
/// e sem o modo de edição. Confere o mapper sem precisar de projetor.
pub fn mapping_png(args: &[String]) -> Result<()> {
    let (img_path, out) = match args {
        [a, b, ..] => (a.clone(), b.clone()),
        _ => return Err(anyhow!("uso: pulso --mapping-png <imagem> <saida-prefixo>")),
    };
    let (device, queue, _) = headless_device()?;
    let mut r = Renderer::new(device.clone(), queue, 1280, 720)?;
    let img = image::open(&img_path)?.to_rgba8();
    r.set_media_rgba(img.width(), img.height(), img.as_raw());
    let vis = crate::vis::Vis { t: 3.0, ..Default::default() };
    let sig = pulso_core::Signals { bass: 0.4, ..Default::default() };
    let p = Params::default().params_of(ThemeId::Noite);
    let frame = Frame { theme: ThemeId::Noite, tu: vis.theme_uniforms(&sig, &p, false, 0.0), ou: vis.out_uniforms(&sig, &p, &pulso_midi::Ms::default()), tr: None, safety: SafetyFrame::default() };
    for _ in 0..20 {
        let mut enc = r.device().create_command_encoder(&Default::default());
        r.render(&mut enc, &frame);
        r.queue().submit([enc.finish()]);
    }
    let (w, h) = (1280u32, 720u32);
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("proj"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: pulso_render::FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = tex.create_view(&Default::default());
    use pulso_render::mapping::{Mapper, SurfaceGpu};
    let mut m = Mapper::new(&r, w, h, pulso_render::FORMAT);
    use pulso_render::mapping::Source;
    let s = |quad, mask, edit, selected| SurfaceGpu { quad, opacity: 1.0, mask, edit, selected, source: Source::Final, crop: [0.0, 0.0, 1.0, 1.0], p3: None, tint: [0.79, 0.64, 0.88] };
    for (edit, suf) in [(false, "show"), (true, "edit")] {
        // 1: final inteiro · 2: tema puro, só a metade de cima · 3: câmera NV12 · 4: cor · 5: grade · máscara
        let cam_name = "teste".to_string();
        let (cw, ch) = (img.width() / 2 * 2, img.height() / 2 * 2);
        m.set_camera(&r, &cam_name, cw, ch, true, 1, &rgba_to_nv12(img.as_raw(), img.width(), cw, ch));
        let mut surf = vec![
            s([[0.04, 0.10], [0.30, 0.16], [0.28, 0.55], [0.06, 0.58]], false, edit, false),
            s([[0.36, 0.06], [0.52, 0.06], [0.52, 0.55], [0.36, 0.55]], false, edit, edit),
            s([[0.62, 0.08], [0.96, 0.12], [0.94, 0.50], [0.64, 0.46]], false, edit, false),
            s([[0.06, 0.66], [0.30, 0.66], [0.30, 0.94], [0.06, 0.94]], false, edit, false),
            s([[0.40, 0.64], [0.94, 0.60], [0.96, 0.96], [0.38, 0.96]], false, edit, false),
            s([[0.42, 0.25], [0.47, 0.25], [0.47, 0.33], [0.42, 0.33]], true, edit, false),
        ];
        surf[1].source = Source::Theme;
        surf[1].crop = [0.0, 0.0, 1.0, 0.5];
        surf[2].source = Source::Camera(cam_name.clone());
        surf[3].source = Source::Color([0.9, 0.1, 0.15]);
        surf[4].source = Source::Test;
        // superfície 5 vira malha 3×3 com o meio empurrado (cortina/colcha)
        let mut cortina = pulso_core::room::Surface { quad: surf[4].quad, ..Default::default() };
        cortina.set_mesh(3);
        for k in [5usize, 6, 9, 10] {
            let q = cortina.points()[k];
            cortina.set_point(k, [q[0], q[1] - 0.06]);
        }
        let base = surf.remove(4);
        for (quad, crop) in cortina.cells() {
            surf.push(SurfaceGpu { quad, crop, ..base.clone() });
        }
        let mut enc = r.device().create_command_encoder(&Default::default());
        m.compose(&r, &mut enc, &view, pulso_render::FORMAT, (w, h), &surf, 0.0, false, None, Default::default());
        r.queue().submit([enc.finish()]);
        let px = r.read_texture(&tex)?;
        let path = format!("{out}-{suf}.png");
        if !edit {
            // waveform do master sintética (kick a cada 30 quadros, médio/agudo ondulando)
            let mut wh = pulso_core::wave::WaveHistory::default();
            for i in 0..pulso_core::wave::LEN {
                let f = i as f32;
                let k = if i % 30 < 4 { 1.0 } else { 0.0 };
                wh.push(0.3 + 1.1 * k + 0.2 * (f * 0.05).sin().abs(), 0.4 + 0.4 * (f * 0.11).sin().abs(), 0.2 + 0.5 * (f * 0.23).cos().abs(), k);
            }
            let mut row = Vec::new();
            wh.row(&mut row);
            m.set_camera(&r, pulso_render::mapping::WAVE, pulso_core::wave::LEN as u32, 1, false, 1, &row);
            for (st, nome) in [(0u8, "rgb"), (1, "mono"), (2, "fosforo")] {
                let ws = [SurfaceGpu { quad: [[0.05, 0.3], [0.95, 0.25], [0.95, 0.75], [0.05, 0.7]], source: Source::Wave(st), ..s([[0.0; 2]; 4], false, false, false) }];
                let mut enc = r.device().create_command_encoder(&Default::default());
                m.compose(&r, &mut enc, &view, pulso_render::FORMAT, (w, h), &ws, 0.0, false, None, Default::default());
                r.queue().submit([enc.finish()]);
                let px = r.read_texture(&tex)?;
                let p = format!("{out}-onda-{nome}.png");
                image::RgbaImage::from_raw(w, h, px).ok_or_else(|| anyhow!("quadro"))?.save(&p)?;
                println!("salvo: {p}");
            }
            // a mesma waveform como imagem da sobreposição da gravação
            let mut img = Vec::new();
            wh.image(512, 96, pulso_core::wave::WaveStyle::Rgb, [1.0; 3], &mut img);
            image::RgbaImage::from_raw(512, 96, img).ok_or_else(|| anyhow!("onda"))?.save(format!("{out}-onda-sobreposicao.png"))?;
        }
        if !edit {
            // canto 3D no layout do quarto do Enzo: um PNG por modo
            let mut room = pulso_core::room::RoomConfig::default();
            room.add_corner();
            for (k, nome) in ["visual", "onda", "grade", "tunel", "ilusao"].iter().enumerate() {
                let cs: Vec<SurfaceGpu> = room
                    .surfaces
                    .iter()
                    .map(|sf| SurfaceGpu { quad: sf.quad, opacity: 1.0, mask: false, edit: false, selected: false, source: Source::Corner(k as u8), crop: sf.crop, p3: sf.p3, tint: [0.79, 0.64, 0.88] })
                    .collect();
                let mut enc = r.device().create_command_encoder(&Default::default());
                let r3 = pulso_render::mapping::Room3d { time: 2.0, kick: 0.6, snare: 0.0, tension: 0.3, eye: room.eye };
                m.compose(&r, &mut enc, &view, pulso_render::FORMAT, (w, h), &cs, 0.0, false, None, r3);
                r.queue().submit([enc.finish()]);
                let px = r.read_texture(&tex)?;
                let p = format!("{out}-canto-{nome}.png");
                image::RgbaImage::from_raw(w, h, px).ok_or_else(|| anyhow!("quadro"))?.save(&p)?;
                println!("salvo: {p}");
            }
        }
        image::RgbaImage::from_raw(w, h, px).ok_or_else(|| anyhow!("quadro"))?.save(&path)?;
        println!("salvo: {path}");
    }
    Ok(())
}

/// Benchmark curto da primeira abertura (T10): tema pesado (Analógico) e uma
/// transição a 1080p num device só para isso, ~2–3 s. Devolve (ms por
/// quadro do tema, ms por quadro da transição, vídeo integrado?, nome da GPU).
pub fn quick_bench() -> Result<(f32, f32, bool, String)> {
    let (device, queue, info) = headless_device()?;
    let integrated = info.device_type == wgpu::DeviceType::IntegratedGpu;
    let mut r = Renderer::new(device, queue, 1920, 1080)?;
    let vis = crate::vis::Vis { t: 3.0, ..Default::default() };
    let sig = pulso_core::Signals { bass: 0.6, mid: 0.5, high: 0.4, beat: 0.5, ..Default::default() };
    let p = Params::default().params_of(ThemeId::Analog);
    let ms = pulso_midi::Ms::default();
    let time = |r: &mut Renderer, frame: &Frame, n: u32| -> Result<f32> {
        // aquece (compila pipelines e tira a placa do clock de economia)
        for _ in 0..30 {
            let mut enc = r.device().create_command_encoder(&Default::default());
            r.render(&mut enc, frame);
            r.queue().submit([enc.finish()]);
        }
        let _ = r.read_final()?;
        // melhor de 3 lotes: o que sobra é o custo do quadro, não o ruído da máquina
        let mut best = f32::MAX;
        for _ in 0..3 {
            let t0 = std::time::Instant::now();
            for _ in 0..n {
                let mut enc = r.device().create_command_encoder(&Default::default());
                r.render(&mut enc, frame);
                r.queue().submit([enc.finish()]);
            }
            let _ = r.read_final()?;
            best = best.min(t0.elapsed().as_secs_f32() * 1000.0 / n as f32);
        }
        Ok(best)
    };
    let base = Frame { theme: ThemeId::Analog, tu: vis.theme_uniforms(&sig, &p, false, 0.0), ou: vis.out_uniforms(&sig, &p, &ms), tr: None, safety: SafetyFrame::default() };
    let heavy = time(&mut r, &base, 40)?;
    let sp = Params::default().params_of(ThemeId::Simas);
    let tr = Frame {
        theme: ThemeId::Simas,
        tu: vis.theme_uniforms(&sig, &sp, false, 0.0),
        tr: Some(TrFrame { from: ThemeId::Analog, from_tu: base.tu, mode: 1, p: 0.5, t: 3.0, beat: 0.5, c: [[1.0; 4]; 3], freeze_old: false }),
        ..base
    };
    let trans = time(&mut r, &tr, 20)?;
    Ok((heavy, trans, integrated, info.name))
}

/// Perfil sugerido pelo benchmark: com o orçamento de 33 ms (30 fps) e folga
/// para câmeras, gravação e o Rekordbox, o visual deve ocupar pouco da GPU.
pub fn perf_for(heavy_ms: f32, trans_ms: f32, integrated: bool) -> &'static str {
    let worst = heavy_ms.max(trans_ms * 0.6);
    if integrated {
        // vídeo integrado divide a memória com o Rekordbox e as câmeras: mais folga
        if worst <= 6.0 { "balanced" } else { "economy" }
    } else if worst <= 12.0 {
        "performance"
    } else if worst <= 20.0 {
        "balanced"
    } else {
        "economy"
    }
}

/// RGBA → NV12 (BT.601, faixa limitada), como o ffmpeg entrega a webcam.
fn rgba_to_nv12(rgba: &[u8], stride_w: u32, w: u32, h: u32) -> Vec<u8> {
    let (w, h, sw) = (w as usize, h as usize, stride_w as usize);
    let mut out = vec![0u8; w * h * 3 / 2];
    let px = |x: usize, y: usize| {
        let o = (y * sw + x) * 4;
        (rgba[o] as f32, rgba[o + 1] as f32, rgba[o + 2] as f32)
    };
    for y in 0..h {
        for x in 0..w {
            let (r, g, b) = px(x, y);
            out[y * w + x] = (16.0 + 0.257 * r + 0.504 * g + 0.098 * b).round().clamp(0.0, 255.0) as u8;
        }
    }
    for y in 0..h / 2 {
        for x in 0..w / 2 {
            let (mut r, mut g, mut b) = (0.0, 0.0, 0.0);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let p = px(x * 2 + dx, y * 2 + dy);
                r += p.0 / 4.0;
                g += p.1 / 4.0;
                b += p.2 / 4.0;
            }
            let o = w * h + y * w + x * 2;
            out[o] = (128.0 - 0.148 * r - 0.291 * g + 0.439 * b).round().clamp(0.0, 255.0) as u8;
            out[o + 1] = (128.0 + 0.439 * r - 0.368 * g - 0.071 * b).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}
