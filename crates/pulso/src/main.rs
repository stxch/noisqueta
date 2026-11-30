#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Pulso: visuais reativos para sets de DJ (app nativo).

mod app;
mod output;
mod recorder;
mod snapshot;
mod ui;
mod vis;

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

fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info,wgpu_core=warn,wgpu_hal=warn,naga=warn"))
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    // modos de linha de comando: no release (app de janela) liga ao console de quem chamou
    if matches!(args.first().map(String::as_str), Some("--snapshot" | "--compare" | "--recuperar")) {
        attach_console();
    }
    match args.first().map(String::as_str) {
        Some("--snapshot") => return snapshot::run(&args[1..]),
        Some("--compare") => return snapshot::compare(&args[1..]),
        // pulso --recuperar [pasta]: transforma gravações interrompidas em MP4
        Some("--recuperar") => {
            let dir = args.get(1).map(std::path::PathBuf::from).unwrap_or_else(recorder::default_folder);
            let parts = recorder::find_partials(&dir);
            println!("{} gravação(ões) interrompida(s) em {}", parts.len(), dir.display());
            for b in parts {
                match recorder::finalize(&b, 0.0) {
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
