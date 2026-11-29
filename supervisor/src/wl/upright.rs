//! Turning a captured buffer the way it is seen.
//!
//! A capture of an output comes in the output's buffer orientation: what the
//! panel scans out. The output's transform (`wl_output.transform`: 90 is
//! "content turned 90 degrees counter-clockwise") says how the panel is
//! turned, and the buffer holds the picture turned the other way, by the
//! transform's inverse: for 90, the picture turned clockwise (seen under
//! limen, by tests/e2e/run.py on an output turned by 90; the flipped ones
//! are their own inverse). [`upright`] undoes that, so a screenshot of a
//! portrait monitor is a portrait picture, the right way up.

use wayland_client::protocol::wl_output;

/// `wl_output.transform`, by what it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Transform {
    #[default]
    Normal,
    Rot90,
    Rot180,
    Rot270,
    Flipped,
    Flipped90,
    Flipped180,
    Flipped270,
}

impl Transform {
    pub fn from_wl(t: wl_output::Transform) -> Transform {
        match t {
            wl_output::Transform::_90 => Transform::Rot90,
            wl_output::Transform::_180 => Transform::Rot180,
            wl_output::Transform::_270 => Transform::Rot270,
            wl_output::Transform::Flipped => Transform::Flipped,
            wl_output::Transform::Flipped90 => Transform::Flipped90,
            wl_output::Transform::Flipped180 => Transform::Flipped180,
            wl_output::Transform::Flipped270 => Transform::Flipped270,
            _ => Transform::Normal,
        }
    }

    /// Whether width and height trade places.
    pub fn swaps_sides(self) -> bool {
        matches!(
            self,
            Transform::Rot90 | Transform::Rot270 | Transform::Flipped90 | Transform::Flipped270
        )
    }

    fn parts(self) -> (bool, u32) {
        match self {
            Transform::Normal => (false, 0),
            // The inverse: 90 is turned back by three quarters, 270 by one.
            Transform::Rot90 => (false, 3),
            Transform::Rot180 => (false, 2),
            Transform::Rot270 => (false, 1),
            Transform::Flipped => (true, 0),
            Transform::Flipped90 => (true, 1),
            Transform::Flipped180 => (true, 2),
            Transform::Flipped270 => (true, 3),
        }
    }
}

/// Where the pixel (x, y) of the upright picture (`w` × `h`) is in the
/// buffer: the buffer is the upright picture mirrored (for the flipped
/// transforms) and then turned counter-clockwise by the steps `parts` says.
pub fn source_of(t: Transform, x: u32, y: u32, w: u32, h: u32) -> (u32, u32) {
    let (flip, quarters) = t.parts();
    let x = if flip { w - 1 - x } else { x };
    match quarters {
        0 => (x, y),
        1 => (y, w - 1 - x),
        2 => (w - 1 - x, h - 1 - y),
        _ => (h - 1 - y, x),
    }
}

/// The upright picture of a buffer `bw` × `bh` (4 bytes a pixel, rows of
/// `stride` bytes), as RGBA. `bgra` says the bytes of a pixel are blue,
/// green, red, alpha (the little-endian `ARGB8888`/`XRGB8888` of `wl_shm`);
/// `opaque` that the fourth byte means nothing (`XRGB8888`).
pub fn upright(buf: &[u8], bw: u32, bh: u32, stride: usize, t: Transform, opaque: bool) -> (u32, u32, Vec<u8>) {
    let (w, h) = if t.swaps_sides() { (bh, bw) } else { (bw, bh) };
    let mut out = vec![0u8; w as usize * h as usize * 4];
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = source_of(t, x, y, w, h);
            let s = sy as usize * stride + sx as usize * 4;
            let d = (y as usize * w as usize + x as usize) * 4;
            let p = &buf[s..s + 4];
            out[d] = p[2];
            out[d + 1] = p[1];
            out[d + 2] = p[0];
            out[d + 3] = if opaque { 255 } else { p[3] };
        }
    }
    (w, h, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Transform; 8] = [
        Transform::Normal,
        Transform::Rot90,
        Transform::Rot180,
        Transform::Rot270,
        Transform::Flipped,
        Transform::Flipped90,
        Transform::Flipped180,
        Transform::Flipped270,
    ];

    /// A 3 × 2 buffer whose pixels say where they are (blue = x, green = y).
    fn buffer(w: u32, h: u32) -> Vec<u8> {
        let mut b = Vec::new();
        for y in 0..h {
            for x in 0..w {
                b.extend_from_slice(&[x as u8, y as u8, 7, 200]);
            }
        }
        b
    }

    #[test]
    fn every_buffer_pixel_is_used_once() {
        for t in ALL {
            let (bw, bh) = (3, 2);
            let (w, h) = if t.swaps_sides() { (bh, bw) } else { (bw, bh) };
            let mut seen = std::collections::HashSet::new();
            for y in 0..h {
                for x in 0..w {
                    let (sx, sy) = source_of(t, x, y, w, h);
                    assert!(sx < bw && sy < bh, "{t:?} reaches outside: {sx},{sy}");
                    assert!(seen.insert((sx, sy)), "{t:?} uses {sx},{sy} twice");
                }
            }
        }
    }

    #[test]
    fn a_normal_buffer_is_only_reordered_into_rgba() {
        let b = buffer(3, 2);
        let (w, h, out) = upright(&b, 3, 2, 12, Transform::Normal, true);
        assert_eq!((w, h), (3, 2));
        // red came from the third byte, blue from the first; alpha forced.
        assert_eq!(&out[4..8], &[7, 0, 1, 255]);
        let (_, _, out) = upright(&b, 3, 2, 12, Transform::Normal, false);
        assert_eq!(out[3], 200);
    }

    #[test]
    fn a_quarter_turn_makes_a_portrait_picture() {
        // A buffer of a turned output: 3 wide, 2 high; the picture is 2 × 3.
        let b = buffer(3, 2);
        let (w, h, out) = upright(&b, 3, 2, 12, Transform::Rot90, true);
        assert_eq!((w, h), (2, 3));
        // It was turned clockwise into the buffer (the inverse of the
        // output's 90): the picture's top left is the buffer's top right,
        // its bottom left the buffer's top left.
        let px = |x: usize, y: usize| (out[(y * 2 + x) * 4 + 2], out[(y * 2 + x) * 4 + 1]);
        assert_eq!(px(0, 0), (2, 0));
        assert_eq!(px(1, 0), (2, 1));
        assert_eq!(px(0, 2), (0, 0));
    }

    #[test]
    fn half_a_turn_and_a_mirror() {
        let b = buffer(3, 2);
        let px = |out: &[u8], x: usize, y: usize| (out[(y * 3 + x) * 4 + 2], out[(y * 3 + x) * 4 + 1]);
        let (_, _, out) = upright(&b, 3, 2, 12, Transform::Rot180, true);
        assert_eq!(px(&out, 0, 0), (2, 1));
        let (_, _, out) = upright(&b, 3, 2, 12, Transform::Flipped, true);
        assert_eq!(px(&out, 0, 0), (2, 0));
        assert_eq!(px(&out, 2, 1), (0, 1));
    }

    #[test]
    fn rows_may_be_padded() {
        // A stride longer than the row: the padding is skipped.
        let mut b = Vec::new();
        for y in 0..2u8 {
            for x in 0..3u8 {
                b.extend_from_slice(&[x, y, 0, 255]);
            }
            b.extend_from_slice(&[99; 4]);
        }
        let (_, _, out) = upright(&b, 3, 2, 16, Transform::Normal, true);
        assert_eq!(&out[12..16], &[0, 1, 0, 255]);
    }
}
