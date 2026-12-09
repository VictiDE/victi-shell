//! Where a plugin's popup goes under a shell look (victi-session's
//! docs/look-vitreus.md, "Plugins under Vitreus"): against the point its
//! tray item was pressed at (the item's `Activate` x and y), on the side
//! away from the look's bar, inside the output's usable area less the room
//! the look's style says its bar takes, and clear of the output's corners
//! (a look keeps things of its own there: Vitreus's corner dock). Pure, so
//! it is tested on its own.

/// A rectangle in logical pixels: x, y, width, height.
pub type Rect = [f64; 4];

/// The room a look's bar takes along each edge: top, right, bottom, left.
pub type Room = [f64; 4];

/// How far from a screen's corner a popup stays (both ways).
pub const CORNER: f64 = 56.0;
/// The gap between the point and the popup, and the popup and an edge.
pub const GAP: f64 = 8.0;

/// Which way the popup opens from its point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Below the point (the bar is at the top).
    Down,
    Up,
    /// To the right of the point (the bar is on the left).
    Right,
    Left,
}

/// The side away from the bar: the edge with the most room; with none,
/// away from the edge the point is nearest to.
pub fn side(output: Rect, room: Room, at: (f64, f64)) -> Side {
    let [top, right, bottom, left] = room;
    let most = top.max(right).max(bottom).max(left);
    if most > 0.0 {
        return if most == top {
            Side::Down
        } else if most == bottom {
            Side::Up
        } else if most == left {
            Side::Right
        } else {
            Side::Left
        };
    }
    let [x, y, w, h] = output;
    let d = [
        (at.1 - y, Side::Down),
        (y + h - at.1, Side::Up),
        (at.0 - x, Side::Right),
        (x + w - at.0, Side::Left),
    ];
    d.iter()
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(Side::Down, |(_, s)| *s)
}

/// The popup's place on the output (its x and y from the output's top
/// left, in logical pixels) and its height (no more than there is room
/// for). `usable` is the output's usable area (global, as metator says it),
/// `output` its whole rectangle, `at` the point (global), `size` the
/// popup's width and the height it wants.
pub fn place(output: Rect, usable: Rect, room: Room, at: (f64, f64), size: (f64, f64)) -> (f64, f64, f64) {
    let [ox, oy, ow, oh] = output;
    // The area: the usable area less the room, then less a gap.
    let l = usable[0].max(ox + room[3]) + GAP;
    let t = usable[1].max(oy + room[0]) + GAP;
    let r = (usable[0] + usable[2]).min(ox + ow - room[1]) - GAP;
    let b = (usable[1] + usable[3]).min(oy + oh - room[2]) - GAP;
    let (w, want) = size;
    let w = w.min((r - l).max(0.0));
    let h = want.min((b - t).max(0.0));
    // The point, inside the area (a tray item outside it: the nearest).
    let ax = at.0.clamp(l, r.max(l));
    let ay = at.1.clamp(t, b.max(t));
    let fit = |v: f64, lo: f64, hi: f64| v.clamp(lo, (hi).max(lo));
    let (mut x, mut y) = match side(output, room, at) {
        Side::Down => (fit(ax - w / 2.0, l, r - w), fit(ay + GAP, t, b - h)),
        Side::Up => (fit(ax - w / 2.0, l, r - w), fit(ay - GAP - h, t, b - h)),
        Side::Right => (fit(ax + GAP, l, r - w), fit(ay - h / 2.0, t, b - h)),
        Side::Left => (fit(ax - GAP - w, l, r - w), fit(ay - h / 2.0, t, b - h)),
    };
    // Clear of the corners: a popup that reaches into a corner's square is
    // moved along the edge it is on, out of it.
    let inside_x = |x: f64| x < ox + CORNER || x + w > ox + ow - CORNER;
    let inside_y = |y: f64| y < oy + CORNER || y + h > oy + oh - CORNER;
    if inside_x(x) && inside_y(y) {
        let along_top_or_bottom = matches!(side(output, room, at), Side::Down | Side::Up);
        if along_top_or_bottom {
            x = fit(x, ox + CORNER, ox + ow - CORNER - w);
        } else {
            y = fit(y, oy + CORNER, oy + oh - CORNER - h);
        }
    }
    (x - ox, y - oy, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUT: Rect = [0.0, 0.0, 1920.0, 1080.0];

    #[test]
    fn under_a_top_bar_it_opens_below_the_item_inside_the_room() {
        // The look's bar takes 56 px at the top and reserves nothing.
        let (x, y, h) = place(OUT, OUT, [56.0, 0.0, 0.0, 0.0], (1700.0, 20.0), (360.0, 400.0));
        assert_eq!(h, 400.0);
        assert!(y >= 56.0 + GAP, "{y}");
        assert!((x + 180.0 - 1700.0).abs() < 1.0, "centred on the item: {x}");
    }

    #[test]
    fn at_the_bottom_it_opens_above_and_never_past_the_edge_or_into_a_corner() {
        let (x, y, h) = place(OUT, OUT, [0.0, 0.0, 60.0, 0.0], (1910.0, 1060.0), (360.0, 300.0));
        assert!(y + h <= 1080.0 - 60.0 - GAP + 0.01, "{y} {h}");
        assert!(x + 360.0 <= 1920.0 - GAP, "{x}");
        // Its bottom right is not in the corner's square.
        assert!(!(x + 360.0 > 1920.0 - CORNER && y + h > 1080.0 - CORNER));
    }

    #[test]
    fn a_side_bar_opens_it_beside_and_a_tall_one_is_cut_to_the_room() {
        let (x, y, h) = place(OUT, OUT, [0.0, 0.0, 0.0, 64.0], (30.0, 540.0), (360.0, 5000.0));
        assert!(x >= 64.0 + GAP, "{x}");
        assert!(h <= 1080.0 - 2.0 * GAP + 0.01);
        assert!(y >= 0.0);
        // In the corner's square nowhere.
        assert!(!(x < CORNER && y < CORNER));
    }

    #[test]
    fn on_a_second_output_its_place_is_from_that_output() {
        let second = [1920.0, 0.0, 1280.0, 1024.0];
        let (x, y, _) = place(
            second,
            second,
            [48.0, 0.0, 0.0, 0.0],
            (1920.0 + 600.0, 10.0),
            (300.0, 200.0),
        );
        assert!((x - 450.0).abs() < 1.0, "{x}");
        assert!(y >= 48.0);
    }

    #[test]
    fn with_no_room_it_opens_away_from_the_nearest_edge() {
        assert_eq!(side(OUT, [0.0; 4], (900.0, 1075.0)), Side::Up);
        assert_eq!(side(OUT, [0.0; 4], (5.0, 500.0)), Side::Right);
        assert_eq!(side(OUT, [0.0; 4], (900.0, 3.0)), Side::Down);
    }
}
