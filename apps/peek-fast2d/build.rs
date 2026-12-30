fn main() {
    let icon = "../../apps/peek-viewer/src-tauri/icons/icon.ico";
    println!("cargo:rerun-if-changed={icon}");
    tauri_winres::WindowsResource::new().set_icon(icon)
        .set("ProductName","Pick").set("FileDescription","Pick - peek-fast2d")
        .compile_for(&["peek-fast2d"]).unwrap();
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-lib=delayimp");
        for dll in [
            "dwmapi", "d3d11", "d2d1", "dwrite", "shell32", "oleaut32", "ole32",
        ] {
            println!("cargo:rustc-link-arg=/DELAYLOAD:{dll}.dll");
        }
    }
    for f in ["../../design-tokens.json", "../../tokens.mjs"] {
        println!("cargo:rerun-if-changed={f}");
    }
    let dest = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("tokens.rs");
    assert!(std::process::Command::new("node")
        .arg("../../tokens.mjs")
        .arg(dest)
        .status()
        .unwrap()
        .success());
}
