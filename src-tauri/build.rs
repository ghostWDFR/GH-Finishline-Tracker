fn main() {
    // Linux: export the program's own `drmWaitVBlank` (src/vblank.rs) so that WebKitGTK, which
    // looks the function up when it is loaded, uses it instead of the one in libdrm.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo:rustc-link-arg-bins=-Wl,--export-dynamic-symbol=drmWaitVBlank");
    }
    tauri_build::build()
}
