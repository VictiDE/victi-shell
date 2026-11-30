//! Pictures the supervisor makes: screenshots cut and saved, clipboard
//! previews, and wallpapers fitted to an output's own pixels.
//!
//! RGBA, 8 bits a channel, straight alpha. Decoding and scaling are the
//! `image` crate's; files are written whole beside their place and then
//! moved into it, so a scene never reads half a picture.

use std::io;
use std::path::Path;

use image::imageops::FilterType;

/// A picture in memory.
#[derive(Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl std::fmt::Debug for Image {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Image({}x{})", self.width, self.height)
    }
}

/// How a picture fills an output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Fit {
    /// The whole output, cut where the picture's shape is not the output's.
    #[default]
    Cover,
    /// The whole picture, on the background colour where it does not reach.
    Contain,
    /// At its own pixels, in the middle (cut where it is larger).
    Center,
    /// At its own pixels, repeated from the top left.
    Tile,
}

impl Fit {
    pub fn parse(s: &str) -> Option<Fit> {
        Some(match s {
            "cover" | "fill" | "zoom" => Fit::Cover,
            "contain" | "fit" | "scale" => Fit::Contain,
            "center" | "centre" => Fit::Center,
            "tile" | "tiled" => Fit::Tile,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Fit::Cover => "cover",
            Fit::Contain => "contain",
            Fit::Center => "center",
            Fit::Tile => "tile",
        }
    }
}

impl Image {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Image {
        debug_assert_eq!(rgba.len(), width as usize * height as usize * 4);
        Image { width, height, rgba }
    }

    /// A plain colour.
    pub fn filled(width: u32, height: u32, rgb: [u8; 3]) -> Image {
        let px = [rgb[0], rgb[1], rgb[2], 255];
        Image::new(width, height, px.repeat(width as usize * height as usize))
    }

    /// Decodes PNG, JPEG, WebP or GIF (its first frame).
    pub fn decode(bytes: &[u8]) -> Result<Image, String> {
        let mut reader = image::ImageReader::new(io::Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|e| e.to_string())?;
        let mut limits = image::Limits::default();
        // A picture of up to 16384 × 16384 or 1 GiB decoded: more is not a wallpaper.
        limits.max_image_width = Some(16384);
        limits.max_image_height = Some(16384);
        limits.max_alloc = Some(1 << 30);
        reader.limits(limits);
        let img = reader.decode().map_err(|e| e.to_string())?.into_rgba8();
        Ok(Image::new(img.width(), img.height(), img.into_raw()))
    }

    pub fn open(path: &Path) -> Result<Image, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Image::decode(&bytes).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The part inside (x, y, w, h), held to the picture.
    pub fn crop(&self, x: u32, y: u32, w: u32, h: u32) -> Image {
        let x = x.min(self.width.saturating_sub(1));
        let y = y.min(self.height.saturating_sub(1));
        let w = w.clamp(1, self.width - x);
        let h = h.clamp(1, self.height - y);
        let mut out = Vec::with_capacity(w as usize * h as usize * 4);
        for row in y..y + h {
            let start = (row as usize * self.width as usize + x as usize) * 4;
            out.extend_from_slice(&self.rgba[start..start + w as usize * 4]);
        }
        Image::new(w, h, out)
    }

    /// Scaled to exactly w × h.
    pub fn resized(&self, w: u32, h: u32) -> Image {
        if (w, h) == (self.width, self.height) {
            return self.clone();
        }
        // Read where it is: no copy of the pixels first.
        let src = image::ImageBuffer::<image::Rgba<u8>, &[u8]>::from_raw(self.width, self.height, &self.rgba[..])
            .expect("a whole picture");
        // Smaller: Catmull-Rom keeps it sharp; larger: Triangle avoids rings.
        let filter = if w < self.width {
            FilterType::CatmullRom
        } else {
            FilterType::Triangle
        };
        let out = image::imageops::resize(&src, w.max(1), h.max(1), filter);
        Image::new(out.width(), out.height(), out.into_raw())
    }

