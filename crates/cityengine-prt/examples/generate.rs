//! Generate a model from a Rule Package and write it as a GLB file.
//!
//! ```text
//! cargo run -p cityengine-prt --example generate -- \
//!   vendor/cesdk/lib vendor/example_data/data/candler.rpk out.glb
//! ```

use cityengine_prt::{
    Attributes, ConsoleLogHandler, InitialShape, LogLevel, OutputFormat, Session, Shape,
    set_log_level,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let ext_dir = args
        .next()
        .ok_or("usage: generate <extension-dir> <rpk-path> [out.glb]")?;
    let rpk = args
        .next()
        .ok_or("usage: generate <extension-dir> <rpk-path> [out.glb]")?;
    let out = args.next().unwrap_or_else(|| "out.glb".to_string());

    let _log = ConsoleLogHandler::new()?;
    set_log_level(LogLevel::Warning);

    let session = Session::builder().extension_path(ext_dir).build()?;
    let rules = session.resolve_map_from_path(&rpk)?;

    // A 100 x 100 quad lot on the ground plane (counter-clockwise).
    let lot = InitialShape::polygon([
        0.0, 0.0, 0.0, 0.0, 0.0, 100.0, 100.0, 0.0, 100.0, 100.0, 0.0, 0.0,
    ]);
    let shape = Shape::new(lot, Attributes::new().seed(555));

    let glb = session.generate(&rules, &[shape], OutputFormat::Glb)?;
    std::fs::write(&out, &glb)?;
    println!("wrote {out} ({} bytes)", glb.len());
    Ok(())
}
