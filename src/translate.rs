use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf, time::Duration};
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Offline,
    Online,
    Local,
}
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
        directories::ProjectDirs::from("io", "ikcv", "PinLite")
            .context("Cannot locate app data")?
            .data_local_dir()
            .join("translation")
    };
    Ok(root.join(pair))
}
fn records(pair: &str) -> serde_json::Value {
    let v: serde_json::Value = serde_json::from_str(include_str!("models.json")).unwrap();
    v[pair].clone()
}
pub fn installed(pair: &str) -> bool {
    let Ok(dir) = store(pair) else { return false };
    records(pair)
        .as_object()
        .is_some_and(|set| set.keys().all(|name| dir.join(name).is_file()))
}
pub fn install(pair: &str) -> Result<()> {
    let dir = store(pair)?;
    fs::create_dir_all(&dir)?;
    let client: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(150)))
        .build()
        .into();
    for (name, spec) in records(pair).as_object().context("Unknown direction")? {
        let path = dir.join(name);
        let hash = spec["expanded"].as_str().unwrap();
        if path.is_file() && format!("{:x}", Sha256::digest(fs::read(&path)?)) == hash {
            continue;
        }
        let compressed = client
            .get(spec["url"].as_str().unwrap())
            .call()?
            .body_mut()
            .with_config()
            .limit(spec["size"].as_u64().unwrap() + 1)
            .read_to_vec()?;
        ensure!(
            format!("{:x}", Sha256::digest(&compressed)) == spec["sha256"],
            "Download hash mismatch"
        );
        let bytes = fxtranslate::cache::verify_and_decompress(&compressed, Some(hash))
            .map_err(anyhow::Error::msg)?;
        let tmp = dir.join(format!(".{name}-{}.part", std::process::id()));
        fs::write(&tmp, &bytes)?;
        if path.is_file() {
            fs::remove_file(&path)?
        }
        fs::rename(tmp, path)?;
    }
    Ok(())
}
fn offline(input: &str) -> Result<String> {
    let pair = direction(input);
    let dir = store(pair)?;
    for (name, spec) in records(pair).as_object().unwrap() {
        let data = fs::read(dir.join(name)).context("Install the offline language pack first")?;
        ensure!(
            format!("{:x}", Sha256::digest(data)) == spec["expanded"],
            "Reinstall the offline pack"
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
fn chunks(mut s: &str) -> Vec<&str> {
    let mut out = vec![];
    while s.len() > 480 {
        let mut end = 480;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        if let Some((i, c)) = s[..end]
            .char_indices()
            .rev()
            .find(|(i, c)| *i > 200 && (c.is_whitespace() || "。！？.!?".contains(*c)))
        {
            end = i + c.len_utf8();
        }
        out.push(&s[..end]);
        s = &s[end..];
    }
    if !s.is_empty() {
        out.push(s)
    }
    out
}
fn online(input: &str) -> Result<String> {
    ensure!(
        input.len() <= 4800,
        "Select a shorter passage (up to 4800 bytes)"
    );
    let pair = if direction(input) == "zh-en" {
        "zh-CN|en"
    } else {
        "en|zh-CN"
    };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .into();
    let mut out = vec![];
    for chunk in chunks(input) {
        let d: serde_json::Value = agent
            .get("https://api.mymemory.translated.net/get")
            .query("q", chunk)
            .query("langpair", pair)
            .call()
            .map_err(|_| anyhow::anyhow!("MyMemory unavailable. Check network or quota."))?
            .body_mut()
            .read_json()?;
        ensure!(
            d["responseStatus"] == 200 || d["responseStatus"] == "200",
            "MyMemory declined the request. Check usage limits."
        );
        out.push(
            d["responseData"]["translatedText"]
                .as_str()
                .context("No translation")?
                .to_string(),
        );
    }
    Ok(out.join("\n"))
}
pub fn run(input: &str, mode: Mode) -> Result<String> {
    ensure!(!input.trim().is_empty(), "Select or paste text");
    match mode {
        Mode::Offline => offline(input),
        Mode::Online => online(input),
        Mode::Local => crate::text::translate(input),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_utf8() {
        let text = "hello 世界你好! ".repeat(105);
        let a = chunks(&text);
        assert!(a.iter().all(|p| p.len() <= 480));
        assert_eq!(a.concat(), text);
    }
    #[test]
    fn directions() {
        assert_eq!(direction("Hello world"), "en-zh");
        assert_eq!(direction("你好"), "zh-en");
    }
    #[test]
    #[ignore = "downloads verified language packs into PINLITE_TRANSLATION_DIR; sends one synthetic test phrase to MyMemory"]
    fn services() -> Result<()> {
        ensure!(std::env::var_os("PINLITE_TRANSLATION_DIR").is_some());
        for sentence in ["The weather is nice today.", "今天天气很好。"] {
            install(direction(sentence))?;
            let result = offline(sentence)?;
            println!("{sentence} => {result}");
            ensure!(!result.is_empty() && result != sentence);
        }
        let result = online("The weather is nice today.")?;
        println!("MyMemory => {result}");
        ensure!(!result.is_empty());
        Ok(())
    }
}
