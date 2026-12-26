#[path = "../../src/instance.rs"]
mod instance;
mod media;
use std::{
    ffi::{c_char, CStr},
    fs,
    os::unix::ffi::OsStrExt,
    path::Path,
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
};
extern "C" {
    fn app_run(test: bool) -> i32;
    fn deliver(data: *const u8, len: usize, status: i32);
}
static BUSY: AtomicBool = AtomicBool::new(false);
#[no_mangle]
extern "C" fn zoom(current: f64, delta: f64) -> f64 {
    (current * 1.1_f64.powf(delta.clamp(-3., 3.))).clamp(0.05, 8.)
}
#[no_mangle]
unsafe extern "C" fn save_png(path: *const c_char, bytes: *const u8, len: usize) -> bool {
    if path.is_null() || bytes.is_null() || len == 0 {
        return false;
    }
    let p = Path::new(std::ffi::OsStr::from_bytes(CStr::from_ptr(path).to_bytes()));
    atomic_save(p, std::slice::from_raw_parts(bytes, len)).is_ok()
}
fn atomic_save(p: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let temp = p.with_file_name(format!(".pinlite-{}.tmp", std::process::id()));
    let mut f = fs::File::create_new(&temp)?;
    let result = f.write_all(data).and_then(|_| fs::rename(&temp, p));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
fn outcome(ok: bool, data: &[u8]) -> i32 {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") && ok {
        1
    } else if data.is_empty() {
        0
    } else {
        -1
    }
}
fn select() -> std::io::Result<(Vec<u8>, i32)> {
    use std::os::unix::fs::DirBuilderExt;
    let dir = std::env::temp_dir().join(format!(
        "pinlite-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    fs::DirBuilder::new().mode(0o700).create(&dir)?;
    let file = dir.join("selection.png");
    let result = Command::new("/usr/sbin/screencapture")
        .args(["-i", "-x", "-t", "png"])
        .arg(&file)
        .output();
    let bytes = fs::read(&file);
    let _ = fs::remove_file(&file);
    let _ = fs::remove_dir(&dir);
    let output = result?;
    let data = match bytes {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && output.stderr.is_empty() => vec![],
        Err(e) => return Err(e),
    };
    let state = outcome(output.status.success(), &data);
    Ok((data, state))
}
#[no_mangle]
extern "C" fn capture() {
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    if std::thread::Builder::new()
        .spawn(|| {
            let (data, state) = select().unwrap_or((vec![], -1));
            BUSY.store(false, Ordering::Release);
            unsafe { deliver(data.as_ptr(), data.len(), state) }
        })
        .is_err()
    {
        BUSY.store(false, Ordering::Release);
        unsafe { deliver(std::ptr::null(), 0, -1) }
    }
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--version") => {
            println!("PinLite {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Some("--capabilities") => {
            println!("{}", include_str!("../../capabilities.json"));
            return;
        }
        Some("--gif-test") if args.len() == 4 => {
            extern "C" {
                fn convert_gif(src: *const c_char, dst: *const c_char) -> bool;
            }
            let src = std::ffi::CString::new(&*args[2]).unwrap();
            let dst = std::ffi::CString::new(&*args[3]).unwrap();
            std::process::exit(if unsafe { convert_gif(src.as_ptr(), dst.as_ptr()) } {
                0
            } else {
                1
            });
        }
        Some("--idle-test" | "--self-test") | None => {}
        _ => {
            println!(
                "pinlite [--version | --capabilities | --self-test | --gif-test input.mp4 new.gif]"
            );
            return;
        }
    }
    if std::env::args().any(|a| a == "--idle-test") {
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(12));
            std::process::exit(0);
        });
    }
    let test = std::env::args().any(|a| a == "--self-test");
    let _guard = if test {
        None
    } else {
        let folder = std::path::PathBuf::from(std::env::var_os("HOME").expect("HOME"))
            .join("Library/Application Support/PinLite");
        match instance::acquire(&folder).expect("PinLite instance lock") {
            Some(file) => Some(file),
            None => return,
        }
    };
    std::process::exit(unsafe { app_run(test) })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounds() {
        assert_eq!(zoom(8., 1.), 8.);
        assert_eq!(zoom(0.05, -2.), 0.05);
        assert!((zoom(zoom(1., 1.), -1.) - 1.).abs() < 1e-6)
    }
    #[test]
    fn cancel() {
        assert_eq!(outcome(false, &[]), 0);
        assert_eq!(outcome(true, b"bad"), -1);
        assert_eq!(outcome(true, b"\x89PNG\r\n\x1a\n"), 1)
    }
    #[test]
    fn replace() {
        let p = std::env::temp_dir().join(format!("pinlite-test-{}", std::process::id()));
        fs::File::create_new(&p).unwrap();
        atomic_save(&p, b"test").unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"test");
        fs::remove_file(p).unwrap();
    }
}
