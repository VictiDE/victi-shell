//! A canvas's pictures (docs/plugins.md, §4.3): a file of the plugin's own
//! folder, or bytes it fetched through its network grant
//! (`victi.picture(bytes)`). Each is decoded in the plugin's host process —
//! never in the shell — within limits, made to fit [`SIDE`] pixels and
//! written again as a plain PNG; only that PNG reaches the shell, which
//! checks its header, keeps it in the session's runtime folder and names it
//! to the scenes by its path. Formats: PNG, JPEG, WebP and GIF (its first
//! frame), as the shell's scenes read them.

use std::hash::{Hash, Hasher};
use std::io::Cursor;

/// The largest picture a plugin hands over, as it is (bytes).
pub const MAX_SOURCE: usize = 4 * 1024 * 1024;
/// The largest side of a picture as it is decoded (pixels).
pub const MAX_DECODED: u32 = 4096;
/// The side a picture is made to fit, as the shell keeps it.
pub const SIDE: u32 = 256;
/// The pictures a plugin may have at once.
pub const MAX_PICTURES: usize = 8;
/// The largest PNG the shell takes from a host (bytes).
pub const MAX_PNG: usize = 120 * 1024;

/// Decodes `bytes`, fits it to [`SIDE`] and writes it as PNG: the PNG and
/// a name made from what it shows.
pub fn decode(bytes: &[u8]) -> Result<(Vec<u8>, String), String> {
    if bytes.len() > MAX_SOURCE {
        return Err(format!("a picture larger than {} MiB", MAX_SOURCE >> 20));
    }
    let format = image::guess_format(bytes).map_err(|_| "not a picture (PNG, JPEG, WebP or GIF)".to_owned())?;
    if !matches!(
        format,
        image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP | image::ImageFormat::Gif
    ) {
        return Err("not a picture (PNG, JPEG, WebP or GIF)".into());
    }
    let mut r = image::ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_DECODED);
    limits.max_image_height = Some(MAX_DECODED);
    limits.max_alloc = Some(96 * 1024 * 1024);
    r.limits(limits);
    let img = r.decode().map_err(|e| format!("the picture cannot be read: {e}"))?;
    let mut side = SIDE;
    loop {
        let small = if img.width() <= side && img.height() <= side {
            img.to_rgba8()
        } else {
            img.thumbnail(side, side).to_rgba8()
        };
        let mut png = Vec::new();
        small
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        if png.len() <= MAX_PNG || side <= 32 {
            if png.len() > MAX_PNG {
                return Err("the picture is too busy to keep".into());
            }
            let mut h = std::collections::hash_map::DefaultHasher::new();
            png.hash(&mut h);
            return Ok((png, format!("{:016x}", h.finish())));
        }
        side /= 2;
    }
}

/// Whether `png` is what [`decode`] makes: a PNG no larger than [`SIDE`]
/// a side and [`MAX_PNG`] bytes (read from its header only).
pub fn plausible(png: &[u8]) -> bool {
    const SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    if png.len() > MAX_PNG || png.len() < 33 || png[..8] != SIG || &png[12..16] != b"IHDR" {
        return false;
    }
    let w = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
    let h = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
    (1..=SIDE).contains(&w) && (1..=SIDE).contains(&h)
}

/// A picture's name as a canvas item says it: `pic:` and 16 hex digits.
pub fn is_name(s: &str) -> bool {
    s.strip_prefix("pic:")
        .is_some_and(|h| h.len() == 16 && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Bytes as hex.
pub fn hex(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len() * 2);
    for x in b {
        s.push_str(&format!("{x:02x}"));
    }
    s
}

/// Where the shell keeps a plugin's picture: the session's runtime folder.
pub fn path(id: &str, name: &str) -> Option<std::path::PathBuf> {
    let run = std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .filter(|d| d.is_absolute())?;
    Some(
        run.join("victi")
            .join("plugin-pictures")
            .join(format!("{id}-{name}.png")),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_fn(w, h, |x, y| image::Rgba([(x % 256) as u8, (y % 256) as u8, 90, 255]));
        let mut out = Vec::new();
        img.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    #[test]
    fn a_picture_is_fitted_and_written_again_and_others_are_refused() {
        let (out, name) = decode(&png(1000, 500)).unwrap();
        assert!(plausible(&out));
        let img = image::load_from_memory(&out).unwrap();
        assert_eq!((img.width(), img.height()), (256, 128));
        assert_eq!(name.len(), 16);
        assert!(is_name(&format!("pic:{name}")));
        // Small ones keep their size.
        let (out, _) = decode(&png(20, 10)).unwrap();
        assert_eq!(image::load_from_memory(&out).unwrap().width(), 20);
        // Not a picture, an SVG, too large, a lie in the header.
        assert!(decode(b"hello").is_err());
        assert!(decode(b"<svg xmlns='http://www.w3.org/2000/svg'/>").is_err());
        assert!(decode(&vec![0u8; MAX_SOURCE + 1]).is_err());
        let mut big = png(8, 8);
        big[16..20].copy_from_slice(&100_000u32.to_be_bytes());
        assert!(decode(&big).is_err());
        assert!(!plausible(&big));
        assert!(!plausible(&png(300, 10)));
        assert!(!is_name("pic:../../x"));
    }
}
