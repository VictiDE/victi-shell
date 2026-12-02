// A material (`material ripple = file "materials/ripple.wgsl" { … }`): a
// liquid ripple that follows the pointer. Rings run out from where the
// pointer is over the glass (from the middle while it is elsewhere) and bend
// what is behind as a wave on water would, fading with distance. It reads
// `m.time` and `m.pointer`, so pleamar makes it animated and following the
// pointer; with reduced motion the time stands, and the rings with it.
//
// Its parameters, a slot each in the order the scene declares them:
//   m.params[0].x  wave: how far it bends, logical px
//   m.params[1].x  length: the wavelength, px
//   m.params[2].x  speed: px per second
//   m.params[3].x  reach: how far the rings go before they fade, px
//   m.params[4]    tint: a colour (its alpha is how much it covers)
// The glass's `frost:` is the blur seen through it (`m.blur`).

const TAU: f32 = 6.2831853;

fn material(m: MaterialIn) -> vec4<f32> {
    let amplitude = m.params[0].x;
    let length_ = max(m.params[1].x, 1.0);
    let speed = m.params[2].x;
    let reach = max(m.params[3].x, 1.0);
    var centre = m.size * 0.5;
    if m.has_pointer > 0.5 {
        centre = m.pointer;
    }
    let d = m.position - centre;
    let r = length(d);
    let away = select(vec2<f32>(0.0), d / r, r > 1e-3);
    let phase = (r - m.time * speed) / length_ * TAU;
    let fade = exp(-r / reach);
    let seen = backdrop_blur(m.position + away * sin(phase) * amplitude * fade, m.blur).rgb;
    // The crests catch a little light.
    let crest = 0.5 + 0.5 * cos(phase);
    let tint = m.params[4];
    return vec4<f32>(seen * (1.0 - tint.a) + tint.rgb + vec3<f32>(0.06 * crest * fade), 1.0);
}
