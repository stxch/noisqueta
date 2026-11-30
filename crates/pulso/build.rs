fn main() {
    // Em notebooks com Optimus, pede ao driver da NVIDIA para rodar o Pulso na GPU
    // dedicada. O driver procura este símbolo exportado no .exe.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        println!("cargo:rustc-link-arg-bins=/EXPORT:NvOptimusEnablement");
        println!("cargo:rustc-link-arg-bins=/EXPORT:AmdPowerXpressRequestHighPerformance");
        // ícone do .exe (escudo NQT invertido) e nome no Explorer
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/noisqueta.ico");
        res.set("ProductName", "NOISQUETA");
        res.set("FileDescription", "NOISQUETA - VJ automático para DJs");
        if let Err(e) = res.compile() {
            println!("cargo:warning=ícone do exe: {e}");
        }
    }
}
