# victi-shell architecture

## Role

This repository is the look of VictiDE. It holds scenes and their logic, and one small supervisor binary. It has no rendering code and no window policy.

## Layout

```
victi-shell/
  bar/                 the top bar
  launcher/
  notifications/       popups and the notification centre
  osd/                 volume, brightness, layout indicators
  lock/                the lock screen (ext-session-lock)
  wm/                  scenes metator shows
    frame/  overview/  switcher/
  lib/                 shared pieces
    tokens.scn         radii, spacing, type sizes, motion parameters
    materials.scn      named materials: bar glass, card glass, frame glass
    controls/          button, switch, slider, list row, text field
  logic/               shared Luau modules
  supervisor/          the `victi-shell` binary (Rust)
    src/main.rs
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

The scenes in `wm/` are not started here: `metator` loads them.

## Shared pieces

- `lib/tokens.scn` is the single place for sizes and motion. Scenes do not hard-code them.
- `lib/materials.scn` names the materials. A scene asks for "bar glass", and the parameters sent to `limen` come from here. High contrast replaces every material with an opaque fill, in this one file.
- Theme values (accent colour, light or dark, font, font size) come from `victi-config` and reach scenes as facts set by the supervisor, so a change applies without a restart.

## Rules every scene follows

- Every action is reachable from the keyboard, and the focused element is visible.
- With reduced motion on, springs settle at once.
- Elements that act carry a role and a label.
- Text uses the font size from settings as its base.

## The lock

The lock scene declares `kind: lock`, asks PAM through the runtime's `auth.check`, and unlocks only on success. It holds no other logic. Its tests run in a nested or headless `limen`, never against a live session, because a lock that dies leaves the session locked on purpose.

## Tests

- `scaena --check` on every scene.
- A reference picture per scene, taken headless in `limen`.
- Lock scenarios live in `limen/tests` and `victi-session/tests`.

## First milestone

`lib/tokens.scn`, one material, a bar with a clock, one frame scene, and the supervisor starting the bar.

## Open

- The design language itself: shapes, type, icon set, motion.
- Whether the launcher and notification centre are layers or windows.
- How scenes read live system state that upstream services do not cover.
