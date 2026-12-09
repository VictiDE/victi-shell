// The shell's own wallpaper: a still, soft mesh of light in the accent's
// family over a deep (dark) or pale (light) ground, so the glass of the bar,
// the cards and the panels has colour and shape to bend and frost.
//
// Painted once: it reads no time and no pointer, so it costs nothing while
// nothing changes. Mixed in Oklab, so the blends stay clean (no grey band
// between two hues), with a little noise to keep 8 bits from banding.
//
//   s.color   the accent, as the theme says it
//   s.a.x     0 dark … 1 light (a spring: it glides when the scheme changes)
//   s.a.y     1 in high contrast: the ground alone, flat
//   s.a.z     the screen's aspect is read from s.size; this is unused

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

fn to_srgb(c: vec3<f32>) -> vec3<f32> {
    let k = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    let lo = k * 12.92;
    let hi = 1.055 * pow(k, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, k <= vec3<f32>(0.0031308));
}

fn to_oklab(c: vec3<f32>) -> vec3<f32> {
    let l = 0.4122214708 * c.r + 0.5363325363 * c.g + 0.0514459929 * c.b;
    let m = 0.2119034982 * c.r + 0.6806995451 * c.g + 0.1073969566 * c.b;
    let s = 0.0883024619 * c.r + 0.2817188376 * c.g + 0.6299787005 * c.b;
    let l3 = pow(max(l, 0.0), 1.0 / 3.0);
    let m3 = pow(max(m, 0.0), 1.0 / 3.0);
    let s3 = pow(max(s, 0.0), 1.0 / 3.0);
    return vec3<f32>(
        0.2104542553 * l3 + 0.7936177850 * m3 - 0.0040720468 * s3,
        1.9779984951 * l3 - 2.4285922050 * m3 + 0.4505937099 * s3,
        0.0259040371 * l3 + 0.7827717662 * m3 - 0.8086757660 * s3,
    );
}

fn from_oklab(c: vec3<f32>) -> vec3<f32> {
    let l3 = c.x + 0.3963377774 * c.y + 0.2158037573 * c.z;
    let m3 = c.x - 0.1055613458 * c.y - 0.0638541728 * c.z;
    let s3 = c.x - 0.0894841775 * c.y - 1.2914855480 * c.z;
    let l = l3 * l3 * l3;
    let m = m3 * m3 * m3;
    let s = s3 * s3 * s3;
    return vec3<f32>(
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
    );
}

// A colour of the accent's hue turned by `turn` degrees, at lightness `l`
// and chroma `c` (Oklch).
fn hue(accent_lab: vec3<f32>, turn: f32, l: f32, c: f32) -> vec3<f32> {
    let h = atan2(accent_lab.z, accent_lab.y) + radians(turn);
    return vec3<f32>(l, c * cos(h), c * sin(h));
}

fn grain(p: vec2<f32>) -> f32 {
    let q = vec2<u32>(vec2<i32>(floor(p)));
    var h = q.x * 1597334673u ^ q.y * 3812015801u;
    h = (h ^ (h >> 15u)) * 2246822519u;
    h = (h ^ (h >> 13u)) * 3266489917u;
    h = h ^ (h >> 16u);
    return f32(h >> 8u) / 16777216.0;
}

fn shade(s: Shader) -> vec4<f32> {
    let light = clamp(s.a.x, 0.0, 1.0);
    let flat_ = clamp(s.a.y, 0.0, 1.0);
    let accent = to_oklab(to_linear(s.color.rgb));
    // Places measured on the short side, so the blobs stay round on any screen.
    let short = min(s.size.x, s.size.y);
    let p = s.pos / short;
    let wide = s.size / short;

    // The ground: deep and faintly of the accent's hue, a little lighter at
    // the top where the bar sits; or pale, a little warmer than white.
    let ground_dark = hue(accent, 0.0, mix(0.205, 0.155, s.uv.y), 0.022);
    let ground_light = hue(accent, 0.0, mix(0.965, 0.93, s.uv.y), 0.014);
    var lab = mix(ground_dark, ground_light, light);

    // Four soft lights: the accent, a neighbour on each side of it, and a
    // quiet one further round the wheel (never so far that it turns muddy).
    var at = array<vec2<f32>, 4>(
        vec2<f32>(0.16 * wide.x, 0.12),
        vec2<f32>(0.84 * wide.x, 0.26),
        vec2<f32>(0.58 * wide.x, 0.96),
        vec2<f32>(0.04 * wide.x, 0.88),
    );
    var reach = array<f32, 4>(0.62, 0.55, 0.70, 0.46);
    var turn = array<f32, 4>(-22.0, 26.0, 0.0, -58.0);
    var dark_l = array<f32, 4>(0.47, 0.41, 0.36, 0.30);
    var light_l = array<f32, 4>(0.86, 0.89, 0.84, 0.90);
    var chroma = array<f32, 4>(0.125, 0.10, 0.115, 0.055);
    var weight = array<f32, 4>(0.92, 0.80, 0.70, 0.55);
    for (var i = 0; i < 4; i++) {
        let d = length(p - at[i]) / reach[i];
        let w = exp(-d * d * 1.6) * weight[i];
        let c = hue(accent, turn[i], mix(dark_l[i], light_l[i], light), chroma[i] * mix(1.0, 0.72, light));
        lab = mix(lab, c, w);
    }
    // In high contrast: the ground alone.
    lab = mix(lab, mix(vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), light), flat_);

    var rgb = to_srgb(from_oklab(lab));
    // Half a level of noise either way: smooth in 8 bits, never a pattern.
    rgb += (grain(s.pos * s.scale) - 0.5) / 255.0;
    return vec4<f32>(rgb, 1.0);
}
