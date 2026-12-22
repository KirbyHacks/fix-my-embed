use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/fix-my-embed.res.o");
    println!("cargo:rerun-if-changed=assets/version.def");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("gnu")
    {
        return;
    }

    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let res_obj = manifest.join("assets").join("fix-my-embed.res.o");
    println!("cargo:rustc-link-arg-bins={}", res_obj.display());

    // Minimal MinGW distributions may omit libversion.a.
    let def = manifest.join("assets").join("version.def");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let lib = out.join("libversion.a");
    if build_import_lib(&def, &lib) {
        println!("cargo:rustc-link-search=native={}", out.display());
    }
}

fn build_import_lib(def: &Path, out: &Path) -> bool {
    Command::new("dlltool")
        .arg("-d")
        .arg(def)
        .arg("-l")
        .arg(out)
        .status()
        .is_ok_and(|status| status.success())
}
