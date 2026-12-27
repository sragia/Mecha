/// The icon, the name that Windows shows, and the current look of its dialogs.
fn main() {
    let icon = "../assets/icon/icon.ico";
    println!("cargo:rerun-if-changed={icon}");
    println!("cargo:rerun-if-changed=app.manifest");
    winresource::WindowsResource::new()
        .set_icon(icon)
        .set_manifest_file("app.manifest")
        .set("ProductName", "Mecha")
        .set("FileDescription", "Mecha")
        .compile()
        .expect("the resources of the app");
}
