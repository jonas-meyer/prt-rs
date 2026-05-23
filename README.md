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

# With the SDK present, run the example against an .rpk:
cargo run -p cityengine-prt --example info -- vendor/cesdk/lib path/to/Building.rpk
```

When the SDK is absent the native build is skipped, so `check`/`clippy`/`doc` work;
linking anything that calls PRT needs the SDK.

## Usage

```rust,ignore
use cityengine_prt::{ConsoleLogHandler, LogLevel, Session, set_log_level};

let _log = ConsoleLogHandler::new()?;
set_log_level(LogLevel::Info);
println!("PRT {}", cityengine_prt::version()?);

let session = Session::builder().extension_path("vendor/cesdk/lib").build()?;

let rpk = session.resolve_map_from_path("vendor/example_data/data/candler.rpk")?;
let cgb_key = rpk.find_cgb_key()?;
println!("rule file: {}", rpk.get_string(&cgb_key)?);
```
