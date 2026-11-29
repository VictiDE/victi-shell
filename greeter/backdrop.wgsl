// The login screen's backdrop (greeter.scn): a quiet gradient with three
// soft lights of the accent and its neighbour, and a grain of half a step
// so the gradient never bands on an 8-bit screen. It does not read
// `s.time`: it is painted once and then rests.
//
//   s.a.x   1 in the light scheme
//   s.a.y   how strong the lights are (0 to 1)
//   s.color, s.color2   the two lights' colours

fn light_at(p: vec2<f32>, c: vec2<f32>, r: f32) -> f32 {
    let d = length(p - c) / r;
    return exp(-d * d);
}

fn grain(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(0.1031, 0.1030));
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * r.x) - 0.5;
}

fn shade(s: Shader) -> vec4<f32> {
    let light = s.a.x;
    let strength = s.a.y;
    let aspect = s.size.x / max(s.size.y, 1.0);
    // Distances measured in heights, so the lights stay round on any monitor.
    let p = vec2<f32>(s.uv.x * aspect, s.uv.y);
    let top = mix(vec3<f32>(0.030, 0.034, 0.050), vec3<f32>(0.800, 0.830, 0.880), light);
    let bottom = mix(vec3<f32>(0.055, 0.058, 0.082), vec3<f32>(0.905, 0.915, 0.940), light);
    var c = mix(top, bottom, smoothstep(0.0, 1.0, s.uv.y));
    let a = s.color.rgb;
    let b = s.color2.rgb;
    let k = mix(1.0, 0.55, light) * strength;
    c = mix(c, a, 0.34 * k * light_at(p, vec2<f32>(0.16 * aspect, 0.92), 0.62));
    c = mix(c, b, 0.30 * k * light_at(p, vec2<f32>(0.88 * aspect, 0.06), 0.70));
    c = mix(c, mix(a, b, 0.5), 0.14 * k * light_at(p, vec2<f32>(0.58 * aspect, 0.62), 0.38));
    // A little darker towards the corners.
    let v = length((s.uv - vec2<f32>(0.5, 0.5)) * vec2<f32>(1.0, 0.8));
    c = c * (1.0 - mix(0.32, 0.10, light) * smoothstep(0.35, 0.95, v));
    c = c + vec3<f32>(grain(s.pos * s.scale) / 255.0);
    return vec4<f32>(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
