// A material: halftone and a pixelated backdrop. What is behind is cut into
// square cells, each the colour of what is behind it, and drawn as a dot of
// ink whose size follows the cell's darkness, as print does.
//
// Its parameters, a slot each in the order the scene declares them:
//   m.params[0].x  cell: the cell's size, logical px
//   m.params[1]    ink: a colour
//   m.params[2]    paper: a colour
//   m.params[3].x  print: 0 the pixelated backdrop, 1 the halftone
// The glass's `frost:` should blur at least a third of a cell, so that each
// cell's colour is an average of it (`m.blur`).

const LUMA: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);

fn material(m: MaterialIn) -> vec4<f32> {
    let cell = max(m.params[0].x, 2.0);
    let centre = (floor(m.position / cell) + 0.5) * cell;
    let seen = backdrop_blur(centre, cell * 0.35).rgb;
    let darkness = 1.0 - clamp(dot(seen, LUMA), 0.0, 1.0);
    // The dot's area is the darkness's share of the cell.
    let radius = sqrt(darkness) * cell * 0.7071;
    let edge = length(m.position - centre) - radius;
    let cover = clamp(0.5 - edge, 0.0, 1.0);
    let ink = m.params[1];
    let paper = m.params[2];
    let printed = mix(paper.rgb, ink.rgb, cover * ink.a);
    return vec4<f32>(mix(seen, printed, clamp(m.params[3].x, 0.0, 1.0)), 1.0);
}