    /// The part from (x, y), rw × rh (in its pixels, fractions allowed, held
    /// to the picture), scaled to exactly w × h.
    ///
    /// Made smaller (a wallpaper on any output smaller than its file), each
    /// pixel is the mean of the area of the picture it stands for, read
    /// straight from the picture a row at a time: no copy of the part, no
    /// buffer the size of the picture (`imageops::resize` keeps one of
    /// floats, 66 MB for a 3840 × 2160 picture made 1080 rows high). Made
    /// larger, the part is cut out and [`Image::resized`].
    pub fn scaled_part(&self, x: f64, y: f64, rw: f64, rh: f64, w: u32, h: u32) -> Image {
        let (w, h) = (w.max(1), h.max(1));
        let x0 = x.clamp(0.0, f64::from(self.width) - 1.0);
        let y0 = y.clamp(0.0, f64::from(self.height) - 1.0);
        let rw = rw.min(f64::from(self.width) - x0).max(1.0);
        let rh = rh.min(f64::from(self.height) - y0).max(1.0);
        if rw < f64::from(w) || rh < f64::from(h) {
            return region(self, x0, y0, rw, rh).resized(w, h);
        }
        let cols = spans(x0, rw, w, self.width);
        let rows = spans(y0, rh, h, self.height);
        let stride = self.width as usize * 4;
        let mut out = Vec::with_capacity(w as usize * h as usize * 4);
        // One source row made w wide, and the sum of those for one row out.
        let mut line = vec![0f32; w as usize * 4];
        let mut sum = vec![0f32; w as usize * 4];
        for (top, weights) in &rows {
            sum.iter_mut().for_each(|v| *v = 0.0);
            for (k, wy) in weights.iter().enumerate() {
                let src = &self.rgba[(top + k) * stride..(top + k + 1) * stride];
                for ((left, wx), acc) in cols.iter().zip(line.chunks_exact_mut(4)) {
                    let mut px = [0f32; 4];
                    for (wv, p) in wx.iter().zip(src[left * 4..].chunks_exact(4)) {
                        for (v, &c) in px.iter_mut().zip(p) {
                            *v += wv * f32::from(c);
                        }
                    }
                    acc.copy_from_slice(&px);
                }
                for (s, l) in sum.iter_mut().zip(&line) {
                    *s += wy * l;
                }
            }
            out.extend(sum.iter().map(|v| v.round().clamp(0.0, 255.0) as u8));
        }
        Image::new(w, h, out)
    }

    /// No larger than max_w × max_h, the same shape.
    pub fn thumbnail(&self, max_w: u32, max_h: u32) -> Image {
        let k = (max_w as f64 / self.width as f64)
            .min(max_h as f64 / self.height as f64)
            .min(1.0);
        let w = ((self.width as f64 * k).round() as u32).max(1);
        let h = ((self.height as f64 * k).round() as u32).max(1);
        self.resized(w, h)
    }

    /// Pastes `other` with its top left at (x, y) (which may be outside), over what is here.
    pub fn paste(&mut self, other: &Image, x: i64, y: i64) {
        for sy in 0..other.height as i64 {
            let dy = y + sy;
            if dy < 0 || dy >= self.height as i64 {
                continue;
            }
            let x0 = x.max(0);
            let x1 = (x + other.width as i64).min(self.width as i64);
            if x1 <= x0 {
                continue;
            }
            let src = ((sy * other.width as i64 + (x0 - x)) * 4) as usize;
            let dst = ((dy * self.width as i64 + x0) * 4) as usize;
            let n = ((x1 - x0) * 4) as usize;
            for i in (0..n).step_by(4) {
                let s = &other.rgba[src + i..src + i + 4];
                let a = s[3] as u32;
                if a == 255 {
                    self.rgba[dst + i..dst + i + 4].copy_from_slice(s);
                } else if a > 0 {
                    let d = &mut self.rgba[dst + i..dst + i + 4];
                    for c in 0..3 {
                        d[c] = ((s[c] as u32 * a + d[c] as u32 * (255 - a) + 127) / 255) as u8;
                    }
                    d[3] = 255;
                }
            }
        }
    }

