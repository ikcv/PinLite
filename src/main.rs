#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod capture;
mod instance;
mod media;
mod save;
mod scroll;
mod text;
mod translate;
mod tray;
mod ui;
fn main() -> anyhow::Result<()> {
    let mut args = std::env::args_os().skip(1);
    match args.next().and_then(|v| v.into_string().ok()).as_deref() {
        Some("--version" | "-V") => {
            println!("PinLite {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("--help" | "-h") => {
            println!(
                "pinlite [--version | --capabilities [NEW.json] | --ocr INPUT [NEW.txt] | --self-test EMPTY_DIR]\nNo arguments: start desktop app. CLI operations do not capture the screen."
            );
            Ok(())
        }
        Some("--capabilities") => emit(include_str!("../capabilities.json"), args.next()),
        Some("--self-test") => media::demo(&std::path::PathBuf::from(
            args.next()
                .ok_or_else(|| anyhow::anyhow!("Pass an empty output directory"))?,
        )),
        Some("--ocr") => {
            let p = args
                .next()
                .ok_or_else(|| anyhow::anyhow!("Pass an input image"))?;
            emit(&text::recognize(image::open(p)?.into_rgba8())?, args.next())
        }
        None => {
            let dirs = directories::ProjectDirs::from("io", "ikcv", "PinLite")
                .ok_or_else(|| anyhow::anyhow!("Missing user directory"))?;
            let Some(_guard) = instance::acquire(dirs.data_local_dir())? else {
                return Ok(());
            };
            ui::run()
        }
        Some(_) => anyhow::bail!("Unknown command. Use --help"),
    }
}
fn emit(data: &str, file: Option<std::ffi::OsString>) -> anyhow::Result<()> {
    use std::io::Write;
    if let Some(path) = file {
        std::fs::File::create_new(path)?.write_all(data.as_bytes())?
    } else {
        println!("{data}")
    }
    Ok(())
}
