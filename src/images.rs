//! Character images, kept as files in an `images` folder inside the characters folder. Each
//! upload gets a new random name, so a browser never shows an old image from its cache.

use std::fs;
use std::path::PathBuf;

use uuid::Uuid;

use crate::errors::CustomError;
use crate::store;

/// Largest image accepted.
pub const MAX_BYTES: usize = 10 * 1024 * 1024;

/// File extension and media type of each image format accepted, by its first bytes.
fn format(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some(("png", "image/png")),
        [0xFF, 0xD8, 0xFF, ..] => Some(("jpg", "image/jpeg")),
        [b'G', b'I', b'F', b'8', ..] => Some(("gif", "image/gif")),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some(("webp", "image/webp")),
        _ => None,
    }
}

fn dir() -> Result<PathBuf, CustomError> {
    Ok(store::dir()?.join("images"))
}

/// The file's path, if `name` is one this module could have made: so nothing outside the
/// folder can be read or removed.
fn path(name: &str) -> Result<PathBuf, CustomError> {
    let (stem, ext) = name.split_once('.').ok_or_else(store::not_found)?;
    let valid = stem.len() == 32 && stem.bytes().all(|b| b.is_ascii_hexdigit()) && ["png", "jpg", "gif", "webp"].contains(&ext);
    match valid {
        true => Ok(dir()?.join(name)),
        false => Err(store::not_found()),
    }
}

/// Saves a PNG, JPEG, GIF or WebP image and returns its file name.
pub fn save(bytes: &[u8]) -> Result<String, CustomError> {
    if bytes.len() > MAX_BYTES {
        return Err(CustomError::new(400, format!("Images are limited to {} MB", MAX_BYTES / 1024 / 1024)));
    }
    let (ext, _) = format(bytes).ok_or_else(|| CustomError::new(400, "Choose a PNG, JPEG, GIF or WebP image".to_owned()))?;
    let name = format!("{}.{ext}", Uuid::new_v4().simple());
    let path = path(&name)?;
    fs::create_dir_all(dir()?)?;
    let temp = path.with_extension("tmp");
    fs::write(&temp, bytes)?;
    fs::rename(&temp, &path)?;
    Ok(name)
}

/// The image's bytes and media type.
pub fn read(name: &str) -> Result<(Vec<u8>, &'static str), CustomError> {
    let bytes = fs::read(path(name)?).map_err(|_| store::not_found())?;
    let (_, media_type) = format(&bytes).ok_or_else(store::not_found)?;
    Ok((bytes, media_type))
}

/// Deletes the image; one already gone is fine.
pub fn remove(name: &str) -> Result<(), CustomError> {
    match fs::remove_file(path(name)?) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_image_formats_by_content() {
        assert_eq!(format(b"\x89PNG\r\n").map(|f| f.0), Some("png"));
        assert_eq!(format(b"\xFF\xD8\xFF\xE0").map(|f| f.0), Some("jpg"));
        assert_eq!(format(b"RIFF1234WEBPVP8").map(|f| f.0), Some("webp"));
        assert_eq!(format(b"<svg onload=alert(1)>"), None);
    }

    #[test]
    fn only_names_it_makes_are_paths() {
        for bad in ["../characters/x.json", "x.png", "0123456789abcdef0123456789abcdef.svg", "0123456789abcdef0123456789abcdef.png/..", "..png"] {
            assert!(path(bad).is_err(), "{bad}");
        }
    }
}
