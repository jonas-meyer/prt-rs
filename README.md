# prt-rs

Native Rust bindings for the Esri CityEngine PRT (Procedural Runtime) SDK, the
C++ engine behind CityEngine and PyPRT.

## Crates

- `cityengine-prt-sys`: C++ shim (`shim/prt_shim.{h,cpp}`) plus raw FFI; links the SDK.
- `cityengine-prt`: safe API (RAII handles, builders, `Result` errors).

## Requirements

- Rust >= 1.85 (edition 2024) and a C++20 compiler. Linux x86_64 is the primary target.
- The CityEngine PRT SDK, unpacked locally. The build looks for it at `vendor/cesdk`
  by default (`.cargo/config.toml`); override with `CITYENGINE_SDK_DIR`. The SDK is
  not bundled here; get it from https://github.com/Esri/cityengine-sdk and review its
  Esri license.

## Build

```sh
# No SDK needed: type-check, lint, docs.
cargo check --workspace --all-targets

# With the SDK present, run the examples against an .rpk:
cargo run -p cityengine-prt --example info     -- vendor/cesdk/lib path/to/Building.rpk
cargo run -p cityengine-prt --example generate -- vendor/cesdk/lib path/to/Building.rpk out.glb
```

When the SDK is absent the native build is skipped, so `check`/`clippy`/`doc` work;
linking anything that calls PRT needs the SDK.

## Usage

```rust,ignore
use cityengine_prt::{
    Attributes, ConsoleLogHandler, InitialShape, LogLevel, OutputFormat, Session, Shape,
    set_log_level,
};

let _log = ConsoleLogHandler::new()?;
set_log_level(LogLevel::Info);
println!("PRT {}", cityengine_prt::version()?);

let session = Session::builder().extension_path("vendor/cesdk/lib").build()?;
let rpk = session.resolve_map_from_path("vendor/example_data/data/candler.rpk")?;

// Generate a model from a lot polygon plus rule attributes, as a GLB blob.
let lot = InitialShape::polygon([0.0, 0.0, 0.0, 0.0, 0.0, 100.0, 100.0, 0.0, 100.0, 100.0, 0.0, 0.0]);
let shape = Shape::new(lot, Attributes::new().seed(555));
let glb = session.generate(&rpk, &[shape], OutputFormat::Glb)?;
std::fs::write("out.glb", &glb)?;
```
