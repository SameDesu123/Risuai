//! `/api/*`: the key-value storage behind `src/ts/storage/nodeStorage.ts`.
//!
//! Each key is stored as one file in the save folder, named by the hex encoding of the
//! key's UTF-8 bytes, exactly as the Node server does it.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};

use super::{Shared, json_error};

/// Suffix of the temporary files writes go through. Leftovers from a crash are
/// removed by [`remove_stale_temp_files`].
const TEMP_MARKER: &str = ".risu-gpui-tmp-";

/// The session cookie already proved who is asking, so the password step of the
/// Node server is skipped.
pub async fn test_auth() -> Response {
    Json(json!({ "status": "success" })).into_response()
}

pub async fn login() -> Response {
    json_error(
        StatusCode::BAD_REQUEST,
        "The desktop app does not use a password",
    )
}

pub async fn set_password() -> Response {
    json_error(
        StatusCode::BAD_REQUEST,
        "The desktop app does not use a password",
    )
}

#[derive(Deserialize)]
struct CryptoRequest {
    data: String,
}

pub async fn crypto(body: Bytes) -> Response {
    match serde_json::from_slice::<CryptoRequest>(&body) {
        Ok(request) => (
            [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
            hex::encode(Sha256::digest(request.data.as_bytes())),
        )
            .into_response(),
        Err(_) => json_error(StatusCode::INTERNAL_SERVER_ERROR, "Crypto operation failed"),
    }
}

pub async fn read(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    let name = match file_name_header(&headers) {
        Ok(name) => name,
        Err(response) => return response,
    };
    match tokio::fs::read(shared.save_dir.join(&name)).await {
        Ok(bytes) => ([(header::CONTENT_TYPE, "application/octet-stream")], bytes).into_response(),
        // A missing key is an empty 200 response, which the client reads as null
        Err(error) if error.kind() == ErrorKind::NotFound => StatusCode::OK.into_response(),
        Err(error) => {
            log::error!("[Storage] Could not read {}: {error}", decode_name(&name));
            json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to read storage item",
            )
        }
    }
}

pub async fn remove(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    let Some(raw) = headers.get("file-path").and_then(|v| v.to_str().ok()) else {
        return json_error(StatusCode::BAD_REQUEST, "File path required");
    };
    // The client hex-encodes `keys.join('$$')`, so the separator is inside the hex.
    // Splitting the raw header as well keeps the Node server's behaviour.
    let mut keys = Vec::new();
    for part in raw.split("$$") {
        let part = part.trim();
        if part.is_empty() {
            return json_error(StatusCode::BAD_REQUEST, "File path required");
        }
        if !is_hex(part) {
            return json_error(StatusCode::BAD_REQUEST, "Invaild Path");
        }
        keys.extend(decode_name(part).split("$$").map(str::to_owned));
    }

    for key in keys {
        let path = shared.save_dir.join(hex::encode(key.as_bytes()));
        match tokio::fs::remove_file(&path).await {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => {
                log::error!("[Storage] Could not remove {key}: {error}");
                return json_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Failed to remove storage item",
                );
            }
        }
    }
    Json(json!({ "success": true })).into_response()
}

pub async fn list(State(shared): State<Arc<Shared>>) -> Response {
    let mut entries = match tokio::fs::read_dir(&shared.save_dir).await {
        Ok(entries) => entries,
        Err(error) => {
            log::error!(
                "[Storage] Could not list {}: {error}",
                shared.save_dir.display()
            );
            return json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list storage items",
            );
        }
    };
    let mut keys = Vec::new();
    loop {
        match entries.next_entry().await {
            Ok(Some(entry)) => {
                let name = entry.file_name();
                let Some(name) = name.to_str() else { continue };
                // Skip anything that is not a stored key, such as temporary files
                if is_hex(name) && name.len() % 2 == 0 {
                    keys.push(decode_name(name));
                }
            }
            Ok(None) => break,
            Err(error) => {
                log::error!(
                    "[Storage] Could not list {}: {error}",
                    shared.save_dir.display()
                );
                return json_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Failed to list storage items",
                );
            }
        }
    }
    Json(json!({ "success": true, "content": keys })).into_response()
}

pub async fn write(State(shared): State<Arc<Shared>>, headers: HeaderMap, body: Bytes) -> Response {
    let name = match file_name_header(&headers) {
        Ok(name) => name,
        Err(response) => return response,
    };
    let target = shared.save_dir.join(&name);
    match write_atomically(&target, &body).await {
        Ok(()) => Json(json!({ "success": true })).into_response(),
        Err(error) => {
            let code = match error.kind() {
                ErrorKind::StorageFull => "ENOSPC",
                ErrorKind::QuotaExceeded => "EDQUOT",
                _ => "WRITE_FAILED",
            };
            let status = if code == "WRITE_FAILED" {
                StatusCode::INTERNAL_SERVER_ERROR
            } else {
                StatusCode::INSUFFICIENT_STORAGE
            };
            log::error!(
                "[Storage] Failed to write {} ({} bytes): {error}",
                decode_name(&name),
                body.len()
            );
            (
                status,
                Json(json!({
                    "error": "Failed to write storage item",
                    "code": code,
                    "message": error.to_string(),
                })),
            )
                .into_response()
        }
    }
}

/// Writes to a temporary file next to `target` and renames it over `target`, so a
/// crash or a full disk never leaves a half-written database behind.
async fn write_atomically(target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let file_name = target
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| std::io::Error::new(ErrorKind::InvalidInput, "bad file name"))?;
    let mut suffix = [0u8; 6];
    getrandom::fill(&mut suffix).map_err(|e| std::io::Error::other(e.to_string()))?;
    let temp = target.with_file_name(format!("{file_name}{TEMP_MARKER}{}", hex::encode(suffix)));

    let result = async {
        use tokio::io::AsyncWriteExt as _;
        let mut file = tokio::fs::File::create(&temp).await?;
        file.write_all(bytes).await?;
        file.sync_data().await?;
        drop(file);
        tokio::fs::rename(&temp, target).await
    }
    .await;
    if result.is_err() {
        let _ = tokio::fs::remove_file(&temp).await;
    }
    result
}

/// Removes temporary files left behind by writes that were interrupted.
pub fn remove_stale_temp_files(save_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(save_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name.to_str().is_some_and(|name| name.contains(TEMP_MARKER)) {
            let path: PathBuf = entry.path();
            if let Err(error) = std::fs::remove_file(&path) {
                log::warn!("Could not remove {}: {error}", path.display());
            }
        }
    }
}

/// The `file-path` header: the hex encoding of the key, which is also the file name.
fn file_name_header(headers: &HeaderMap) -> Result<String, Response> {
    let Some(value) = headers.get("file-path").and_then(|v| v.to_str().ok()) else {
        return Err(json_error(StatusCode::BAD_REQUEST, "File path required"));
    };
    let value = value.trim();
    if value.is_empty() {
        return Err(json_error(StatusCode::BAD_REQUEST, "File path required"));
    }
    if !is_hex(value) {
        return Err(json_error(StatusCode::BAD_REQUEST, "Invaild Path"));
    }
    Ok(value.to_string())
}

fn is_hex(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Hex file name back to the key, like Node's `Buffer.from(name, 'hex')`, which
/// ignores a trailing odd digit.
fn decode_name(name: &str) -> String {
    let even = &name[..name.len() - name.len() % 2];
    let bytes = hex::decode(even).unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
}
