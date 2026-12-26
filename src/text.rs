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
pub fn translate(input: &str) -> Result<String> {
    let zh = input
        .chars()
        .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .timeout_global(Some(std::time::Duration::from_secs(30)))
        .build()
        .into();
    let data:serde_json::Value=agent.post("http://127.0.0.1:5000/translate").send_json(serde_json::json!({"q":input,"source":if zh{"zh"}else{"en"},"target":if zh{"en"}else{"zh"},"format":"text"})).context("Start a local LibreTranslate server on port 5000 with en and zh")?.body_mut().read_json()?;
    Ok(data["translatedText"]
        .as_str()
        .context("Invalid translation response")?
        .to_owned())
}
