use crate::{media::Movie, scroll::offset};
use anyhow::{Context, Result, ensure};
use image::{
    RgbaImage,
    imageops::{FilterType, resize},
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Shot,
    Gif,
    Video,
    Scroll,
}
#[derive(Clone, Copy)]
pub struct Area {
    pub id: u32,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}
pub fn folder() -> Result<PathBuf> {
    let dirs = directories::UserDirs::new().context("No home directory")?;
    let path = dirs
        .picture_dir()
        .unwrap_or(dirs.home_dir())
        .join("PinLite");
    std::fs::create_dir_all(&path)?;
    Ok(path)
}
fn filename(ext: &str) -> Result<PathBuf> {
    Ok(folder()?.join(format!(
        "PinLite-{}.{}",
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis(),
        ext
    )))
}
pub enum Output {
    Image(RgbaImage),
    Saved(PathBuf),
    Words(Vec<pure_onnx_ocr::OcrResult>),
    Translation(String),
}
pub fn run(
    area: Area,
    mode: Mode,
    stop: Arc<AtomicBool>,
    notify: impl Fn(String),
    preview: impl Fn(RgbaImage),
) -> Result<Output> {
    let monitor = xcap::Monitor::all()?
        .into_iter()
        .find(|m| m.id().ok() == Some(area.id))
        .context("Display disconnected")?;
    let grab = || {
        monitor
            .capture_region(area.x, area.y, area.w, area.h)
            .context("Capture failed. Check screen recording permissions.")
    };
    thread::sleep(Duration::from_millis(if mode == Mode::Gif {
        65
    } else {
        180
    }));
    ensure!(!stop.load(Ordering::Acquire), "Cancelled");
    let first = grab()?;
    if mode == Mode::Shot {
        return Ok(Output::Image(first));
    }
    let (w, h) = first.dimensions();
    ensure!(w >= 32 && h >= 32, "Choose at least 32 x 32 pixels");
    if mode == Mode::Scroll {
        let mut last = first;
        let mut pixels = last.as_raw().clone();
        let mut frames = 1;
        preview(mini(&pixels, w));
        notify("长图 · 1".into());
        while !stop.load(Ordering::Acquire) {
            thread::sleep(Duration::from_millis(360));
            if stop.load(Ordering::Acquire) {
                break;
            }
            let next = grab()?;
            ensure!(next.dimensions() == (w, h), "Display size changed");
            if next == last {
                continue;
            }
            let d = offset(&last, &next, w as usize, h as usize);
            if d < 0 {
                notify("请回滚少许".into());
                continue;
            }
            if d == 0 {
                continue;
            }
            let bytes = d as usize * w as usize * 4;
            if pixels.len() + bytes > 200_000_000 {
                break;
            }
            pixels.extend_from_slice(&next.as_raw()[next.len() - bytes..]);
            last = next;
            frames += 1;
            preview(mini(&pixels, w));
            notify(format!("长图 · {frames}"));
        }
        return Ok(Output::Image(
            RgbaImage::from_raw(w, (pixels.len() / 4 / w as usize) as u32, pixels)
                .context("Invalid stitched image")?,
        ));
    }
    let gif = mode == Mode::Gif;
    let path = filename(if gif { "gif" } else { "mp4" })?;
    record(first, gif, path, stop, grab, notify)
}
fn record(
    first: RgbaImage,
    gif: bool,
    path: PathBuf,
    stop: Arc<AtomicBool>,
    grab: impl Fn() -> Result<RgbaImage>,
    notify: impl Fn(String),
) -> Result<Output> {
    let (w, h) = first.dimensions();
    let tmp = path.with_extension("part");
    let scale = ((if gif { 1024.0 } else { 1600.0 }) / w.max(h) as f64).min(1.);
    let (tw, th) = (
        ((w as f64 * scale) as u32 & !1).max(16),
        ((h as f64 * scale) as u32 & !1).max(16),
    );
    let convert = |im: RgbaImage| {
        if im.dimensions() == (tw, th) {
            im
        } else {
            resize(&im, tw, th, FilterType::Triangle)
        }
    };
    let mut movie = Movie::open(&tmp, gif, tw, th)?;
    let start = Instant::now();
    let mut stamp = start;
    let mut frame = convert(first);
    let step = Duration::from_millis(if gif { 83 } else { 66 });
    notify("录制中".into());
    loop {
        thread::sleep(step.saturating_sub(stamp.elapsed()));
        let done = stop.load(Ordering::Acquire);
        let next = if done { None } else { Some(grab()) };
        let now = Instant::now();
        movie.push(frame, (now - stamp).as_millis().clamp(1, 60000) as u32)?;
        stamp = now;
        match next {
            Some(Ok(n)) => frame = convert(n),
            Some(Err(e)) => {
                movie.finish()?;
                std::fs::rename(&tmp, &path)?;
                anyhow::bail!("Capture interrupted. Saved {}: {e}", path.display())
            }
            None => break,
        }
        notify(format!("录制中 · {}s", start.elapsed().as_secs()));
    }
    movie.finish()?;
    std::fs::rename(tmp, &path)?;
    Ok(Output::Saved(path))
}

// Sample the stitched buffer directly, without copying a full long image.
fn mini(data: &[u8], width: u32) -> RgbaImage {
    let height = (data.len() / 4 / width as usize) as u32;
    let ratio = (184. / width as f32).min(400. / height as f32).min(1.);
    let w = ((width as f32 * ratio) as u32).max(1);
    let h = ((height as f32 * ratio) as u32).max(1);
    RgbaImage::from_fn(w, h, |x, y| {
        let sx = x * (width - 1) / (w - 1).max(1);
        let sy = y * (height - 1) / (h - 1).max(1);
        let i = ((sy * width + sx) * 4) as usize;
        image::Rgba(data[i..i + 4].try_into().unwrap())
    })
}
#[test]
fn preview_includes_last_row() {
    let mut pixels = vec![0; 400 * 1000 * 4];
    pixels[399600 * 4..].fill(255);
    let thumb = mini(&pixels, 400);
    assert_eq!(thumb.dimensions(), (160, 400));
    assert_eq!(thumb.get_pixel(0, 399).0, [255; 4]);
}

#[test]
fn stop_finalizes_video() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("test.mp4");
    let stop = Arc::new(AtomicBool::new(false));
    let signal = stop.clone();
    let count = std::cell::Cell::new(0);
    let frame = || RgbaImage::from_pixel(160, 96, image::Rgba([20, 70, 200, 255]));
    record(
        frame(),
        false,
        path.clone(),
        stop,
        || {
            count.set(count.get() + 1);
            if count.get() == 2 {
                signal.store(true, Ordering::Release);
            }
            ensure!(count.get() < 5, "stop was ignored");
            Ok(frame())
        },
        |_| {},
    )?;
    assert!(!path.with_extension("part").exists());
    let file = std::fs::File::open(path)?;
    let len = file.metadata()?.len();
    let r = mp4::Mp4Reader::read_header(file, len)?;
    assert_eq!(r.sample_count(1)?, 3);
    Ok(())
}
