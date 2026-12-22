//! Loads pictures and hands them to the terminal by kitty's graphics protocol.

use std::fs::File;
use std::io::{Cursor, Read as _, Write, stdout};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

use anyhow::{Context as _, Result, ensure};
use base64::Engine as _;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ImageFormat, ImageReader};

use crate::state::event::LoadedPicture;
use crate::state::pictures::{PixelSize, Placement};

const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// More pixels than a chat can show, even on a dense display.
const MAX_WIDTH: u32 = 1600;
const MAX_HEIGHT: u32 = 1200;
/// Enough to tell what kind of picture a file holds.
const SIGNATURE_BYTES: u64 = 32;
/// How much of a picture one escape sequence may carry.
const CHUNK_BYTES: usize = 4096;

pub(super) fn load(path: &Path) -> Result<LoadedPicture> {
    let length = std::fs::metadata(path)?.len();
    ensure!(length <= MAX_FILE_BYTES, "the picture is too large");
    let bytes = std::fs::read(path)?;
    let reader = ImageReader::new(Cursor::new(&bytes)).with_guessed_format()?;
    let format = reader.format().context("not a picture")?;
    let (width, height) =
        image::ImageReader::with_format(Cursor::new(&bytes), format).into_dimensions()?;
    let size = PixelSize { width, height };
    let is_small = width <= MAX_WIDTH && height <= MAX_HEIGHT;
    if is_small && format == ImageFormat::Png {
        return Ok(LoadedPicture { size, png: bytes });
    }
    let mut picture = reader.decode()?;
    if !is_small {
        picture = picture.thumbnail(MAX_WIDTH, MAX_HEIGHT);
    }
    let mut png = Vec::new();
    let encoder =
        PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::Adaptive);
    picture.to_rgba8().write_with_encoder(encoder)?;
    Ok(LoadedPicture { size, png })
}

/// Whether a file is what its name says, before another program opens it.
pub(super) fn is_picture(path: &Path) -> bool {
    let mut start = Vec::new();
    path.is_file()
        && File::open(path)
            .and_then(|file| file.take(SIGNATURE_BYTES).read_to_end(&mut start))
            .is_ok()
        && image::guess_format(&start).is_ok()
}

/// The newest picture the terminal has.
static LAST_ID: AtomicU32 = AtomicU32::new(0);

pub(super) fn keep(id: u32, picture: &LoadedPicture) {
    LAST_ID.fetch_max(id, Ordering::Relaxed);
    write(&keep_sequence(id, &picture.png));
}

/// Says how many cells a picture covers wherever it shows.
pub(super) fn place(Placement { id, grid }: Placement) {
    let (columns, rows) = (grid.columns, grid.rows);
    write(&format!(
        "\x1b_Ga=p,U=1,q=2,i={id},c={columns},r={rows}\x1b\\"
    ));
}

pub(super) fn forget(id: u32) {
    write(&format!("\x1b_Ga=d,d=I,q=2,i={id}\x1b\\"));
}

/// Frees the memory the terminal would otherwise use until its tab closes.
pub(super) fn forget_all() {
    for id in 1..=LAST_ID.swap(0, Ordering::Relaxed) {
        forget(id);
    }
}

fn write(sequence: &str) {
    let mut terminal = stdout().lock();
    terminal
        .write_all(sequence.as_bytes())
        .and_then(|()| terminal.flush())
        .ok();
}

fn keep_sequence(id: u32, png: &[u8]) -> String {
    let data = base64::engine::general_purpose::STANDARD.encode(png);
    let mut sequence = String::with_capacity(data.len() + data.len() / 64);
    let mut keys = format!("a=t,f=100,t=d,q=2,i={id},");
    let mut rest = data.as_str();
    loop {
        let (chunk, after) = rest.split_at_checked(CHUNK_BYTES).unwrap_or((rest, ""));
        let has_more = u8::from(!after.is_empty());
        sequence.push_str(&format!("\x1b_G{keys}m={has_more};{chunk}\x1b\\"));
        if after.is_empty() {
            return sequence;
        }
        keys = "q=2,".to_string();
        rest = after;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn save(name: &str, width: u32, height: u32) -> (tempfile::TempDir, std::path::PathBuf) {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(name);
        image::RgbImage::new(width, height).save(&path).unwrap();
        (directory, path)
    }

    #[test]
    fn a_large_picture_shrinks_but_keeps_its_size_in_mind() {
        let (_directory, path) = save("large.jpg", 3200, 400);
        let picture = load(&path).unwrap();
        assert_eq!((picture.size.width, picture.size.height), (3200, 400));
        let sent = image::load_from_memory(&picture.png).unwrap();
        assert_eq!((sent.width(), sent.height()), (1600, 200));
    }

    #[test]
    fn a_small_png_goes_as_it_is() {
        let (_directory, path) = save("small.png", 30, 20);
        assert_eq!(load(&path).unwrap().png, std::fs::read(&path).unwrap());
    }

    #[test]
    fn what_is_not_a_picture_is_refused() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("fake.png");
        std::fs::write(&path, "#!/bin/sh\n").unwrap();
        assert!(load(&path).is_err());
        assert!(!is_picture(&path));
        assert!(load(&directory.path().join("none.png")).is_err());
        let (_directory, path) = save("real.png", 3, 3);
        assert!(is_picture(&path));
    }

    #[test]
    fn a_picture_goes_in_chunks_that_say_whether_more_follows() {
        let sequence = keep_sequence(7, &[0; 5000]);
        let chunks: Vec<&str> = sequence.split_terminator("\x1b\\").collect();
        assert_eq!(chunks.len(), 2);
        assert!(chunks[0].starts_with("\x1b_Ga=t,f=100,t=d,q=2,i=7,m=1;"));
        assert!(chunks[1].starts_with("\x1b_Gq=2,m=0;"));
    }
}
