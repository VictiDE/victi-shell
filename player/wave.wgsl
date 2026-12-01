// The player's progress line: up to where the song is, a sine that travels
// while it plays (flat when paused); after it a faint straight track; and a
// rounded upright knob where the song is. Drawn here rather than as a path,
// which holds 192 points and one stroke.
//
//   s.a  x: how far, 0..1   y: the sine's height, 0 (flat) .. 1
//        z: its phase, radians   w: the line's width
//   s.b  x: the knob's height, of the box's   y: the sine's wavelength / 2π
//        z: the track's alpha   w: the knob's width
//   s.color   the travelled part (the cover's colour)
//   s.color2  the track and the knob (the text colour)
//
// It reads no time: it is painted again only when a value moves.

fn over(top: vec4<f32>, under: vec4<f32>) -> vec4<f32> {
    let a = top.a + under.a * (1.0 - top.a);
    if (a <= 0.0) {
        return vec4<f32>(0.0);
    }
    let c = (top.rgb * top.a + under.rgb * under.a * (1.0 - top.a)) / a;
    return vec4<f32>(c, a);
}

// Coverage of a point `d` logical pixels from a line's middle, for a line
// `w` wide, smoothed over one device pixel.
fn cover(d: f32, w: f32, scale: f32) -> f32 {
    return clamp((w * 0.5 - d) * scale + 0.5, 0.0, 1.0);
}

fn shade(s: Shader) -> vec4<f32> {
    let frac = clamp(s.a.x, 0.0, 1.0);
    let amp = s.a.y;
    let phase = s.a.z;
    let lw = max(s.a.w, 1.0);
    let knob_h = s.b.x;
    let k = max(s.b.y, 1.0);
    let track_a = s.b.z;
    let knob_w = max(s.b.w, lw);
    let w = s.size.x;
    let h = s.size.y;
    let mid = h * 0.5;
    let p = s.pos;
    let cap = lw * 0.5;
    let end = w * frac;
    let height = amp * h * 0.2;

    // The track, from where the song is to the end.
    var out = vec4<f32>(0.0);
    if (end < w - cap) {
        let tx = clamp(p.x, max(end, cap), w - cap);
        let d = length(vec2<f32>(p.x - tx, p.y - mid));
        out = vec4<f32>(s.color2.rgb, cover(d, lw, s.scale) * track_a);
    }

    // The travelled part: the distance to the sine, divided by its slope.
    if (end > cap) {
        let x = clamp(p.x, cap, end);
        let y = mid + height * sin(x / k - phase);
        let slope = height / k * cos(x / k - phase);
        var d = 0.0;
        if (p.x == x) {
            d = abs(p.y - y) / sqrt(1.0 + slope * slope);
        } else {
            d = length(vec2<f32>(p.x - x, p.y - y));
        }
        out = over(vec4<f32>(s.color.rgb, cover(d, lw, s.scale)), out);
    }

    // The knob: an upright bar with round ends.
    let half = max(knob_h * h * 0.5 - knob_w * 0.5, 0.0);
    let ky = clamp(p.y, mid - half, mid + half);
    let kd = length(vec2<f32>(p.x - end, p.y - ky));
    out = over(vec4<f32>(s.color2.rgb, cover(kd, knob_w, s.scale) * step(0.01, knob_h)), out);
    return out;
}
