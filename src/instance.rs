use std::{
    fs::{File, OpenOptions},
    io,
    path::Path,
};
pub fn acquire(folder: &Path) -> io::Result<Option<File>> {
    std::fs::create_dir_all(folder)?;
    let f = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(folder.join("desktop.lock"))?;
    match f.try_lock() {
        Ok(()) => Ok(Some(f)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => Err(e),
    }
}
#[test]
fn one_instance_and_recovery() {
    let folder = std::env::temp_dir().join(format!("pinlite-lock-{}", std::process::id()));
    let lock = acquire(&folder).unwrap().unwrap();
    assert!(acquire(&folder).unwrap().is_none());
    drop(lock);
    assert!(acquire(&folder).unwrap().is_some());
    let _ = std::fs::remove_file(folder.join("desktop.lock"));
    let _ = std::fs::remove_dir(folder);
}
