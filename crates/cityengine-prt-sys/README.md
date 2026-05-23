# cityengine-prt-sys

Low-level FFI bindings to a hand-written C ABI shim around the Esri **CityEngine
PRT** (Procedural Runtime) C++ SDK. This is the `-sys` layer of the
[`prt-rs`](https://github.com/jonasmo/prt-rs) workspace.

Most users want the safe [`cityengine-prt`](https://crates.io/crates/cityengine-prt)
crate instead. This crate exposes only the raw `extern "C"` surface and opaque
handle types.

## What `build.rs` does

- Compiles the C++ shim in `shim/prt_shim.{h,cpp}` (via the `cc` crate, C++17)
  against the SDK headers and links `com.esri.prt.core`.
- Locates the SDK through `CITYENGINE_SDK_DIR` (with optional
  `CITYENGINE_PRT_INCLUDE_DIR` / `CITYENGINE_PRT_LIB_DIR` overrides).
- Skips the native build when the SDK is absent, so `cargo check`/`clippy`/`doc`
  still work; declares `links = "cityengine_prt"` so the forwarded link
  directives reach dependents automatically.

The shim binds a *curated* C surface by hand (no `bindgen`), which keeps the
build free of a `libclang` dependency and showcases the Rust 2024 `unsafe extern`
/ `safe fn` idiom. As the surface grows, generating it with `bindgen` from
`prt_shim.h` is a drop-in alternative.
