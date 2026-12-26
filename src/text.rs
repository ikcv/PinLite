use anyhow::{Context, Result, ensure};
use std::path::PathBuf;
pub fn models() -> Result<PathBuf> {
    let bin = std::env::current_exe()?;
    let parent = bin.parent().context("No app directory")?;
    let path = std::env::var_os("PINLITE_MODELS")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            if cfg!(target_os = "macos") && parent.ends_with("Contents/MacOS") {
                parent.join("../Resources/models")
            } else {
                parent.join("models")
            }
        });
    ensure!(
        path.join("det/inference.onnx").is_file(),
        "Keep models/ beside PinLite or set PINLITE_MODELS"
    );
    Ok(path)
}
pub fn recognize(image: image::RgbaImage) -> Result<String> {
    Ok(regions(image)?
        .into_iter()
        .map(|line| line.text)
        .collect::<Vec<_>>()
        .join("\n"))
}
pub fn regions(image: image::RgbaImage) -> Result<Vec<pure_onnx_ocr::OcrResult>> {
    let base = models()?;
    let engine = pure_onnx_ocr::OcrEngineBuilder::new()
        .det_model_dir(base.join("det"))
        .rec_model_dir(base.join("rec"))
        .build()
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let lines = engine
        .run_from_image(&image::DynamicImage::ImageRgba8(image))
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(lines
        .into_iter()
        .filter(|line| !line.text.trim().is_empty())
        .collect())
}
