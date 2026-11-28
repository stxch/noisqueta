//! Diagnóstico de áudio pelo terminal.
//!   cargo run -p pulso-audio --example monitor            -> lista os dispositivos
//!   cargo run -p pulso-audio --example monitor -- 3 10    -> abre o nº 3 e mostra 10 s de sinais
use pulso_audio::{list_devices, AudioEngine, DeviceKind, Source};
use std::time::{Duration, Instant};

fn main() {
    let devs = list_devices();
    for (i, d) in devs.iter().enumerate() {
        let k = if d.kind == DeviceKind::Loopback { "saída/loopback" } else { "entrada" };
        println!("{i:>2}  [{k}] {}{}", d.name, if d.is_default { "  (padrão)" } else { "" });
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(idx) = args.first().and_then(|a| a.parse::<usize>().ok()) else { return };
    let secs: u64 = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(10);
    let d = &devs[idx];
    let mut eng = AudioEngine::start(Source::Device { kind: d.kind, name: d.name.clone() });
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(secs) {
        std::thread::sleep(Duration::from_millis(250));
        let s = eng.signals();
        let st = eng.status();
        println!(
            "{:5.2}s  bruto {:>3}%  grave {:.2}  médio {:.2}  agudo {:.2}  kick {:>4}  caixa {:>4}  bpm {:>5.1}  {}{}",
            s.t, (s.raw * 100.0) as i32, s.bass, s.mid, s.high, s.beat_count, s.sn_count, s.bpm,
            st.label, st.error.map(|e| format!("  ERRO {e}")).unwrap_or_default()
        );
    }
}
