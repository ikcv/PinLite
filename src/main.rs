#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod capture;
mod media;
mod scroll;
mod text;
mod ui;
fn main() -> anyhow::Result<()> {
    let mut args = std::env::args_os().skip(1);
    match args.next().and_then(|v| v.into_string().ok()).as_deref() {
        Some("--self-test") => media::demo(&std::path::PathBuf::from(
            args.next().expect("output directory"),
        )),
        Some("--ocr") => {
            let p = args.next().expect("image path");
            println!("{}", text::recognize(image::open(p)?.into_rgba8())?);
            Ok(())
        }
        _ => ui::run(),
    }
}