    /// PNG, as bytes. `fast` trades size for time (a freeze frame read once).
    pub fn encode_png(&self, fast: bool) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, self.width, self.height);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.set_compression(if fast {
                png::Compression::Fastest
            } else {
                png::Compression::Balanced
            });
            let mut w = enc.write_header().map_err(|e| e.to_string())?;
            w.write_image_data(&self.rgba).map_err(|e| e.to_string())?;
        }
        Ok(out)
    }

    /// Writes it as a PNG at `path`, whole or not at all.
    pub fn save_png(&self, path: &Path, fast: bool) -> Result<(), String> {
        let bytes = self.encode_png(fast)?;
        write_whole(path, &bytes).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// Writes beside the place, then moves it there.
pub fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

/// A rectangle in the layout, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    /// The smallest rectangle round all of them.
    pub fn union(rects: &[Rect]) -> Option<Rect> {
        let first = *rects.first()?;
        let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.x + first.w, first.y + first.h);
        for r in &rects[1..] {
            x0 = x0.min(r.x);
            y0 = y0.min(r.y);
            x1 = x1.max(r.x + r.w);
            y1 = y1.max(r.y + r.h);
        }
        Some(Rect::new(x0, y0, x1 - x0, y1 - y0))
    }
}

/// The picture for an output that is `px` pixels (upright), from `src`.
///
/// `place`: for a picture spanning several outputs, the output's rectangle
/// and the rectangle all of them make together (logical pixels); the
/// picture covers the whole and this output gets its part. Without it the
/// picture is fitted to this output alone.
pub fn fit_to(src: &Image, px: (u32, u32), fit: Fit, background: [u8; 3], place: Option<(Rect, Rect)>) -> Image {
    let (tw, th) = (px.0.max(1), px.1.max(1));
    let (sw, sh) = (src.width as f64, src.height as f64);
    if let Some((me, all)) = place {
        // The whole layout covered (in logical pixels), then this output's
        // part of it, at this output's own pixels.
        let k = (all.w / sw).max(all.h / sh);
        let (cw, ch) = (sw * k, sh * k);
        let (ox, oy) = (all.x - (cw - all.w) / 2.0, all.y - (ch - all.h) / 2.0);
        let sx = (me.x - ox) / k;
        let sy = (me.y - oy) / k;
        return src.scaled_part(sx, sy, me.w / k, me.h / k, tw, th);
    }
    // Covered whole: no background to make.
    if fit == Fit::Cover {
        let k = (tw as f64 / sw).max(th as f64 / sh);
        let (vw, vh) = (tw as f64 / k, th as f64 / k);
        return src.scaled_part((sw - vw) / 2.0, (sh - vh) / 2.0, vw, vh, tw, th);
    }
    let mut out = Image::filled(tw, th, background);
    match fit {
        Fit::Cover => unreachable!("covered above"),
        Fit::Contain => {
            let k = (tw as f64 / sw).min(th as f64 / sh);
            let (w, h) = (((sw * k).round() as u32).max(1), ((sh * k).round() as u32).max(1));
            let scaled = src.scaled_part(0.0, 0.0, sw, sh, w.min(tw), h.min(th));
            out.paste(
                &scaled,
                (tw as i64 - scaled.width as i64) / 2,
                (th as i64 - scaled.height as i64) / 2,
            );
            out
        }
        Fit::Center => {
            out.paste(
                src,
                (tw as i64 - src.width as i64) / 2,
                (th as i64 - src.height as i64) / 2,
            );
            out
        }
        Fit::Tile => {
            let mut y = 0;
            while y < th {
                let mut x = 0;
                while x < tw {
                    out.paste(src, x as i64, y as i64);
                    x += src.width.max(1);
                }
                y += src.height.max(1);
            }
            out
        }
    }
}

