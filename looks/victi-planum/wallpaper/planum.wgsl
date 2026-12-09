// Planum's own wallpaper: calm, painted by this shader (no picture). A soft
// diagonal blend in the highlight's hue, deep (dark) or pale (light), and
// over it a few faint planes: wide sheets with straight edges, each a
// little lighter than the ground, crossing towards the lower right.
//
// Painted once: it reads no time and no pointer, so it costs nothing while
// nothing changes. Mixed in Oklab, with a little noise against banding.
//
//   s.color   the highlight (Planum's sky blue, or the person's accent)
//   s.a.x     0 dark … 1 light (a spring: it glides when the scheme changes)
//   s.a.y     1 in high contrast: the ground alone, flat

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

// How far `p` is inside the half-plane left of the line through `a` in
// direction `d`, softened over `soft`.
fn side(p: vec2<f32>, a: vec2<f32>, d: vec2<f32>, soft: f32) -> f32 {
    let n = normalize(vec2<f32>(-d.y, d.x));
    return smoothstep(-soft, soft, dot(p - a, n));
}

fn shade(s: Shader) -> vec4<f32> {
    let light = clamp(s.a.x, 0.0, 1.0);
    let flat_ = clamp(s.a.y, 0.0, 1.0);
    let hl = to_oklab(to_linear(s.color.rgb));
    let short = min(s.size.x, s.size.y);
    let p = s.pos / short;
    let wide = s.size / short;

    // The diagonal blend: from the upper left to the lower right.
    let t = clamp(dot(s.uv, vec2<f32>(0.55, 0.45)), 0.0, 1.0);
    let dark = hue(hl, 0.0, mix(0.30, 0.205, t), mix(0.045, 0.03, t));
    let pale = hue(hl, 0.0, mix(0.955, 0.875, t), mix(0.012, 0.03, t));
    var lab = mix(dark, pale, light);

    // The planes: three sheets, each bounded by two straight edges, a
    // little lighter (dark) or a little deeper (light) than the ground.
    let c = vec2<f32>(0.62 * wide.x, 0.58 * wide.y);
    var a = array<vec2<f32>, 3>(c + vec2<f32>(-0.35, 0.0), c + vec2<f32>(0.0, -0.1), c + vec2<f32>(0.3, 0.15));
    var d1 = array<vec2<f32>, 3>(vec2<f32>(1.0, -0.42), vec2<f32>(1.0, -0.62), vec2<f32>(1.0, -0.95));
    var d2 = array<vec2<f32>, 3>(vec2<f32>(0.3, 1.0), vec2<f32>(0.5, 1.0), vec2<f32>(0.85, 1.0));
    var lift = array<f32, 3>(0.028, 0.022, 0.018);
    for (var i = 0; i < 3; i++) {
        let w = side(p, a[i], d1[i], 0.004) * (1.0 - side(p, a[i], d2[i], 0.004));
        // Each sheet fades towards its far side, so the edges stay quiet.
        let fade = clamp(1.0 - length(p - a[i]) / 1.6, 0.0, 1.0);
        lab.x += w * fade * lift[i] * mix(1.0, -0.9, light);
    }
    // In high contrast: the ground alone.
    lab = mix(lab, mix(vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), light), flat_);

    var rgb = to_srgb(from_oklab(lab));
    rgb += (grain(s.pos * s.scale) - 0.5) / 255.0;
    return vec4<f32>(rgb, 1.0);
}
