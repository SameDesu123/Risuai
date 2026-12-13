//! Character and persona pictures, read straight from the save folder and shrunk
//! to thumbnails in the background.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context as _, Result};
use gpui::{AppContext as _, Context, RenderImage};

/// Width and height of the thumbnails, in pixels: twice the largest size shown,
/// so they stay sharp on HiDPI screens.
const THUMBNAIL: u32 = 112;

enum Entry {
    Loading,
    Ready(Arc<RenderImage>),
    Failed,
}

pub struct Avatars {
    save_dir: PathBuf,
    entries: HashMap<String, Entry>,
}

impl Avatars {
    pub fn new(save_dir: PathBuf) -> Self {
        Self {
            save_dir,
            entries: HashMap::new(),
        }
    }

    /// The thumbnail of an asset path such as `assets/….png`, once it is loaded.
    /// Starts loading it the first time, and notifies `cx` when it is ready.
    pub fn get<V: 'static>(
        &mut self,
        path: &str,
        on_ready: fn(&mut V) -> &mut Self,
        cx: &mut Context<V>,
    ) -> Option<Arc<RenderImage>> {
        if path.is_empty() {
            return None;
        }
        match self.entries.get(path) {
            Some(Entry::Ready(image)) => return Some(image.clone()),
            Some(Entry::Loading | Entry::Failed) => return None,
            None => {}
        }
        self.entries.insert(path.to_string(), Entry::Loading);
        let file = asset_file(&self.save_dir, path);
        let path = path.to_string();
        cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_spawn(async move { load_thumbnail(file.as_deref()) })
                .await;
            let entry = match loaded {
                Ok(image) => Entry::Ready(Arc::new(image)),
                Err(error) => {
                    log::debug!("No avatar for {path}: {error:#}");
                    Entry::Failed
                }
            };
            let _ = this.update(cx, |view, cx| {
                on_ready(view).entries.insert(path, entry);
                cx.notify();
            });
        })
        .detach();
        None
    }

    /// Forgets failed loads, e.g. after the page saved new pictures.
    pub fn retry_failed(&mut self) {
        self.entries
            .retain(|_, entry| !matches!(entry, Entry::Failed));
    }
}

/// Where the Node server layout keeps an asset: its path, hex-encoded, in the save
/// folder. Only plain asset paths qualify; data and web URLs are not read.
fn asset_file(save_dir: &Path, path: &str) -> Option<PathBuf> {
    let plain = !path.contains(':') && !path.starts_with('/') && !path.contains("..");
    plain.then(|| save_dir.join(hex::encode(path.as_bytes())))
}

fn load_thumbnail(file: Option<&Path>) -> Result<RenderImage> {
    let file = file.context("not a stored asset")?;
    let bytes = std::fs::read(file).with_context(|| format!("reading {}", file.display()))?;
    let image = image::load_from_memory(&bytes).context("decoding the picture")?;
    Ok(thumbnail(image))
}

/// A square crop, from the top like the web UI shows avatars, in GPUI's BGRA order.
fn thumbnail(image: image::DynamicImage) -> RenderImage {
    let (width, height) = (image.width().max(1), image.height().max(1));
    let side = width.min(height);
    let x = (width - side) / 2;
    let cropped = image.crop_imm(x, 0, side, side);
    let mut pixels = cropped
        .resize_exact(THUMBNAIL, THUMBNAIL, image::imageops::FilterType::Triangle)
        .to_rgba8();
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    RenderImage::new([image::Frame::new(pixels)])
}

/// Up to two letters standing in for a missing picture.
pub fn initials(name: &str) -> String {
    let letters: String = name
        .split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .collect();
    if letters.is_empty() {
        "?".into()
    } else {
        letters.to_uppercase()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_paths_map_to_hex_files() {
        let dir = Path::new("/save");
        assert_eq!(
            asset_file(dir, "assets/a.png"),
            Some(dir.join("6173736574732f612e706e67"))
        );
        assert_eq!(asset_file(dir, "data:image/png;base64,AAAA"), None);
        assert_eq!(asset_file(dir, "https://example.com/a.png"), None);
        assert_eq!(asset_file(dir, "../secret"), None);
    }

    #[test]
    fn thumbnails_are_square_bgra_crops_from_the_top() {
        // A tall picture: red on top, blue below
        let mut picture = image::RgbaImage::new(10, 30);
        for (_, y, pixel) in picture.enumerate_pixels_mut() {
            *pixel = if y < 10 {
                image::Rgba([255, 0, 0, 255])
            } else {
                image::Rgba([0, 0, 255, 255])
            };
        }
        let thumbnail = thumbnail(image::DynamicImage::ImageRgba8(picture));
        let size = thumbnail.size(0);
        assert_eq!(
            (size.width.0, size.height.0),
            (THUMBNAIL as i32, THUMBNAIL as i32)
        );
        // Red, stored as BGRA
        assert_eq!(&thumbnail.as_bytes(0).unwrap()[..4], &[0, 0, 255, 255]);
    }

    #[test]
    fn initials_of_names() {
        assert_eq!(initials("alice liddell"), "AL");
        assert_eq!(initials("  "), "?");
        assert_eq!(initials("세라"), "세");
    }
}
