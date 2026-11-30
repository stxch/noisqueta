//! Testes com o ffmpeg de verdade (pulados se ele não estiver instalado).
use pulso_media::{ffmpeg, load_file, Kind, MediaList};
use std::process::Command;

fn make(args: &[&str], out: &std::path::Path) -> bool {
    let Some(ff) = ffmpeg::ffmpeg_path() else { return false };
    Command::new(ff).args(["-hide_banner", "-loglevel", "error", "-y"]).args(args).arg(out).status().map(|s| s.success()).unwrap_or(false)
}

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join("pulso-media-teste");
    std::fs::create_dir_all(&d).unwrap();
    d.join(name)
}

#[test]
fn video_carrega_toca_e_acelera() {
    let p = tmp("teste.mp4");
    if !make(&["-f", "lavfi", "-i", "testsrc=size=640x360:rate=30:duration=3", "-pix_fmt", "yuv420p"], &p) {
        eprintln!("ffmpeg não encontrado: pulando");
        return;
    }
    let it = load_file(&p).expect("carregar vídeo");
    assert_eq!(it.kind, Kind::Video);
    let mut m = MediaList::default();
    m.push(it);
    // ritmo normal por 2,5 s de relógio (o vídeo anda pelo tempo real decorrido,
    // como no app; o sleep do Windows varia de 16 a 31 ms)
    let t0 = std::time::Instant::now();
    let mut last = t0;
    let mut frames = 0;
    let mut size = (0, 0);
    while t0.elapsed().as_secs_f32() < 2.5 {
        let now = std::time::Instant::now();
        let dt = (now - last).as_secs_f32().min(0.05);
        last = now;
        if let Some(f) = m.tick(dt, 1.0) {
            frames += 1;
            size = (f.w, f.h);
            assert_eq!(f.rgba.len(), (f.w * f.h * 4) as usize);
        }
        std::thread::sleep(std::time::Duration::from_millis(8));
    }
    assert_eq!(size, (640, 360));
    // 30 fps × 2,5 s = 75, menos ~0,5 s de abertura do ffmpeg
    assert!(frames >= 45, "quadros novos em 2,5 s a 1×: {frames}");
    // ritmo 2× (grave forte) entrega o dobro no mesmo tempo
    let mut fast = 0;
    let t1 = std::time::Instant::now();
    let mut last = t1;
    while t1.elapsed().as_secs_f32() < 1.0 {
        let now = std::time::Instant::now();
        let dt = (now - last).as_secs_f32().min(0.05);
        last = now;
        if m.tick(dt, 2.0).is_some() {
            fast += 1;
        }
        std::thread::sleep(std::time::Duration::from_millis(8));
    }
    assert!(m.error.is_none(), "{:?}", m.error);
    eprintln!("vídeo: {frames} quadros em 2,5 s a 1×; {fast} quadros em 1 s a 2×");
    assert!(fast >= 45, "2× deveria passar de 45 quadros/s: {fast}");
}

#[test]
fn gif_animado_tem_varios_quadros() {
    let p = tmp("teste.gif");
    if !make(&["-f", "lavfi", "-i", "testsrc=size=160x120:rate=10:duration=1"], &p) {
        eprintln!("ffmpeg não encontrado: pulando");
        return;
    }
    let it = load_file(&p).expect("carregar gif");
    assert_eq!(it.kind, Kind::Gif);
    assert_eq!(it.thumb.len(), (pulso_media::THUMB_W * pulso_media::THUMB_H * 4) as usize);
    let mut m = MediaList::default();
    m.push(it);
    let mut changes = 0;
    for _ in 0..120 {
        if m.tick(1.0 / 60.0, 1.0).is_some() {
            changes += 1;
        }
    }
    assert!(changes >= 15, "GIF de 10 fps em 2 s trocou {changes} vezes");
}
