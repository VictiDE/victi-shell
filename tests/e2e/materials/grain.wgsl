// A material: grainy frost, the way sand-blasted glass looks up close. Each
// grain reads what is behind from a little way off and is a little lighter
// or darker; the grains stand still, so it costs nothing at rest.
//
// Its parameters, a slot each in the order the scene declares them:
//   m.params[0].x  grain: the grain's size, logical px
//   m.params[1].x  scatter: how far a grain reads off, px
//   m.params[2].x  strength: how much lighter or darker, 0 to 1
//   m.params[3]    tint: a colour (its alpha is how much it covers)
// The glass's `frost:` is how frosted it is under the grain (`m.blur`).

// A hash of a grain's cell, two numbers in 0..1, the same on every GPU.
fn grain_hash(cell: vec2<f32>) -> vec2<f32> {
    var v = vec2<u32>(vec2<i32>(cell));
    v = v * vec2<u32>(1664525u, 22695477u) + vec2<u32>(1013904223u, 2891336453u);
    v.x += v.y * 747796405u;
    v.y += v.x * 2891336453u;
    v = v ^ (v >> vec2<u32>(16u));
    return vec2<f32>(v & vec2<u32>(0xffffu)) / 65535.0;
}

fn material(m: MaterialIn) -> vec4<f32> {
    let size = max(m.params[0].x, 0.5);
    let h = grain_hash(floor(m.position / size));
    let scatter = (h - vec2<f32>(0.5)) * 2.0 * m.params[1].x;
    var colour = backdrop_blur(m.position + scatter, m.blur).rgb;
    colour = max(colour * (1.0 + (h.x - 0.5) * 2.0 * m.params[2].x), vec3<f32>(0.0));
    let tint = m.params[3];
    return vec4<f32>(colour * (1.0 - tint.a) + tint.rgb, 1.0);
}
