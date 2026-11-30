//! Mostra o que a escolha automática enxerga: saídas, picos e o Rekordbox.
fn main() {
    let s = pulso_audio::detect::scan();
    println!("Rekordbox aberto: {}", s.rekordbox_running);
    for e in &s.endpoints {
        println!("{:>6.3}  {}{}  {:?}", e.peak, e.name, if e.is_default { " [padrão]" } else { "" }, e.rekordbox);
    }
    let mut p = pulso_audio::detect::AutoPicker::default();
    println!("escolha: {:?} ({:?})", p.update(&s), p.reason);
}
