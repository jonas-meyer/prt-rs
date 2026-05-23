//! Minimal example: print the PRT version, enable console logging, initialize a
//! session, load a Rule Package and print its rule-file key.
//!
//! Requires the SDK at build/run time:
//!
//! ```text
//! CITYENGINE_SDK_DIR=/opt/cesdk \
//!   cargo run -p cityengine-prt --example info -- /opt/cesdk/lib /data/Building.rpk
//! ```

use cityengine_prt::{ConsoleLogHandler, LogLevel, Session, set_log_level};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let ext_dir = args
        .next()
        .ok_or("usage: info <extension-dir> <rpk-path>")?;
    let rpk = args
        .next()
        .ok_or("usage: info <extension-dir> <rpk-path>")?;

    println!("PRT version: {}", cityengine_prt::version()?);

    let _log = ConsoleLogHandler::new()?;
    set_log_level(LogLevel::Info);

    let session = Session::builder()
        .extension_path(ext_dir)
        .log_level(LogLevel::Info)
        .build()?;

    let resolve_map = session.resolve_map_from_path(&rpk)?;
    let cgb_key = resolve_map.find_cgb_key()?;
    println!("rule file key: {cgb_key}");
    println!("rule file URI: {}", resolve_map.get_string(&cgb_key)?);

    Ok(())
}