/// For each of `n` pixels out, the first pixel in of the span `from`,
/// `len` long (in pixels in, `len >= n`), and the weight of each pixel in
/// it: the share of it the span covers, the weights adding up to one.
fn spans(from: f64, len: f64, n: u32, limit: u32) -> Vec<(usize, Vec<f32>)> {
    let step = len / f64::from(n);
    (0..n)
        .map(|i| {
            let a = from + f64::from(i) * step;
            let b = (a + step).min(f64::from(limit));
            let first = a.floor() as usize;
            let last = ((b.ceil() as usize).max(first + 1)).min(limit as usize);
            let mut weights: Vec<f32> = (first..last)
                .map(|p| (b.min(p as f64 + 1.0) - a.max(p as f64)).max(0.0) as f32)
                .collect();
            let total: f32 = weights.iter().sum();
            if total > 0.0 {
                weights.iter_mut().for_each(|v| *v /= total);
            } else {
                weights = vec![1.0];
            }
            (first, weights)
        })
        .collect()
}

/// The part of `src` from (x, y), w × h, in its pixels (fractions rounded
/// outwards a little, then held to the picture).
fn region(src: &Image, x: f64, y: f64, w: f64, h: f64) -> Image {
    let x0 = x.max(0.0).floor() as u32;
    let y0 = y.max(0.0).floor() as u32;
    let x1 = ((x + w).ceil() as u32).min(src.width).max(x0 + 1);
    let y1 = ((y + h).ceil() as u32).min(src.height).max(y0 + 1);
    src.crop(x0, y0, x1 - x0, y1 - y0)
}

