fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icon.ico");
    if env == "msvc" {
        res.compile().expect("Failed to embed Windows icon resource");
    } else if let Err(e) = res.compile() {
        println!("cargo:warning=Skipping icon resource embedding on {env}: {e}");
    }
}
