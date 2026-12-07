//! A colour scheme from a picture, as Iris makes it (`victi-shell palette`).
//!
//! Iris (Harman1307, MIT, <https://github.com/Harman1307/iris>, the AUR's
//! `iris-colors` 0.1.1) is what shell looks written for Hyprland run on a
//! wallpaper change to take their colours from it (Vitreus runs `iris
//! --json-only --dark 1 --glass PICTURE`). It needs Python with Pillow and
//! NumPy, which a VictiDE system need not have; this is its generator
//! (`iris/generator.py`) for the colours such a shell reads, in Rust, with
//! the `image` crate the supervisor decodes wallpapers with: the picture
//! made 150 px at most, its colours grouped in CIELAB by k-means (14
//! groups, 14 rounds), each group weighed by its chroma, saturation and
//! share of the picture (the middle counting a little more), and from those
//! the background, surface, text, dim text, accent and the three signal
//! colours, each held to a contrast against the background. Iris starts its
//! k-means from 14 pixels its random generator picks; here they are 14
//! pixels spread evenly through the picture taken in order of lightness, so
//! the same picture always gives the same colours. The output is Iris's
//! JSON (`--json-only`): `bg`, `surface`, `fg`, `dim`, `accent`, `red`,
//! `green`, `yellow`, `dark`, `tone_l` (its syntax colours are not made).
//!
//! This is a translation of Iris's `iris/generator.py` (0.1.1, SHA-256
//! `b550efb9313499e20c1de1caa710efc9b250ef42fbd8753d1d522f64a342a449`),
//! not an independent implementation: its constants and steps are Iris's.
//! Iris is under the MIT licence, which allows it in this GPL-3.0 program
//! with its notice kept: `supervisor/src/palette.LICENSE-iris.txt`, and
//! THIRD-PARTY.md.
//!
//! Copyright (c) 2024 the Iris authors (Harman1307). MIT licence: see
//! `palette.LICENSE-iris.txt` beside this file.

use std::path::Path;

use serde_json::json;

/// Iris's options: `--dark` (-1 the picture decides, 0 light, 1 dark) and
/// `--glass` (the background a little further from the middle, for glass).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub dark: i32,
    pub glass: bool,
}

/// One group of the picture's colours.
#[derive(Debug, Clone, Copy)]
struct Entry {
    h: f64,
    s: f64,
    l: f64,
    c: f64,
    mass: f64,
    sig: f64,
}