/// `#rrggbb` (or `rrggbb`, or `#rgb`) as three bytes.
pub fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let h = s.strip_prefix('#').unwrap_or(s);
    let byte = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    match h.len() {
        6 => Some([byte(0)?, byte(2)?, byte(4)?]),
        3 => {
            let n = |i: usize| u8::from_str_radix(h.get(i..i + 1)?, 16).ok().map(|v| v * 17);
            Some([n(0)?, n(1)?, n(2)?])
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture whose left half is red and right half blue.
    fn halves(w: u32, h: u32) -> Image {
        let mut rgba = Vec::new();
        for _y in 0..h {
            for x in 0..w {
                rgba.extend_from_slice(if x < w / 2 {
                    &[255, 0, 0, 255]
                } else {
                    &[0, 0, 255, 255]
                });
            }
        }
        Image::new(w, h, rgba)
    }

    fn at(img: &Image, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * img.width + x) * 4) as usize;
        img.rgba[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn cover_fills_the_output_and_cuts_the_sides() {
        // 400 × 100 onto 100 × 100: the middle is kept, both colours meet in it.
        let out = fit_to(&halves(400, 100), (100, 100), Fit::Cover, [0, 0, 0], None);
        assert_eq!((out.width, out.height), (100, 100));
        assert_eq!(at(&out, 10, 50)[0], 255);
        assert_eq!(at(&out, 90, 50)[2], 255);
    }

    #[test]
    fn contain_leaves_the_background_where_the_picture_does_not_reach() {
        let out = fit_to(&halves(400, 100), (100, 100), Fit::Contain, [9, 8, 7], None);
        assert_eq!(at(&out, 50, 2), [9, 8, 7, 255]);
        assert_eq!(at(&out, 50, 97), [9, 8, 7, 255]);
        assert_eq!(at(&out, 10, 50)[0], 255);
    }

    #[test]
    fn center_and_tile_keep_the_pictures_own_pixels() {
        let small = halves(10, 10);
        let out = fit_to(&small, (30, 30), Fit::Center, [1, 2, 3], None);
        assert_eq!(at(&out, 0, 0), [1, 2, 3, 255]);
        assert_eq!(at(&out, 10, 15)[0], 255);
        assert_eq!(at(&out, 19, 15)[2], 255);
        let out = fit_to(&small, (25, 12), Fit::Tile, [1, 2, 3], None);
        assert_eq!(at(&out, 0, 0)[0], 255);
        assert_eq!(at(&out, 12, 11)[0], 255);
        assert_eq!(at(&out, 24, 0)[0], 255);
    }

    #[test]
    fn a_spanning_picture_gives_each_output_its_part() {
        // Two outputs side by side; the second at twice the pixels.
        let all = Rect::union(&[Rect::new(0.0, 0.0, 100.0, 100.0), Rect::new(100.0, 0.0, 100.0, 100.0)]).unwrap();
        assert_eq!(all, Rect::new(0.0, 0.0, 200.0, 100.0));
        let src = halves(200, 100);
        let left = fit_to(
            &src,
            (100, 100),
            Fit::Cover,
            [0; 3],
            Some((Rect::new(0.0, 0.0, 100.0, 100.0), all)),
        );
        let right = fit_to(
            &src,
            (200, 200),
            Fit::Cover,
            [0; 3],
            Some((Rect::new(100.0, 0.0, 100.0, 100.0), all)),
        );
        assert_eq!((right.width, right.height), (200, 200));
        assert_eq!(at(&left, 50, 50)[0], 255, "the left output is all red");
        assert_eq!(at(&right, 100, 100)[2], 255, "the right one all blue");
    }

    #[test]
    fn made_smaller_each_pixel_is_the_mean_of_its_area() {
        // Exactly half: every pixel out is the mean of a 2 × 2 square.
        let mut rgba = Vec::new();
        for y in 0..4u32 {
            for x in 0..4u32 {
                rgba.extend_from_slice(&[(x * 60) as u8, (y * 60) as u8, 100, 255]);
            }
        }
        let img = Image::new(4, 4, rgba);
        let half = img.scaled_part(0.0, 0.0, 4.0, 4.0, 2, 2);
        assert_eq!(at(&half, 0, 0), [30, 30, 100, 255]);
        assert_eq!(at(&half, 1, 1), [150, 150, 100, 255]);
        // A third, and a part of it: still the right halves.
        let src = halves(300, 90);
        let third = src.scaled_part(0.0, 0.0, 300.0, 90.0, 100, 30);
        assert_eq!((third.width, third.height), (100, 30));
        assert_eq!(at(&third, 10, 10), [255, 0, 0, 255]);
        assert_eq!(at(&third, 90, 10), [0, 0, 255, 255]);
        // 300 / 7 is no whole number of pixels: the middle one is half each.
        let mid = at(&src.scaled_part(0.0, 0.0, 300.0, 90.0, 7, 3), 3, 1);
        assert!(
            mid[0] > 60 && mid[2] > 60,
            "where the halves meet, between them: {mid:?}"
        );
        // The mean of the whole picture.
        let one = src.scaled_part(0.0, 0.0, 300.0, 90.0, 1, 1);
        assert!(at(&one, 0, 0)[0].abs_diff(128) <= 1 && at(&one, 0, 0)[2].abs_diff(128) <= 1);
        // A part that reaches past the picture is held to it.
        let right = src.scaled_part(250.0, 0.0, 100.0, 90.0, 10, 9);
        assert_eq!(at(&right, 5, 4), [0, 0, 255, 255]);
        // Made larger, as before.
        let big = halves(10, 10).scaled_part(0.0, 0.0, 10.0, 10.0, 40, 40);
        assert_eq!((big.width, big.height), (40, 40));
        assert_eq!(at(&big, 2, 2)[0], 255);
    }

    #[test]
    fn a_crop_is_held_to_the_picture() {
        let img = halves(10, 10);
        let c = img.crop(8, 8, 50, 50);
        assert_eq!((c.width, c.height), (2, 2));
        let t = halves(400, 100).thumbnail(100, 100);
        assert_eq!((t.width, t.height), (100, 25));
    }

    #[test]
    fn a_png_goes_round() {
        let img = halves(6, 3);
        let bytes = img.encode_png(true).unwrap();
        assert_eq!(Image::decode(&bytes).unwrap(), img);
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a/b.png");
        img.save_png(&p, false).unwrap();
        assert_eq!(Image::open(&p).unwrap(), img);
    }

    #[test]
    fn colours_and_fits_are_read() {
        assert_eq!(parse_hex("#1e2127"), Some([0x1e, 0x21, 0x27]));
        assert_eq!(parse_hex("fff"), Some([255, 255, 255]));
        assert_eq!(parse_hex("#12345"), None);
        assert_eq!(Fit::parse("centre"), Some(Fit::Center));
        assert_eq!(Fit::parse("stretch"), None);
    }
}
