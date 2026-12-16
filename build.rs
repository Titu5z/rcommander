use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/rcommander.rc");
    println!("cargo:rerun-if-changed=assets/rcommander.ico");

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let res_obj = out_dir.join("rcommander_res.o");
    let status = Command::new("windres")
        .args(["assets/rcommander.rc", "-O", "coff", "-o"])
        .arg(&res_obj)
        .status()
        .expect("Failed to invoke windres");
    assert!(status.success(), "windres failed");

    println!("cargo:rustc-link-arg-bins={}", res_obj.display());
    println!("cargo:rustc-link-arg-bins=-nostartfiles");
    println!("cargo:rustc-link-arg-bins=-Wl,-e,mainCRTStartup");
    println!("cargo:rustc-link-arg-bins=-Wl,--gc-sections");
    println!("cargo:rustc-link-arg-bins=-Wl,--subsystem,console");
    println!("cargo:rustc-link-arg-bins=-s");
}
