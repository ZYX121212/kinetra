//! Fixed target and loader-path contract for the qualified native worker.

use std::env;

fn main() {
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    assert!(
        target_os == "macos" && matches!(target_arch.as_str(), "aarch64" | "x86_64"),
        "kinetra-mujoco-worker supports only qualified macOS aarch64/x86_64 targets"
    );
    println!("cargo:rustc-link-arg=-Wl,-rpath,@executable_path/../Frameworks");
}
