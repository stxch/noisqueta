//! Simulador de Rekordbox: entra numa sessão de Link com um BPM e imprime a
//! batida. Serve para testar o Pulso sem o Rekordbox aberto.
//!   cargo run -p pulso-link --example peer -- 128
use std::time::Duration;

fn main() {
    let bpm: f64 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(128.0);
    let mut l = pulso_link::Link::new();
    l.latency_us = 0;
    l.set_enabled(true);
    l.set_tempo(bpm);
    println!("peer de Link a {bpm} BPM (Ctrl+C para sair)");
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let i = l.poll();
        println!("peers {}  bpm {:.2}  batida {:.2}  fase {:.2}", i.peers, i.bpm, i.beat, i.phase);
    }
}
