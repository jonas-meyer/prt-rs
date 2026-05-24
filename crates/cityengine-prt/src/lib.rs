//! # cityengine-prt
//!
//! Safe Rust bindings for the Esri CityEngine **PRT** (Procedural Runtime) SDK.
//! PRT is the engine behind CityEngine and PyPRT that turns CGA Rule Packages
//! (`.rpk`) plus initial shapes into generated 3D models.
//!
//! This crate is the high-level layer of the `prt-rs` workspace. It wraps the
//! raw FFI in [`cityengine-prt-sys`](cityengine_prt_sys) with RAII handles,
//! builders and a [`Result`]-based error type, so you never touch a raw pointer
//! or a `prt::Status` code directly.
//!
//! ## Status
//!
//! Experimental. Implemented: session/init, version and status reporting,
//! console logging, Rule-Package ([`ResolveMap`]) loading, and model generation
//! ([`Session::generate`]) to a self-contained GLB blob.
//!
//! ## Native dependency
//!
//! The underlying shim links the CityEngine PRT SDK, located at build time via
//! the `CITYENGINE_SDK_DIR` environment variable. `cargo check`, `clippy` and
//! `doc` work without the SDK; building a binary, test or example that calls
//! into PRT requires it. See the workspace `README.md`.
//!
//! ## Example
//!
//! ```ignore
//! use cityengine_prt::{
//!     Attributes, ConsoleLogHandler, InitialShape, LogLevel, OutputFormat, Session, Shape,
//!     set_log_level,
//! };
//!
//! let _log = ConsoleLogHandler::new()?;
//! set_log_level(LogLevel::Info);
//! println!("PRT {}", cityengine_prt::version()?);
//!
//! let session = Session::builder().extension_path("/opt/cesdk/lib").build()?;
//! let rpk = session.resolve_map_from_path("/data/Building.rpk")?;
//!
//! // Generate a model from a lot polygon plus rule attributes, as a GLB blob.
//! let lot = InitialShape::polygon([0.0, 0.0, 0.0, 0.0, 0.0, 100.0, 100.0, 0.0, 100.0, 100.0, 0.0, 0.0]);
//! let shape = Shape::new(lot, Attributes::new().seed(555));
//! let glb = session.generate(&rpk, &[shape], OutputFormat::Glb)?;
//! std::fs::write("out.glb", &glb)?;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod error;
mod generate;
mod log;
mod resolve_map;
mod session;
mod util;

pub use error::{Error, Result};
pub use generate::{Attributes, InitialShape, OutputFormat, Shape};
pub use log::{ConsoleLogHandler, LogLevel, set_log_level};
pub use resolve_map::ResolveMap;
pub use session::{Session, SessionBuilder};

use cityengine_prt_sys as sys;

/// Return the PRT runtime version string (for example `"3.2.10650"`).
pub fn version() -> Result<String> {
    util::take_string(sys::prt_version())
}
