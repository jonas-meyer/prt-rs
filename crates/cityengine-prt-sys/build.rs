//! Build script for `cityengine-prt-sys`.
//!
//! Compiles the C ABI shim (`shim/prt_shim.cpp`) against the CityEngine PRT SDK
//! and links the PRT core library.
//!
//! The SDK is found via `CITYENGINE_SDK_DIR` (defaulted to `vendor/cesdk` in
//! `.cargo/config.toml`). If it is unset or has no PRT headers (a fresh clone,
//! docs.rs), the native build is skipped: `cargo check`/`clippy`/`doc` still
//! work, but linking a binary/test/example that calls the shim needs the SDK.

use std::env;
use std::path::PathBuf;

/// Points at the unpacked CityEngine SDK root (contains `include/` and `lib/`).
const SDK_DIR_ENV: &str = "CITYENGINE_SDK_DIR";
/// Optional override for the headers directory (defaults to `$SDK/include`).
const INCLUDE_DIR_ENV: &str = "CITYENGINE_PRT_INCLUDE_DIR";
/// Optional override for the libraries directory (defaults to `$SDK/lib`).
const LIB_DIR_ENV: &str = "CITYENGINE_PRT_LIB_DIR";

/// PRT core shared library, i.e. `libcom.esri.prt.core.so` / `com.esri.prt.core.dll`.
const PRT_CORE_LIB: &str = "com.esri.prt.core";

fn main() {
    // Re-run when the shim or the SDK location changes.
    println!("cargo::rerun-if-changed=shim/prt_shim.cpp");
    println!("cargo::rerun-if-changed=shim/prt_shim.h");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed={SDK_DIR_ENV}");
    println!("cargo::rerun-if-env-changed={INCLUDE_DIR_ENV}");
    println!("cargo::rerun-if-env-changed={LIB_DIR_ENV}");

    let Some(sdk_dir) = env::var_os(SDK_DIR_ENV).map(PathBuf::from) else {
        println!(
            "cargo::warning={SDK_DIR_ENV} is not set: skipping the native PRT shim build. \
             `cargo check`/`clippy`/`doc` work without it, but building any binary, test or \
             example that calls into the shim will fail to link. Set {SDK_DIR_ENV} to an \
             unpacked CityEngine SDK (the directory containing include/ and lib/)."
        );
        return;
    };

    let include_dir =
        env::var_os(INCLUDE_DIR_ENV).map_or_else(|| sdk_dir.join("include"), PathBuf::from);
    let lib_dir = env::var_os(LIB_DIR_ENV).map_or_else(|| sdk_dir.join("lib"), PathBuf::from);
    let bin_dir = sdk_dir.join("bin");

    // No headers at the configured path (e.g. a fresh clone without the vendored
    // SDK): skip like the unset case instead of failing the compile.
    if !include_dir.join("prt").join("API.h").exists() {
        println!(
            "cargo::warning={SDK_DIR_ENV} ({}) has no PRT headers (expected prt/API.h): \
             skipping the native build. Point {SDK_DIR_ENV}/{INCLUDE_DIR_ENV} at a valid SDK to \
             build or link against PRT.",
            sdk_dir.display()
        );
        return;
    }

    // Compile the shim into a static lib. cc also emits the link directives for
    // it and for the C++ standard library.
    cc::Build::new()
        .cpp(true)
        .std("c++20") // the CityEngine SDK requires C++20
        .file("shim/prt_shim.cpp")
        .include(&include_dir)
        .include("shim")
        .flag_if_supported("-fvisibility=hidden")
        .flag_if_supported("-fvisibility-inlines-hidden")
        .warnings(false) // third-party SDK headers are noisy
        .compile("prt_shim");

    // Add the SDK library dirs to the link search path. The PRT core library is
    // in bin/, the codec/extension libraries in lib/. rpaths are set by the
    // cityengine-prt build script, not here, because rustc-link-arg only applies
    // to the emitting crate's own targets.
    for dir in [&bin_dir, &lib_dir] {
        if dir.is_dir() {
            println!("cargo::rustc-link-search=native={}", dir.display());
        }
    }
    println!("cargo::rustc-link-lib=dylib={PRT_CORE_LIB}");

    // Forward paths to dependents as DEP_CITYENGINE_PRT_{INCLUDE,BIN,LIB}.
    println!("cargo::metadata=include={}", include_dir.display());
    println!("cargo::metadata=bin={}", bin_dir.display());
    println!("cargo::metadata=lib={}", lib_dir.display());
}