fn lin(c: f64) -> f64 {
    let c = c / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn lab(r: f64, g: f64, b: f64) -> [f64; 3] {
    let (rl, gl, bl) = (lin(r), lin(g), lin(b));
    let x = rl * 0.4124564 + gl * 0.3575761 + bl * 0.1804375;
    let y = rl * 0.2126729 + gl * 0.7151522 + bl * 0.0721750;
    let z = rl * 0.0193339 + gl * 0.1191920 + bl * 0.9503041;
    let f = |t: f64| {
        if t > 0.008856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    let (fx, fy, fz) = (f(x / 0.95047), f(y), f(z / 1.08883));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// Hue in degrees, saturation and lightness (0..1) of 0..255 channels.
fn hsl(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    let (r, g, b) = (r / 255.0, g / 255.0, b / 255.0);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let l = (mx + mn) / 2.0;
    if mx == mn {
        return (0.0, 0.0, l);
    }
    let d = mx - mn;
    let s = if l > 0.5 { d / (2.0 - mx - mn) } else { d / (mx + mn) };
    let h = if mx == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if mx == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h * 60.0, s, l)
}

fn rgb_of(h: f64, s: f64, l: f64) -> [u8; 3] {
    let h = h / 360.0;
    let (s, l) = (s.clamp(0.0, 1.0), l.clamp(0.0, 1.0));
    if s == 0.0 {
        let v = (l * 255.0).round() as u8;
        return [v, v, v];
    }
    let hue = |p: f64, q: f64, t: f64| {
        let t = t.rem_euclid(1.0);
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let ch = |t: f64| (hue(p, q, t) * 255.0).round().clamp(0.0, 255.0) as u8;
    [ch(h + 1.0 / 3.0), ch(h), ch(h - 1.0 / 3.0)]
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn luminance(c: [u8; 3]) -> f64 {
    0.2126 * lin(f64::from(c[0])) + 0.7152 * lin(f64::from(c[1])) + 0.0722 * lin(f64::from(c[2]))
}

fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Lightness moved in steps of 0.005 until the colour clears `target`
/// against `against`, no further than 0.18 (darker) or 0.82 (lighter).
fn nudge(h: f64, s: f64, mut l: f64, target: f64, against: [u8; 3], darker: bool) -> (f64, f64, f64) {
    let step = if darker { -0.005 } else { 0.005 };
    let limit = if darker { 0.18 } else { 0.82 };
    for _ in 0..130 {
        if contrast(rgb_of(h, s, l), against) >= target {
            return (h, s, l);
        }
        l += step;
        if (darker && l < limit) || (!darker && l > limit) {
            l = limit;
            break;
        }
    }
    (h, s, l)
}

fn hue_dist(a: f64, b: f64) -> f64 {
    let d = (a - b).abs() % 360.0;
    if d <= 180.0 { d } else { 360.0 - d }
}

fn hue_toward(h: f64, target: f64, amount: f64) -> f64 {
    let mut d = target - h;
    if d > 180.0 {
        d -= 360.0;
    }
    if d < -180.0 {
        d += 360.0;
    }
    (h + d * amount).rem_euclid(360.0)
}

/// The picture's pixels (RGB), made at most 150 px on its longer side,
/// and its width.
fn pixels(path: &Path) -> Result<(Vec<[f64; 3]>, usize), String> {
    let img = image::ImageReader::open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .with_guessed_format()
        .map_err(|e| format!("{}: {e}", path.display()))?
        .decode()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let small = img.resize(150, 150, image::imageops::FilterType::Lanczos3).to_rgb8();
    let width = small.width() as usize;
    Ok((
        small
            .pixels()
            .map(|p| [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])])
            .collect(),
        width,
    ))
}

struct Sampled {
    entries: Vec<Entry>,
    avg_l: f64,
    dark_ratio: f64,
    light_ratio: f64,
    grey_ratio: f64,
    black_ratio: f64,
    white_ratio: f64,
}

fn sample(px: &[[f64; 3]], width: usize) -> Sampled {
    let n = px.len().max(1);
    let height = n.div_ceil(width.max(1));
    let labs: Vec<[f64; 3]> = px.iter().map(|p| lab(p[0], p[1], p[2])).collect();
    let hsls: Vec<(f64, f64, f64)> = px.iter().map(|p| hsl(p[0], p[1], p[2])).collect();
    // The middle counts a little more (up to 18 % less in the corners).
    let weight: Vec<f64> = (0..px.len())
        .map(|i| {
            let (x, y) = ((i % width) as f64, (i / width) as f64);
            let cx = ((x + 0.5) / width as f64 - 0.5).abs() * 2.0;
            let cy = ((y + 0.5) / height as f64 - 0.5).abs() * 2.0;
            1.0 - ((cx * cx + cy * cy).sqrt() / std::f64::consts::SQRT_2) * 0.18
        })
        .collect();

    const K: usize = 14;
    let mut order: Vec<usize> = (0..px.len()).collect();
    order.sort_by(|a, b| labs[*a][0].total_cmp(&labs[*b][0]));
    let k = K.min(px.len());
    let mut centres: Vec<[f64; 3]> = (0..k).map(|i| labs[order[(i * 2 + 1) * px.len() / (2 * k)]]).collect();
    let mut assign = vec![0usize; px.len()];
    for _ in 0..14 {
        for (i, p) in labs.iter().enumerate() {
            let mut best = (f64::MAX, 0);
            for (j, c) in centres.iter().enumerate() {
                let d = (p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2) + (p[2] - c[2]).powi(2);
                if d < best.0 {
                    best = (d, j);
                }
            }
            assign[i] = best.1;
        }
        let mut sum = vec![[0.0; 3]; k];
        let mut count = vec![0usize; k];
        for (i, p) in labs.iter().enumerate() {
            let j = assign[i];
            for c in 0..3 {
                sum[j][c] += p[c];
            }
            count[j] += 1;
        }
        for j in 0..k {
            if count[j] > 0 {
                centres[j] = [
                    sum[j][0] / count[j] as f64,
                    sum[j][1] / count[j] as f64,
                    sum[j][2] / count[j] as f64,
                ];
            }
        }
    }
    let mut entries = Vec::new();
    for j in 0..k {
        let (mut tw, mut h, mut s, mut l, mut c) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for (i, p) in labs.iter().enumerate() {
            if assign[i] != j {
                continue;
            }
            let w = weight[i];
            tw += w;
            h += hsls[i].0 * w;
            s += hsls[i].1 * w;
            l += hsls[i].2 * w;
            c += (p[1] * p[1] + p[2] * p[2]).sqrt() * w;
        }
        if tw < 1.0 {
            continue;
        }
        entries.push(Entry {
            h: h / tw,
            s: s / tw,
            l: l / tw,
            c: c / tw,
            mass: tw,
            sig: 0.0,
        });
    }
    let total: f64 = entries.iter().map(|e| e.mass).sum::<f64>().max(1.0);
    for e in &mut entries {
        e.sig = e.c * 0.50 + e.s * 100.0 * 0.30 + e.mass / total * 100.0 * 0.20;
    }
    entries.sort_by(|a, b| b.sig.total_cmp(&a.sig));

    let share = |f: &dyn Fn(&(f64, f64, f64)) -> bool| hsls.iter().filter(|x| f(x)).count() as f64 / n as f64;
    Sampled {
        entries,
        avg_l: hsls.iter().map(|x| x.2).sum::<f64>() / n as f64,
        dark_ratio: share(&|x| x.2 < 0.40),
        light_ratio: share(&|x| x.2 > 0.60),
        grey_ratio: share(&|x| x.1 < 0.12),
        black_ratio: share(&|x| x.2 < 0.05),
        white_ratio: share(&|x| x.2 > 0.95),
    }
}

/// Iris's scheme for the picture at `path`, as its `--json-only` prints it.
pub fn of_picture(path: &Path, o: Options) -> Result<serde_json::Value, String> {
    let (px, width) = pixels(path)?;
    if px.is_empty() {
        return Err(format!("{}: no pixels", path.display()));
    }
    Ok(scheme(&px, width.max(1), o))
}

/// The scheme of pixels (rows of `width`).
fn scheme(px: &[[f64; 3]], width: usize, o: Options) -> serde_json::Value {
    let t = sample(px, width);
    let pure_black = t.black_ratio > 0.45;
    let pure_white = t.white_ratio > 0.45;
    let grey = t.grey_ratio > 0.70 && t.black_ratio < 0.30 && t.white_ratio < 0.30;
    let dark = match o.dark {
        1 => true,
        0 => false,
        _ if t.dark_ratio > 0.52 => true,
        _ if t.light_ratio > 0.52 => false,
        _ => t.avg_l < 0.50,
    };
    let mut pal = t.entries.clone();
    if pal.is_empty() {
        pal.push(Entry {
            h: 218.0,
            s: 0.22,
            l: 0.50,
            c: 18.0,
            mass: 1000.0,
            sig: 50.0,
        });
    }

    // The background: the heaviest group on the scheme's side.
    let (bg_h, bg_s, bg_l) = if grey {
        match (dark, pure_black, pure_white) {
            (true, true, _) => (0.0, 0.005, 0.015),
            (true, false, _) => (0.0, 0.02, 0.13),
            (false, _, true) => (0.0, 0.005, 0.985),
            (false, _, false) => (0.0, 0.02, 0.87),
        }
    } else {
        let mut by_mass = pal.clone();
        by_mass.sort_by(|a, b| b.mass.total_cmp(&a.mass));
        if dark {
            let src = by_mass
                .iter()
                .find(|e| e.l < 0.52)
                .copied()
                .unwrap_or_else(|| *pal.iter().min_by(|a, b| a.l.total_cmp(&b.l)).unwrap());
            if pure_black {
                (0.0, 0.005, 0.015)
            } else {
                let mut l = src.l.clamp(0.12, 0.28);
                if o.glass {
                    l = (l - 0.02).max(0.10);
                }
                (src.h, src.s, l)
            }
        } else {
            let src = by_mass
                .iter()
                .find(|e| e.l > 0.48)
                .copied()
                .unwrap_or_else(|| *pal.iter().max_by(|a, b| a.l.total_cmp(&b.l)).unwrap());
            if pure_white {
                (0.0, 0.005, 0.985)
            } else {
                let mut l = src.l.clamp(0.72, 0.92);
                if o.glass {
                    l = (l + 0.02).min(0.94);
                }
                (src.h, src.s, l)
            }
        }
    };
    let bg = rgb_of(bg_h, bg_s, bg_l);
    let surface = if dark {
        rgb_of(bg_h, bg_s, (bg_l + 0.07).clamp(0.10, 0.36))
    } else {
        rgb_of(bg_h, bg_s, (bg_l - 0.07).clamp(0.60, 0.90))
    };

    // The text: the lightest group (dark), the darkest (light).
    let (fg_h, fg_s, fg_l) = if grey {
        if dark { (0.0, 0.01, 0.88) } else { (0.0, 0.01, 0.12) }
    } else if dark {
        let src = *pal.iter().max_by(|a, b| a.l.total_cmp(&b.l)).unwrap();
        let l = (if src.l > 0.60 { src.l } else { 0.82 }).clamp(0.75, 0.91);
        let (h, s, l) = nudge(src.h, src.s, l, 4.5, bg, false);
        (h, s, l.clamp(0.72, 0.91))
    } else {
        let src = *pal.iter().min_by(|a, b| a.l.total_cmp(&b.l)).unwrap();
        let (h, s, l) = nudge(src.h, (src.s * 0.60).min(0.25), 0.11, 7.0, bg, true);
        (h, s, l.clamp(0.08, 0.20))
    };
    let fg = rgb_of(fg_h, fg_s, fg_l);
    let dim_l = bg_l + (fg_l - bg_l) * 0.38;
    let dim = if grey {
        rgb_of(0.0, 0.01, dim_l)
    } else {
        rgb_of(bg_h, (bg_s * 0.65).clamp(0.04, 0.40), dim_l)
    };

    // The accent: weighty and far in hue from the background.
    let accent = if grey {
        if dark {
            rgb_of(220.0, 0.22, 0.68)
        } else {
            rgb_of(220.0, 0.35, 0.38)
        }
    } else {
        let mut best = pal[0];
        let mut best_score = -1.0;
        for e in &pal {
            let score = e.sig * 0.60 + (hue_dist(e.h, bg_h) / 90.0).min(1.0) * 40.0 * 0.40;
            if score > best_score {
                best_score = score;
                best = *e;
            }
        }
        if dark {
            let mut l = best.l;
            if l < 0.45 {
                l = 0.58 + (best.c / 60.0) * 0.14;
            }
            let (h, s, l) = nudge(best.h, best.s, l.clamp(0.48, 0.80), 3.0, bg, false);
            rgb_of(h, s, l.clamp(0.45, 0.82))
        } else {
            let mut l = best.l;
            if l > 0.55 {
                l = 0.36 - (best.c / 60.0) * 0.08;
            }
            let (h, s, l) = nudge(best.h, best.s, l.clamp(0.22, 0.52), 4.0, bg, true);
            rgb_of(h, s, l.clamp(0.18, 0.55))
        }
    };

    // Red, green and yellow: the picture's own nearest hue if close enough.
    let semantic = |target: f64, tol: f64| -> [u8; 3] {
        if grey {
            return if dark {
                rgb_of(target, 0.40, 0.68)
            } else {
                rgb_of(target, 0.62, 0.38)
            };
        }
        let floor = if dark { 0.40 } else { 0.75 };
        let near = pal
            .iter()
            .map(|e| (hue_dist(e.h, target), e))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(d, e)| (d, *e));
        let (mut h, mut s, mut l) = match near {
            Some((d, e)) if d < tol => (e.h, e.s.max(floor), e.l),
            Some((d, e)) => {
                let rotate = d.min(35.0);
                (
                    hue_toward(e.h, target, if d > 0.0 { rotate / d } else { 1.0 }),
                    e.s.max(floor),
                    e.l,
                )
            }
            None => (target, if dark { 0.45 } else { 0.80 }, 0.55),
        };
        if dark {
            (h, s, l) = nudge(h, s, l.clamp(0.52, 0.78), 3.0, bg, false);
            rgb_of(h, s, l.clamp(0.48, 0.82))
        } else {
            s = s.max(0.75);
            (h, s, l) = nudge(h, s, l.clamp(0.25, 0.42), 6.0, bg, true);
            rgb_of(h, s, l.clamp(0.22, 0.45))
        }
    };
    let (red, green, yellow) = (semantic(5.0, 60.0), semantic(138.0, 62.0), semantic(48.0, 52.0));

    json!({
        "bg": hex(bg),
        "surface": hex(surface),
        "fg": hex(fg),
        "dim": hex(dim),
        "accent": hex(accent),
        "red": hex(red),
        "green": hex(green),
        "yellow": hex(yellow),
        "dark": dark,
        "tone_l": (t.avg_l * 1000.0).round() / 1000.0,
    })
}

/// `victi-shell palette [--json-only] [--dark -1|0|1] [--glass] PICTURE`
/// (Iris's command line): the scheme as one line of JSON.
pub fn command(args: &[String]) -> Result<String, String> {
    let mut o = Options { dark: -1, glass: false };
    let mut path = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json-only" | "--debug" => {}
            "--glass" => o.glass = true,
            "--dark" => {
                o.dark = it
                    .next()
                    .and_then(|v| v.parse().ok())
                    .filter(|v| (-1..=1).contains(v))
                    .ok_or("--dark wants -1, 0 or 1")?;
            }
            "-i" | "--image" => path = it.next().cloned(),
            other if other.starts_with('-') => return Err(format!("unknown option {other}")),
            other => path = Some(other.to_owned()),
        }
    }
    let path = path.ok_or("palette: which picture?")?;
    of_picture(Path::new(&path), o).map(|v| v.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(colours: &[([f64; 3], usize)]) -> Vec<[f64; 3]> {
        colours.iter().flat_map(|(c, n)| std::iter::repeat_n(*c, *n)).collect()
    }

    #[test]
    fn a_dark_blue_picture_with_orange_gives_a_dark_blue_scheme_and_an_orange_accent() {
        let px = fill(&[
            ([12.0, 26.0, 46.0], 8000),
            ([30.0, 60.0, 80.0], 1500),
            ([230.0, 120.0, 30.0], 500),
        ]);
        let v = scheme(&px, 100, Options { dark: 1, glass: true });
        let bg = victi_hex(&v["bg"]);
        assert!(bg[2] > bg[0], "the background keeps the picture's blue: {v}");
        let acc = victi_hex(&v["accent"]);
        assert!(
            acc[0] > acc[2],
            "the accent is the orange, far in hue from the blue: {v}"
        );
        assert!(
            contrast(victi_hex(&v["fg"]), bg) >= 4.5,
            "text reads on the background: {v}"
        );
        assert_eq!(v["dark"], true);
    }

    #[test]
    fn another_picture_gives_other_colours() {
        let blue = scheme(
            &fill(&[([12.0, 26.0, 46.0], 9000), ([40.0, 90.0, 200.0], 1000)]),
            100,
            Options { dark: 1, glass: true },
        );
        let red = scheme(
            &fill(&[([46.0, 12.0, 12.0], 9000), ([200.0, 60.0, 40.0], 1000)]),
            100,
            Options { dark: 1, glass: true },
        );
        assert_ne!(blue["accent"], red["accent"]);
        assert_ne!(blue["bg"], red["bg"]);
    }

    #[test]
    fn a_grey_picture_gives_iris_grey_scheme() {
        let v = scheme(
            &fill(&[([128.0, 128.0, 128.0], 10000)]),
            100,
            Options { dark: 1, glass: false },
        );
        assert_eq!(v["bg"], hex(rgb_of(0.0, 0.02, 0.13)));
        assert_eq!(v["accent"], hex(rgb_of(220.0, 0.22, 0.68)));
    }

    #[test]
    fn the_command_line_is_iris() {
        assert!(command(&["--json-only".into(), "--dark".into(), "2".into(), "x".into()]).is_err());
        assert!(command(&["--json-only".into()]).is_err());
    }

    fn victi_hex(v: &serde_json::Value) -> [u8; 3] {
        crate::picture::parse_hex(v.as_str().unwrap()).unwrap()
    }
}
