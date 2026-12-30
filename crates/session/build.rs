//! Builds the rules in `core/` with Blood, and puts the library where programs find it.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

fn main() {
    let core = Path::new("../../core");
    println!("cargo:rerun-if-changed={}", core.display());
    println!("cargo:rerun-if-env-changed=BLOOD");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("set by cargo"));
    let blood = env::var_os("BLOOD").map(PathBuf::from).unwrap_or_else(|| {
        let user =
            env::var_os("LOCALAPPDATA").map(|d| Path::new(&d).join("Programs/Blood/bin/blood.exe"));
        user.filter(|p| p.exists())
            .unwrap_or_else(|| "blood".into())
    });
    let library = out.join("bloodshare_core.dll");
    let status = Command::new(&blood)
        .current_dir(core)
        .args(["build", "bloodshare_core", "--emit", "cdylib", "-o"])
        .arg(&library)
        .arg("--emit-header")
        .arg(out.join("bloodshare_core.h"))
        .status()
        .unwrap_or_else(|e| {
            panic!(
                "cannot run {}: {e}. Install Blood or set BLOOD",
                blood.display()
            )
        });
    assert!(status.success(), "Blood could not build core/");
    println!("cargo:rustc-link-search=native={}", out.display());

    // Cargo finds it there for its own runs. A program started by hand looks beside itself.
    let profile = env::var("PROFILE").expect("set by cargo");
    let beside = out
        .ancestors()
        .find(|p| p.ends_with(&profile))
        .expect("a folder of the profile");
    fs::copy(&library, beside.join("bloodshare_core.dll")).expect("copy of the library");
}
