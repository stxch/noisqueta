#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Pulso: visuais reativos para sets de DJ (app nativo).

mod app;
mod output;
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

fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info,wgpu_core=warn,wgpu_hal=warn,naga=warn"))
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--snapshot") => return snapshot::run(&args[1..]),
        Some("--compare") => return snapshot::compare(&args[1..]),
        _ => {}
    }
    app::run()
}
