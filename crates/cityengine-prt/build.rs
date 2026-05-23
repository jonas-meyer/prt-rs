//! Build script for `cityengine-prt`.
//!
//! This crate links nothing itself; `cityengine-prt-sys` declares the native
//! linkage. This script only embeds rpaths into this crate's runnable targets
//! (examples, tests, binaries) so they find the PRT libraries at run time and
//! resolve those libraries' own deps (e.g. `libglutess`) at link time, without
//! needing `LD_LIBRARY_PATH`.
//!
//! It lives here, not in the -sys crate, because `rustc-link-arg` only affects
//! the emitting crate's own targets. The SDK lib dirs come from the -sys build
//! script as `DEP_CITYENGINE_PRT_BIN` and `DEP_CITYENGINE_PRT_LIB`.

use std::env;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");

    // rpaths are a unix-linker concept; on Windows DLLs resolve via PATH.
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        return;
    }

    // Use DT_RPATH, not the default DT_RUNPATH: DT_RPATH is searched for the
    // whole dependency tree, so the binary can find core.so's own deps (e.g.
    // libglutess), not just its direct ones.
    println!("cargo::rustc-link-arg=-Wl,--disable-new-dtags");
    for key in ["DEP_CITYENGINE_PRT_BIN", "DEP_CITYENGINE_PRT_LIB"] {
        if let Some(dir) = env::var_os(key) {
            println!("cargo::rustc-link-arg=-Wl,-rpath,{}", dir.to_string_lossy());
        }
    }
}
