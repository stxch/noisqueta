//! Telemetria de desempenho: amostras por etapa do quadro, resumidas a cada
//! 5 s em p50/p95/p99/pior. Vai para o log e, no modo `--bench N`, para um
//! CSV em `%APPDATA%\NOISQUETA\bench\`. Nada sai da máquina.
//!
//! Etapas: as da GPU (marcas de tempo, quando o adaptador tem) e as medidas
//! pela CPU (quadro, mídia/câmera, envio, intervalo entre quadros). Tempo de
//! CPU para enviar comandos não é tempo de GPU: as colunas têm prefixos
//! diferentes (`gpu_` e `cpu_`).

use std::collections::BTreeMap;
use std::io::Write;
use std::time::{Duration, Instant};

pub struct Telemetry {
    samples: BTreeMap<&'static str, Vec<f32>>,
    counters: BTreeMap<&'static str, f64>,
    since: Instant,
    t0: Instant,
    csv: Option<std::fs::File>,
    pub csv_path: Option<std::path::PathBuf>,
}

fn pct(v: &mut [f32], p: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let i = ((v.len() as f32 - 1.0) * p).round() as usize;
    v.select_nth_unstable_by(i, |a, b| a.total_cmp(b));
    v[i]
}

impl Telemetry {
    /// `bench`: grava CSV.
    pub fn new(bench: bool, scenario: &str) -> Self {
        let (csv, csv_path) = if bench {
            let dir = pulso_core::Params::config_path().parent().map(|d| d.join("bench")).unwrap_or_default();
            let _ = std::fs::create_dir_all(&dir);
            let path = dir.join(format!("bench-{}-{}.csv", scenario, crate::recorder::stamp()));
            match std::fs::File::create(&path) {
                Ok(mut f) => {
                    let _ = writeln!(f, "t_s,cenario,etapa,n,p50_ms,p95_ms,p99_ms,pior_ms");
                    log::info!("bench: gravando {}", path.display());
                    (Some(f), Some(path))
                }
                Err(e) => {
                    log::warn!("bench: não consegui criar o CSV: {e}");
                    (None, None)
                }
            }
        } else {
            (None, None)
        };
        Self { samples: BTreeMap::new(), counters: BTreeMap::new(), since: Instant::now(), t0: Instant::now(), csv, csv_path }
    }

    pub fn add(&mut self, stage: &'static str, ms: f32) {
        self.samples.entry(stage).or_insert_with(|| Vec::with_capacity(512)).push(ms);
    }

    /// Valor de contador (ex.: quadros descartados da gravação) no fim da janela.
    pub fn set(&mut self, name: &'static str, v: f64) {
        self.counters.insert(name, v);
    }

    /// A cada 5 s: resume, registra e limpa. `scenario` vai no CSV.
    /// Devolve o p95 do intervalo entre quadros da janela que fechou.
    pub fn tick(&mut self, scenario: &str) -> Option<f32> {
        if self.since.elapsed() < Duration::from_secs(5) {
            return None;
        }
        let mut interval_p95 = None;
        self.since = Instant::now();
        let t = self.t0.elapsed().as_secs_f32();
        let mut line = String::new();
        for (stage, v) in self.samples.iter_mut() {
            if v.is_empty() {
                continue;
            }
            let n = v.len();
            let worst = v.iter().copied().fold(0.0f32, f32::max);
            let (p50, p95, p99) = (pct(v, 0.5), pct(v, 0.95), pct(v, 0.99));
            if *stage == "intervalo" {
                interval_p95 = Some(p95);
            }
            if stage.starts_with("gpu_") || *stage == "cpu_quadro" || *stage == "intervalo" {
                line.push_str(&format!("{} {:.2}/{:.2}/{:.2} · ", stage, p50, p95, p99));
            }
            if let Some(f) = self.csv.as_mut() {
                let _ = writeln!(f, "{t:.1},{scenario},{stage},{n},{p50:.3},{p95:.3},{p99:.3},{worst:.3}");
            }
            v.clear();
        }
        for (name, v) in &self.counters {
            if let Some(f) = self.csv.as_mut() {
                let _ = writeln!(f, "{t:.1},{scenario},{name},1,{v:.3},{v:.3},{v:.3},{v:.3}");
            }
        }
        if !line.is_empty() {
            log::info!("tempos p50/p95/p99 (ms): {}", line.trim_end_matches(" · "));
        }
        if let Some(f) = self.csv.as_mut() {
            let _ = f.flush();
        }
        interval_p95
    }
}
