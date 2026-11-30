//! Analisa N faixas do XML do Rekordbox e compara o tom com o do Rekordbox.
//! cargo run --release -p pulso-audio --example analisar -- <xml> <n>
use pulso_core::library::{camelot, parse_rekordbox_xml};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let lib = parse_rekordbox_xml(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let n: usize = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(20);
    let mut tr: Vec<_> = lib.tracks.values().filter(|t| !t.key.is_empty() && std::path::Path::new(&t.location).exists()).collect();
    tr.sort_by(|a, b| a.id.cmp(&b.id));
    let (mut same, mut near, mut tot) = (0, 0, 0);
    let t0 = std::time::Instant::now();
    let mut raws = vec![];
    for t in tr.iter().take(n) {
        match pulso_audio::offline::analyze_file(std::path::Path::new(&t.location), 360.0) {
            Ok((m, key)) => {
                let (a, b) = (camelot(&t.key), camelot(&key));
                tot += 1;
                if a == b { same += 1; }
                if let (Some(x), Some(y)) = (a, b) {
                    let d = (x.0 as i32 - y.0 as i32).rem_euclid(12).min((y.0 as i32 - x.0 as i32).rem_euclid(12));
                    if d <= 1 && (d == 0 || x.1 == y.1) || (d == 0) { near += 1; }
                }
                raws.push(m.raw(t.bpm));
                println!("{:>6.1} BPM rb {:>4} nós {:>4} | rms {:>5.1} dB ataques {:>4.1}/s grave {:.2} brilho {:>5.0} Hz | bruta {:.2} | {}", t.bpm, t.key, key, m.rms_db, m.onsets, m.bass, m.centroid, m.raw(t.bpm), t.name);
            }
            Err(e) => println!("falhou {}: {e}", t.name),
        }
    }
    println!("tom igual ao Rekordbox: {same}/{tot}; igual ou vizinho na roda: {near}/{tot}; {:.1} s por faixa", t0.elapsed().as_secs_f32() / tot.max(1) as f32);
    println!("energias relativas: {:?}", pulso_audio::offline::relative_energy(&raws));
}