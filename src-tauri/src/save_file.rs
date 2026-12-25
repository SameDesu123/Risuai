//! Writes save files by replacing them in one step: the new content goes to a
//! temporary file first, which is then renamed over the old one. If the app dies
//! or the disk fills up in the middle of a save, the previous file stays intact.

use std::{
    borrow::Cow,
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

    let data = body_bytes(request.body())?;

    let base = app.path().app_data_dir().map_err(|e| e.to_string())?;
    replace_file(&base.join(path), &data, fsync)
        .map_err(|e| format!("failed to save {}: {e}", path.display()))
}

fn body_bytes(body: &InvokeBody) -> Result<Cow<'_, [u8]>, String> {
    match body {
        InvokeBody::Raw(data) => Ok(Cow::Borrowed(data)),
        // An array of numbers, sent when the webview cannot pass raw bytes, e.g. on Android.
        // It takes many times the size of the save, so it must not be cloned.
        InvokeBody::Json(value) => value
            .as_array()
            .and_then(|items| {
                items
                    .iter()
                    .map(|item| u8::try_from(item.as_u64()?).ok())
                    .collect::<Option<Vec<u8>>>()
            })
            .map(Cow::Owned)
            .ok_or_else(|| "save data is not an array of bytes".to_string()),
    }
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

    let result =
        write_file(Path::new(&temp), data, fsync).and_then(|_| rename(Path::new(&temp), &target));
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

fn rename(from: &Path, to: &Path) -> io::Result<()> {
    // Windows refuses to replace a file that another program, such as an antivirus or
    // a sync client, has open. Usually it is closed again right away, so try a few times.
    #[cfg(windows)]
    for _ in 0..10 {
        const ERROR_ACCESS_DENIED: i32 = 5;
        const ERROR_SHARING_VIOLATION: i32 = 32;
        match fs::rename(from, to) {
            Err(e)
                if matches!(
                    e.raw_os_error(),
                    Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION)
                ) =>
            {
                std::thread::sleep(std::time::Duration::from_millis(50))
            }
            result => return result,
        }
    }
    fs::rename(from, to)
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
        for (data, fsync) in [
            (&b"a long first version"[..], true),
            (&b"second"[..], false),
        ] {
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

    #[test]
    fn overwrites_a_leftover_temporary_file() {
        let dir = TempDir::new();
        let file = dir.0.join("database.bin");
        // longer than the new content, as left by a save that was killed
        fs::write(dir.0.join("database.bin.tmp"), b"a cut-off longer save").unwrap();
        replace_file(&file, b"new", true).unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"new");
        assert!(!dir.0.join("database.bin.tmp").exists());
    }

    #[test]
    fn readers_never_see_a_partial_file() {
        const SIZE: usize = 1 << 20;
        let dir = TempDir::new();
        let file = dir.0.join("database.bin");
        replace_file(&file, &vec![0; SIZE], false).unwrap();
        std::thread::scope(|scope| {
            let writers: Vec<_> = (1..=4u8)
                .map(|id| {
                    let file = &file;
                    scope.spawn(move || {
                        for _ in 0..20 {
                            replace_file(file, &vec![id; SIZE], false).unwrap();
                        }
                    })
                })
                .collect();
            while !writers.iter().all(|w| w.is_finished()) {
                let data = fs::read(&file).unwrap();
                assert_eq!(data.len(), SIZE);
                assert!(data.iter().all(|b| *b == data[0]));
            }
        });
    }

    #[test]
    fn reads_raw_and_json_bodies() {
        let bytes = vec![0, 127, 255];
        let raw = InvokeBody::Raw(bytes.clone());
        assert_eq!(*body_bytes(&raw).unwrap(), bytes);
        assert_eq!(
            *body_bytes(&serde_json::json!(bytes).into()).unwrap(),
            bytes
        );
        for invalid in [serde_json::json!([256]), serde_json::json!({ "0": 1 })] {
            assert!(body_bytes(&invalid.into()).is_err());
        }
    }

    #[cfg(windows)]
    #[test]
    fn waits_for_a_file_in_use() {
        use std::os::windows::fs::OpenOptionsExt;
        const SHARE_READ_WRITE: u32 = 3; // no FILE_SHARE_DELETE, which blocks the rename

        let dir = TempDir::new();
        let file = dir.0.join("database.bin");
        fs::write(&file, b"old").unwrap();
        let open = || {
            let mut options = File::options();
            options.read(true).share_mode(SHARE_READ_WRITE);
            options.open(&file).unwrap()
        };

        let handle = open();
        assert!(replace_file(&file, b"new", true).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"old");
        assert!(!dir.0.join("database.bin.tmp").exists());
        drop(handle);

        let handle = open();
        let closer = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(150));
            drop(handle);
        });
        replace_file(&file, b"new", true).unwrap();
        closer.join().unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"new");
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
