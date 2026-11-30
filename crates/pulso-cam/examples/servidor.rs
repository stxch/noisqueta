//! Liga o servidor da câmera do celular por alguns segundos e mostra quem mandou imagem.
fn main() -> anyhow::Result<()> {
    env_logger_lite();
    let dir = std::env::temp_dir().join("noisqueta-cam-teste");
    let mut rig = pulso_cam::Rig::default();
    rig.phones = Some(pulso_cam::PhoneServer::start(&dir, dir.join("uploads"))?);
    println!("abra no celular: {}", rig.phones.as_ref().unwrap().url);
    let secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(10);
    for _ in 0..secs * 10 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        rig.poll();
    }
    for c in &rig.cams {
        println!("câmera: {} ({}) {}x{} quadros {} viva {}", c.label, c.role.label(), c.w, c.h, c.frames, c.alive());
    }
    Ok(())
}
fn env_logger_lite() {}