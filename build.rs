use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/grass.ico");
    println!("cargo:rerun-if-changed=assets/grass.rc");
    println!("cargo:rerun-if-changed=assets/grass.manifest");
    let resource = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("grass.res");
    let status = Command::new("llvm-rc")
        .args(["/no-preprocess", "/FO"])
        .arg(&resource)
        .arg("assets/grass.rc")
        .status()
        .expect("llvm-rc is required to compile the Windows icon");
    assert!(status.success(), "Failed to compile grass.rc");
    println!("cargo:rustc-link-arg={}", resource.display());
}
