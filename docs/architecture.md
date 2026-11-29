# victi-shell architecture

## Role

This repository is the look of VictiDE. It holds scenes and their logic, one small supervisor binary, and the screen lock (`victi-lock`, a binary of its own). It has no rendering code and no window policy.

## Layout

```
victi-shell/
  bar/                 the top bar
  launcher/
  notifications/       popups and the notification centre
  osd/                 volume, brightness, layout indicators
  lock/                the screen lock: the `victi-lock` binary (Rust) and its scene, lock.scn (see lock/README.md)
  wm/                  scenes metator shows
    frame/  overview/  switcher/
  lib/                 shared pieces
    tokens.scn         radii, spacing, type sizes, motion parameters
    theme.scn          a part every scene includes: the theme facts and the colours made from them
    materials.scn      named materials: bar glass, card glass, frame glass
    controls/          button, switch, slider, list row, text field
  logic/               shared Luau modules
  supervisor/          the `victi-shell` binary (Rust)
    src/main.rs        arguments, wiring, the settings watcher
    src/group.rs       one scaena process per group: restart, push the theme, stop
    src/policy.rs      the restart back-off
    src/facts.rs       victi.toml values as `scaena --say` lines
  tests/
    check.sh           every scene passes `scaena --check`
    shots/             reference pictures of each scene, headless
```

## Processes

The supervisor starts one `scaena` process per group and restarts a group that exits:

| Process | Scenes | Why separate |
|---|---|---|
| bar | `bar/`, `osd/` | always on screen |
| notifications | `notifications/` | owns the notification D-Bus name |
| launcher | `launcher/` | started on demand, exits when closed |
| lock | `lock/` | must not share a process with anything that can crash it |

The lock is its own program, `victi-lock`, not a scaena process the supervisor runs: it holds the session lock, reads the password and talks to PAM, and draws its scene through scaena's embedding. It is started on demand (a key binding, the session) or runs as `victi-lock --daemon` to lock when idle. The scenes in `wm/` are not started here: `metator` loads them.

## Shared pieces

- `lib/tokens.scn` is the single place for sizes and motion. Scenes do not hard-code them.
- `lib/materials.scn` names the materials. A scene asks for "bar glass", and the parameters sent to `limen` come from here. High contrast replaces every material with an opaque fill, in this one file. Today the components draw scaena's own glass; on `limen` the compositor draws the material, and the mapping from each name to compositor parameters is added in scaena later.
- `lib/theme.scn` declares the theme facts and the colours and text sizes derived from them. Scenes pull it in with `include`, so every scene has the same facts under the same names.
- Theme values (accent colour, light or dark, font, font size, reduced motion, high contrast) come from `victi-config` and reach scenes as facts set by the supervisor, so a change applies without a restart. The mechanism is `scaena --say NAME fact ...` on the scene's control socket (see below).

### How the theme reaches a scene

Each scaena process is started with `--answer-as victi-<group>`, which names its control socket (`$XDG_RUNTIME_DIR/scaena/victi-<group>.sock`). The supervisor watches `victi.toml` with `victi-config` and, when the child is up and whenever the values change, runs one `scaena --say victi-<group> LINE...`, whose lines are:

| Line | Scene declaration |
|---|---|
| `fact scheme dark` or `light` | `fact scheme: dark \| light` |
| `fact accent_r 0.3569` (and `_g`, `_b`) | numbers 0 to 1, read with `rgb(accent_r, accent_g, accent_b)` |
| `fact font_size 11` | a number, in points |
| `fact reduced_motion true` | a bool |
| `fact high_contrast false` | a bool |
| `text font Inter` | a live text, used as `family: font` |

Facts hold numbers, bools and enums only, never text or colours, which is why the accent travels as three channels and the font as a live text. A scene that is not up yet refuses the connection, so the supervisor retries every 250 ms until it is.

## Rules every scene follows

- Every action is reachable from the keyboard, and the focused element is visible.
- With reduced motion on, springs settle at once.
- Elements that act carry a role and a label.
- Text uses the font size from settings as its base.

## The lock

`victi-lock` (`lock/`, see `lock/README.md`) is a Rust program, not a scene with logic: it owns the `ext-session-lock-v1` lock, a lock surface and a glass card subsurface per monitor, the keyboard (xkbcommon), the password (one locked, wiped buffer) and PAM (on a thread of its own, through the C interface), and shows `lock/lock.scn` with `pleamar::embed`. The scene only draws what it is told as facts: the phase (`entry`, `checking`, `failed`, `waiting`), how many dots, the message, Caps Lock, the layout, the clock and the date, each monitor's size and where its card goes. Typing never reaches the scene, so no part of the password is in the scene's state, its logic or what `--say` can read.

The scene follows the shared rules: keyboard only (type, Enter, Backspace, Escape), the field always has the focus and shows its ring, reduced motion changes the error ring at once, high contrast gives a black or white backdrop, an opaque card and full-strength text, and every size follows the font size (the card grows with it). The backdrop is the lock's own (limen shows nothing of the session while locked); the card's glass (`CardGlass`) is drawn by limen over it.

Its tests run against a headless `limen`, never against a live session, because a lock that dies leaves the session locked on purpose: `lock/tests/e2e.rs` locks a session, types through limen's debug socket and checks the screen; limen's own `tests/lock` checks the compositor's side frame by frame.

## Tests

- `scaena --check` on every scene.
- A reference picture per scene, taken headless in `limen`.
- Lock scenarios: the compositor's side in `limen/tests/lock`, the program's in `lock/tests/e2e.rs` (under the `limen` binary), the whole session's in `victi-session/tests` (later).

## First milestone

Done: `lib/tokens.scn`, `lib/theme.scn`, two materials, a bar with a clock, one frame scene (`wm/frame/frame.scn`, not wired to metator yet), `tests/check.sh`, and the supervisor starting the bar and pushing the theme. The bar has been drawn under `limen` headless by `victi-session`'s scenario (`tests/scenarios`), which checks its strip, the reserved 40 px and the clock's place in the picture; the frame scene has not been drawn yet.

Where the scene language fell short, and how this repository works around it:

- `surface` slots (`size`, `reserve`) take literal numbers, not names. The bar's height is written in `bar/bar.scn` and in `lib/tokens.scn`; `tests/check.sh` fails if they differ.
- There is no keyboard navigation in scaena, so nothing yet gives a bar element keyboard focus. The lock does not need it: its one field always has the focus, and `victi-lock` reads the keys.
- scaena's `highlight:` on glass is drawn in visible steps over a dark backdrop; the lock's card glass has none. The clock shows its focus ring on hover, from a `focused` fact that keyboard navigation will set.
- `role:` and `label:` exist on a zone, but only tell an agent (`--say describe`) what it is. The compositor and screen readers do not see them yet. Actionable elements carry both anyway.
- A restart gives a new scene process, so nothing is carried over; the supervisor pushes the theme again after each start.

## Open

- The design language itself: shapes, type, icon set, motion.
- Whether the launcher and notification centre are layers or windows.
- How scenes read live system state that upstream services do not cover.
