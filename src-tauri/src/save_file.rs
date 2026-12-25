//! Writes save files by replacing them in one step: the new content goes to a
//! temporary file first, which is then renamed over the old one. If the app dies
//! or the disk fills up in the middle of a save, the previous file stays intact.

use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Component, Path},
    sync::Mutex,
};

use tauri::{
    ipc::{InvokeBody, Request},
    AppHandle, Manager,
};

// The temporary file has a fixed name, so writes must not overlap.
static WRITE_LOCK: Mutex<()> = Mutex::new(());

/// Replaces a file in the app data folder with the request body.
///
/// Headers: `path` (relative to the app data folder, percent-encoded) and
/// `fsync` (`true` to wait until the data is on the disk before replacing).
#[tauri::command]
pub async fn write_save_file(app: AppHandle, request: Request<'_>) -> Result<(), String> {
    let header = |name: &str| {
        request
            .headers()
            .get(name)
            .ok_or_else(|| format!("missing header: {name}"))
    };
    let path = percent_encoding::percent_decode(header("path")?.as_bytes())
        .decode_utf8()
        .map_err(|e| e.to_string())?;
    let path = Path::new(path.as_ref());
    if !is_inside_base(path) {
        return Err(format!("invalid save file path: {}", path.display()));
    }
    let fsync = header("fsync")?.as_bytes() == b"true";

    let json_bytes: Vec<u8>;
    let data = match request.body() {
        InvokeBody::Raw(data) => data,
        // sent when the webview cannot pass raw bytes, e.g. on Android
        InvokeBody::Json(value) => {
            json_bytes = serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
            &json_bytes
        }
    };

    let base = app.path().app_data_dir().map_err(|e| e.to_string())?;
    replace_file(&base.join(path), data, fsync)
        .map_err(|e| format!("failed to save {}: {e}", path.display()))
}

fn is_inside_base(path: &Path) -> bool {
    path.file_name().is_some() && path.components().all(|c| matches!(c, Component::Normal(_)))
}

fn replace_file(path: &Path, data: &[u8], fsync: bool) -> io::Result<()> {
    let _guard = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    // Renaming over a symlink would replace the link, so work next to the real file.
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut temp = target.clone().into_os_string();
    temp.push(".tmp");

    let result = write_file(Path::new(&temp), data, fsync).and_then(|_| fs::rename(&temp, &target));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn write_file(path: &Path, data: &[u8], fsync: bool) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(data)?;
    if fsync {
        file.sync_all()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("risu-save-{}", uuid::Uuid::new_v4()));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn creates_and_replaces() {
        let dir = TempDir::new();
        let file = dir.0.join("database.bin");
        for (data, fsync) in [(&b"a long first version"[..], true), (&b"second"[..], false)] {
            replace_file(&file, data, fsync).unwrap();
            assert_eq!(fs::read(&file).unwrap(), data);
            assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
        }
    }

    #[test]
    fn failed_write_keeps_the_old_file() {
        let dir = TempDir::new();
        let file = dir.0.join("database.bin");
        fs::write(&file, b"old").unwrap();
        // the temporary file cannot be created
        fs::create_dir(dir.0.join("database.bin.tmp")).unwrap();
        assert!(replace_file(&file, b"new", true).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"old");
    }

    #[test]
    fn failed_rename_removes_the_temporary_file() {
        let dir = TempDir::new();
        let file = dir.0.join("database.bin");
        fs::create_dir_all(file.join("child")).unwrap();
        assert!(replace_file(&file, b"new", true).is_err());
        assert!(!dir.0.join("database.bin.tmp").exists());
    }

    #[cfg(unix)]
    #[test]
    fn keeps_symlinks() {
        let dir = TempDir::new();
        let (real, link) = (dir.0.join("real.bin"), dir.0.join("database.bin"));
        fs::write(&real, b"old").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        replace_file(&link, b"new", true).unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read(&real).unwrap(), b"new");
    }

    #[test]
    fn only_accepts_paths_inside_the_base() {
        assert!(is_inside_base(Path::new("database/database.bin")));
        for path in ["", "../database.bin", "database/../../x", "/etc/passwd"] {
            assert!(!is_inside_base(Path::new(path)), "{path}");
        }
    }
}
