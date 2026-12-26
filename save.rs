// SPDX-License-Identifier: AGPL-3.0-or-later
use std::{
    fs::{self, File},
    io,
    os::unix::fs::OpenOptionsExt,
    path::Path,
};
pub fn publish(path: &str, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    let dst = Path::new(path);
    let dir = dst.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp = dir.join(format!(".nitro-{}-{stamp}", std::process::id()));
    let mut file = File::options()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&tmp)?;
    let result = write(&mut file)
        .and_then(|_| file.sync_all())
        .and_then(|_| fs::hard_link(&tmp, dst));
    drop(file);
    let _ = fs::remove_file(tmp);
    result
}
#[test]
fn failed_save_leaves_no_copy() {
    use std::io::Write;
    let dir = std::env::temp_dir().join(format!("nitro-copy-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("new.pdf");
    assert!(publish(path.to_str().unwrap(), |f| {
        f.write_all(b"partial")?;
        Err(io::ErrorKind::WriteZero.into())
    })
    .is_err());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    fs::remove_dir(dir).unwrap();
}
