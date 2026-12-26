use anyhow::{Context, Result, ensure};
use std::{
    fs::File,
    io,
    path::{Path, PathBuf},
};
fn choose(name: &str, ext: &str) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new()
        .set_title("PinLite · 另存为")
        .set_file_name(name)
        .add_filter(ext.to_uppercase(), &[ext]);
    if let Some(d) = directories::UserDirs::new() {
        dialog = dialog.set_directory(d.picture_dir().unwrap_or(d.home_dir()));
    }
    dialog.save_file().map(|mut p| {
        if p.extension().is_none() {
            p.set_extension(ext);
        }
        p
    })
}
fn write(path: &Path, ext: &str, encode: impl FnOnce(&mut File) -> Result<()>) -> Result<()> {
    ensure!(
        path.extension()
            .and_then(|x| x.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case(ext)),
        "文件扩展名应为 .{ext}"
    );
    let mut file = tempfile::NamedTempFile::new_in(path.parent().context("Missing folder")?)?;
    encode(file.as_file_mut())?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}
pub fn image(img: &image::RgbaImage) -> Result<String> {
    let Some(p) = choose("PinLite.png", "png") else {
        return Ok("已取消保存".into());
    };
    write(&p, "png", |f| Ok(img.write_to(f, image::ImageFormat::Png)?))?;
    Ok(format!("已保存  {}", p.display()))
}
pub fn recording(src: &Path) -> Result<String> {
    let ext = src
        .extension()
        .and_then(|x| x.to_str())
        .context("Invalid recording")?;
    let Some(p) = choose(&src.file_name().unwrap().to_string_lossy(), ext) else {
        return Ok(format!("未另存，录制保留在 {}", src.display()));
    };
    if p != src && !(p.exists() && p.canonicalize()? == src.canonicalize()?) {
        write(&p, ext, |f| {
            io::copy(&mut File::open(src)?, f)?;
            Ok(())
        })
        .with_context(|| format!("未另存，录制保留在 {}", src.display()))?;
        std::fs::remove_file(src)?;
    }
    Ok(format!("已保存  {}", p.display()))
}
#[test]
fn failed_encode_keeps_original() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pin.png");
    std::fs::write(&path, b"original").unwrap();
    assert!(write(&path, "png", |_| anyhow::bail!("failed")).is_err());
    assert_eq!(std::fs::read(path).unwrap(), b"original");
}
