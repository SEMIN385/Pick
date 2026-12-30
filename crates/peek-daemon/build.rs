fn main() {
    let icon = "../../apps/peek-viewer/src-tauri/icons/icon.ico";
    println!("cargo:rerun-if-changed={icon}");
    tauri_winres::WindowsResource::new().set_icon(icon)
        .set("ProductName","Pick").set("FileDescription","Pick - peek-daemon")
        .compile_for(&["peek-daemon"]).unwrap();
}
