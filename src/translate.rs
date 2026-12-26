use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf};
pub fn direction(input: &str) -> &'static str {
    if input
        .chars()
        .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
    {
        "zh-en"
    } else {
        "en-zh"
    }
}
fn store(pair: &str) -> Result<PathBuf> {
    let root = if let Some(p) = std::env::var_os("PINLITE_TRANSLATION_DIR") {
        PathBuf::from(p)
    } else {
        std::env::current_exe()?
            .parent()
            .context("No app directory")?
            .join("translation")
    };
    Ok(root.join(pair))
}
fn records(pair: &str) -> serde_json::Value {
    let v: serde_json::Value = serde_json::from_str(include_str!("models.json")).unwrap();
    v[pair].clone()
}
pub fn run(input: &str) -> Result<String> {
    ensure!(!input.trim().is_empty(), "请选择文字");
    let pair = direction(input);
    let dir = store(pair)?;
    for (name, spec) in records(pair).as_object().unwrap() {
        let data = fs::read(dir.join(name)).context("缺少离线模型，请完整解压安装包")?;
        ensure!(
            format!("{:x}", Sha256::digest(data)) == spec["expanded"],
            "语言包校验失败，请重新解压"
        )
    }
    let vocab = |name: &str| {
        if pair == "zh-en" {
            dir.join("vocab")
        } else {
            dir.join(name)
        }
    };
    let engine =
        fxtranslate::engine::Engine::load(dir.join("model"), vocab("srcvocab"), vocab("trgvocab"))
            .map_err(anyhow::Error::msg)?;
    Ok(input
        .lines()
        .map(|line| {
            if line.trim().is_empty() {
                String::new()
            } else {
                engine.translate_long(line)
            }
        })
        .collect::<Vec<_>>()
        .join("\n"))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn directions() {
        assert_eq!(direction("Hello world"), "en-zh");
        assert_eq!(direction("你好"), "zh-en");
    }
    #[test]
    #[ignore = "requires bundled translation files"]
    fn bundled() -> Result<()> {
        for sentence in ["The weather is nice today.", "今天天气很好。"] {
            let result = run(sentence)?;
            println!("{sentence} => {result}");
            ensure!(!result.is_empty() && result != sentence);
        }
        Ok(())
    }
}
