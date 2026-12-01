// The moon: a disc lit from the side the phase says (0 new, 0.25 first
// quarter, lit on the right, 0.5 full, 0.75 last quarter), its dark part
// faint. As seen from the north.
//
//   s.a.x    the phase, 0 to 1
//   s.color  the lit part; s.color2 the dark part
fn shade(s: Shader) -> vec4<f32> {
    let uv = s.uv * 2.0 - vec2<f32>(1.0, 1.0);
    let r2 = dot(uv, uv);
    if (r2 > 1.0) {
        return vec4<f32>(0.0);
    }
    let z = sqrt(1.0 - r2);
    let ang = s.a.x * 6.2831853;
    let light = vec3<f32>(sin(ang), 0.0, -cos(ang));
    let lit = smoothstep(-0.04, 0.04, dot(vec3<f32>(uv.x, uv.y, z), light));
    let rim = 1.0 - smoothstep(0.94, 1.0, r2);
    let col = mix(s.color2.rgb, s.color.rgb, lit);
    return vec4<f32>(col, rim * mix(0.55, 1.0, lit));
}
