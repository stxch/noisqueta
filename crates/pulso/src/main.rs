#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Pulso: visuais reativos para sets de DJ (app nativo).

mod app;
mod output;
mod clips;
mod recorder;
mod style;
mod snapshot;
mod ui;
mod update;
mod grab;
mod telemetry;
mod dynres;
mod guard;
mod screencap;
mod vis;
mod vision;
mod detect;

/// Optimus/PowerXpress: usar a GPU dedicada (exportados pelo build.rs).
#[no_mangle]
#[used]
pub static NvOptimusEnablement: u32 = 1;
#[no_mangle]
#[used]
pub static AmdPowerXpressRequestHighPerformance: u32 = 1;

fn attach_console() {
    #[cfg(all(windows, not(debug_assertions)))]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn AttachConsole(pid: u32) -> i32;
        }
        // SAFETY: ATTACH_PARENT_PROCESS; sem efeito se não houver console
        unsafe {
            AttachConsole(u32::MAX);
        }
    }
}

/// Log no terminal e em `%APPDATA%\Pulso\pulso.log` (recriado a cada abertura;
/// o anterior vira `pulso.anterior.log`), para quem testa mandar de volta.
struct LogTee(Option<std::fs::File>);

impl LogTee {
    fn open() -> Self {
        let dir = pulso_core::Params::config_path().parent().map(|d| d.to_path_buf());
        let f = dir.and_then(|d| {
            let _ = std::fs::create_dir_all(&d);
            let p = d.join("noisqueta.log");
            let _ = std::fs::rename(&p, d.join("noisqueta.anterior.log"));
            std::fs::File::create(p).ok()
        });
        Self(f)
    }
}

impl std::io::Write for LogTee {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        let _ = std::io::stderr().write_all(b);
        if let Some(f) = &mut self.0 {
            let _ = f.write_all(b);
        }
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        if let Some(f) = &mut self.0 {
            let _ = f.flush();
        }
        Ok(())
    }
}

fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info,wgpu_core=warn,wgpu_hal=warn,naga=warn"))
        .target(env_logger::Target::Pipe(Box::new(LogTee::open())))
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    // modos de linha de comando: no release (app de janela) liga ao console de quem chamou
    if matches!(args.first().map(String::as_str), Some("--snapshot" | "--compare" | "--recuperar" | "--poc-mapping" | "--mapping-png" | "--visao")) {
        attach_console();
    }
    match args.first().map(String::as_str) {
        Some("--snapshot") => return snapshot::run(&args[1..]),
        Some("--compare") => return snapshot::compare(&args[1..]),
        // prova de custo do Room Mapping (não usada pelo app)
        Some("--poc-mapping") => return snapshot::poc_mapping(),
        Some("--mapping-png") => return snapshot::mapping_png(&args[1..]),
        Some("--visao") => return detect::bench(&args[1..]).map_err(|e| anyhow::anyhow!(e)),
        // pulso --recuperar [pasta]: transforma gravações interrompidas em MP4
        Some("--recuperar") => {
            let dir = args.get(1).map(std::path::PathBuf::from).unwrap_or_else(recorder::default_folder);
            let parts = recorder::find_partials(&dir);
            println!("{} gravação(ões) interrompida(s) em {}", parts.len(), dir.display());
            for b in parts {
                match recorder::finalize(&b, 0.0, false) {
                    Ok(p) => println!("recuperada: {}", p.display()),
                    Err(e) => println!("falhou {}: {e:#}", b.display()),
                }
            }
            return Ok(());
        }
        _ => {}
    }
    app::run()
}
