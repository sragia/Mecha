use std::path::{Path, PathBuf};

#[path = "../../build/locked_rilua.rs"]
mod locked_rilua;
#[path = "../../build/modern_retail_api.rs"]
mod modern_retail_api;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../build/modern_retail_api.rs");
    modern_retail_api::emit();
    publish_rilua_compiler_revision();
    embed_windows_icon();
}

fn publish_rilua_compiler_revision() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let path = manifest_dir.join("../../Cargo.lock");
    println!("cargo:rerun-if-changed={}", path.display());
    println!("cargo:rerun-if-changed=../../build/locked_rilua.rs");
    let revision = locked_rilua::rilua_revision(&manifest_dir.join("../.."))
        .unwrap_or_else(|error| panic!("rilua compiler identity: {error}"));
    println!("cargo:rustc-env=WOW_SIM_RILUA_COMPILER_REVISION={revision}");
}

fn embed_windows_icon() {
    let icon = Path::new("../../../assets/icon/icon.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    // The simulator binaries originate from package wow-ui-sim; keep that
    // identity instead of winresource's sim-gui package name.
    res.set("ProductName", "wow-ui-sim");
    res.set("FileDescription", "wow-ui-sim");
    res.set_icon(icon.to_str().expect("icon path is UTF-8"));
    if let Err(error) = res.compile() {
        println!("cargo:warning=failed to embed Windows icon resource: {error}");
    }
}
