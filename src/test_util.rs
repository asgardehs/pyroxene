//! Helpers shared by the tests of several modules.

use std::path::{Path, PathBuf};

/// Makes `link` lead to the folder `target`: a symlink, or on Windows a junction, which needs no
/// special rights. False if the system won't make one.
pub fn link_folder(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link).is_ok();
    #[cfg(windows)]
    let made = std::process::Command::new("cmd")
        .arg("/C")
        .arg("mklink")
        .arg("/J")
        .arg(link)
        .arg(target)
        .output()
        .is_ok_and(|o| o.status.success());
    made
}

/// Removes a link made by `link_folder`, leaving what it leads to alone.
pub fn unlink_folder(link: &Path) {
    #[cfg(windows)]
    let _ = std::fs::remove_dir(link);
    #[cfg(unix)]
    let _ = std::fs::remove_file(link);
}

/// A path that isn't Unicode, which JSON can't hold. The file doesn't exist: macOS wouldn't make it.
pub fn non_unicode_path() -> PathBuf {
    #[cfg(unix)]
    let name: std::ffi::OsString = std::os::unix::ffi::OsStringExt::from_vec(b"caf\xe9.md".to_vec());
    #[cfg(windows)]
    let name: std::ffi::OsString = std::os::windows::ffi::OsStringExt::from_wide(&[0x63, 0xD800, 0x2E, 0x6D, 0x64]);
    std::env::temp_dir().join(name)
}

/// A folder in `dir` with a network address, and that address (`\\server\share`). On Windows it's this
/// computer's own share of the drive, which only an administrator can open: for anyone else there's
/// nothing there. Elsewhere such an address is an ordinary name, so the folder is called that.
pub fn network_folder(dir: &Path) -> (PathBuf, String) {
    let (folder, address) = if cfg!(windows) {
        let folder = dir.join("share");
        let address = format!(r"\\127.0.0.1\{}", folder.display().to_string().replacen(':', "$", 1));
        (folder, address)
    } else {
        let address = r"\\server\share".to_string();
        (dir.join(&address), address)
    };
    std::fs::create_dir_all(&folder).unwrap();
    (folder, address)
}
