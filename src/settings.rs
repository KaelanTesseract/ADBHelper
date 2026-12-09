use std::{io, path::PathBuf};

#[cfg(test)]
pub fn file(name: &str) -> io::Result<PathBuf> {
    Ok(std::env::temp_dir()
        .join(format!("adbhelper-test-{}", std::process::id()))
        .join("ADBHelper")
        .join(name))
}

#[cfg(not(test))]
pub fn file(name: &str) -> io::Result<PathBuf> {
    let directory = if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
    };
    directory
        .filter(|path| path.is_absolute())
        .map(|path| path.join("ADBHelper").join(name))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "User configuration folder unavailable",
            )
        })
}

pub fn write(name: &str, bytes: &[u8]) -> io::Result<()> {
    let path = file(name)?;
    std::fs::create_dir_all(path.parent().expect("settings file has a directory"))?;
    // One temporary file per write, so two writes of the same file (tests run
    // in parallel threads) never share it.
    static WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let write = WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let temporary = path.with_extension(format!("{}.{write}.tmp", std::process::id()));
    if let Err(error) = std::fs::write(&temporary, bytes) {
        let _ = std::fs::remove_file(&temporary);
        return Err(error);
    }
    let result = std::fs::rename(&temporary, path);
    if result.is_err() {
        let _ = std::fs::remove_file(temporary);
    }
    result
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_builds_never_use_the_real_settings_folder() {
        let path = super::file("x.json").unwrap();
        assert!(path.starts_with(std::env::temp_dir()));
    }
}
