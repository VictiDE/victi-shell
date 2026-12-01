// A ring meter: a faint track and an arc from the top, clockwise, as far as
// the level (the earlier design's Ring, without its gradient: one colour, the accent).
//
//   s.a.x   the level, 0 to 1
//   s.a.y   the ring's width, logical pixels
//   s.a.z   the track's opacity
//   s.color the arc; s.color2 the track
fn shade(s: Shader) -> vec4<f32> {
    let level = clamp(s.a.x, 0.0, 1.0);
    let c = s.size * 0.5;
    let p = s.pos - c;
    let r = length(p);
    let outer = min(c.x, c.y) - 1.0;
    let inner = outer - s.a.y;
    let aa = 0.75 / max(s.scale, 1.0);
    let ring = smoothstep(inner - aa, inner + aa, r) * (1.0 - smoothstep(outer - aa, outer + aa, r));
    if (ring <= 0.0) {
        return vec4<f32>(0.0);
    }
    var a = atan2(p.x, -p.y) / 6.2831853;
    if (a < 0.0) {
        a = a + 1.0;
    }
    let on = 1.0 - smoothstep(level - 0.003, level + 0.003, a);
    let track = vec4<f32>(s.color2.rgb, ring * s.a.z);
    let arc = vec4<f32>(s.color.rgb, ring);
    return mix(track, arc, on * step(0.001, level));
}
