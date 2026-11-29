# victi-shell architecture

## Role

This repository is the look of VictiDE. It holds scenes and their logic, one small supervisor binary, and the screen lock (`victi-lock`, a binary of its own). It has no rendering code and no window policy.

## Layout

```
victi-shell/
  bar/                 the bar (one process per output)
    bar.scn            the strip, the layout of the modules, keyboard stops, the tooltip
    bar.luau           the logic: requests to the shell, Enter on a stop
    modules/           one part per module (see docs/bar-modules.md)
      workspaces.scn  title.scn  clock.scn  tray.scn  battery.scn
      network.scn  volume.scn  bell.scn  capture.scn
    logic/             the modules' Luau: clock.luau (strftime, the calendar),
                       wm.luau (metator's state), tray.luau, status.luau
  notifications/       the notification server's popups and the notification centre
  launcher/            the application launcher
  lock/                the screen lock: the `victi-lock` binary (Rust) and its scene, lock.scn (see lock/README.md)
  greeter/             the login screen: `victi-greeter` and `victi-greeter-session` (Rust), greeter.scn
                       and its backdrop shader, greetd's configuration (see greeter/README.md)
  wm/                  scenes metator shows (it runs them itself, embedded)
    frame/  menu/  switcher/  overview/  hint/
  lib/                 shared pieces
    tokens.scn         radii, spacing, type sizes, icon sizes, veils, motion
    theme.scn          a part every scene includes: the theme facts and the palette made from them
    materials.scn      named materials: bar glass, card glass, frame glass,
                       float glass (menus, the switcher), veil glass (the overview)
    glass.scn          the shell's floating materials: strip (the bar), popup, note, panel
    controls.scn       plate, focus ring, button, icon button, switch, menu row, badge, separator
    icons.scn          status and control glyphs drawn with shapes
    system-icons.scn   the login screen's glyphs: power, restart, suspend, desktop, keyboard, accessibility, person
  supervisor/          the `victi-shell` binary (Rust)
    src/main.rs        arguments, wiring, the settings watchers, the main loop
    src/shell.rs       the running shell: feeds, routes, the groups matched to the plan
    src/plan.rs        which processes should run (pure)
    src/group.rs       one scaena process: restart, push feeds, say the inbox, follow requests
    src/feed.rs        feeds (lines pushed when they change) and inboxes (lines said once)
    src/say.rs         the scenes' control sockets: say, ask, follow
    src/metator.rs     metator's socket: the state, each output's share, actions
    src/control.rs     `victi-shell msg`: the supervisor's own socket
    src/facts.rs       victi.toml and shell.toml as lines for the scenes
    src/scenefile.rs   the bar's height written into a prepared copy of it
    src/exec.rs        Exec= lines and detached launches (terminal entries)
    src/policy.rs      the restart back-off
  examples/
    shell.toml         a shell.toml with every bar module shown (what victi-config's default should be)
  tests/
    check.sh           every scene passes `scaena --check`
    e2e/run.py         the shell end to end under headless limen (see Tests)
    e2e/sni_item.py    a StatusNotifierItem with a menu, for it
```

## Processes

The supervisor starts one `scaena` process per group and restarts a group that exits (0.5 s, doubling to 10 s; given up after 5 quick failures until its settings change):

| Process | Scene | Answers as | Why separate |
|---|---|---|---|
| a bar per output | `bar/bar.scn` (a prepared copy, see below) with `--screen OUTPUT` | `victi-bar-OUTPUT` | one per monitor: each its own workspaces and title; one dying leaves the others |
| notifications | `notifications/notifications.scn` | `victi-notifications` | owns the `org.freedesktop.Notifications` name |
| launcher | `launcher/launcher.scn` | `victi-launcher` | resident, so it opens at once; has no surface while closed |
| each `[components]` entry | its `scene` (relative to the scenes directory, or absolute) | `victi-NAME` | the user's own scenes, themed like the rest |
| lock | `lock/` (`victi-lock`) | — | must not share a process with anything that can crash it |

The bars are per output because metator's state is per output and a scene copied per monitor (`screens: each`) cannot match a monitor's name to a list the logic got. `screens: each` is also not available to the bar for a language reason: its popups (calendar, tray menu, tooltip) are scene-level `popup`s, which the language refuses inside the per-monitor copy that `each` makes (`a popup goes at the scene level, not inside a group or a component`), and its facts (`kb`, `kb_pos`, `cal_open`, `menu_open`, the tooltip's) would be shared by the copies, so a calendar would open on every monitor at once. With one process per output and `--screen OUTPUT` the bar's single surface is on one monitor, and `screen.width` is that monitor's own (scaena's rule: the main surface measures the monitor it has been shown on the longest, and follows its mode). The outputs come from metator; until metator has named any (no window manager, or not up within 1.5 s of start), one bar runs where the compositor puts it, with `wm.present false`. Outputs once named are kept while metator restarts, so the bars stay.

The lock is its own program, `victi-lock`, not a scaena process the supervisor runs: it holds the session lock, reads the password and talks to PAM, and draws its scene through scaena's embedding. It runs as `victi-lock --daemon` (started by the session) to lock when the seat is idle for `[lock] idle_after` and before the system sleeps (`lock_before_sleep`); a key binding runs a plain `victi-lock`, which asks that daemon to lock over its socket and locks by itself if none answers, so it never starts a second program that fights the daemon for the session lock. The scenes in `wm/` are not started here: `metator` loads them.

Every process is started with `--stall 0` (scaena's default stalls the logic for 600 ms after each decision, a demonstration that the renderer does not wait for it) and `--no-hud`.

### Surfaces that are not there

A layer surface whose `open:` is false is unmapped by scaena (a null buffer once its close has played; mapped again, with its first frame, when it opens), so a closed launcher, popup stack or centre covers nothing and takes no clicks, with no help from the scenes (limen's debug state lists it with `mapped` false; tests/e2e counts only the mapped ones, and checks that only the bar is). The launcher, the notification popups and the centre still choose a monitor: their `screens:` follows a text (`launcher.where`, `notif.where`, `centre.where`) that is set to the focused output (`out.focused`, from the supervisor) when they open or a popup arrives, and is left alone when they close, so the surface stays on the monitor it last showed on, unmapped. Popups out of the bar (calendar, tray menu, tooltip) are `xdg_popup`s, which exist only while open.

One thing follows from a surface staying created: limen arranges layer surfaces (anchors, margins, exclusive zones) in the order they were made. A bar that starts again (it crashed, or the font size changed its height) is then newer than a notification stack that has shown a popup before, and the stack is placed from the top of the output, over the bar, until it is made again. Before, a closed surface was destroyed, so the order never mattered. The fix belongs in limen (arrange every exclusive zone first, as wlroots does, or put a layer surface at the end of the order when it is mapped again); `tests/e2e/run.py` says `KNOWN ISSUE` for it until then.

## How the scenes are fed

Each process answers on its control socket (`$XDG_RUNTIME_DIR/scaena/DISPLAY/NAME.sock`, the one `scaena --say NAME` uses; DISPLAY is `$PLEAMAR_DISPLAY`, else the name of `$WAYLAND_DISPLAY` without a trailing `-wm`, so two sessions in one runtime directory keep their scenes apart; `supervisor/src/display.rs`). The supervisor writes to it directly, one connection per batch: **feeds**, sets of lines pushed whole whenever their version moves and again to every new process, and an **inbox**, lines said once (orders from `victi-shell msg`). It answers `? …` only to a line it does not understand, which the supervisor logs.

| Feed | Lines | Goes to |
|---|---|---|
| theme | `fact scheme`, `accent_r/g/b`, `font_size`, `reduced_motion`, `high_contrast`, `text font` (table below) | every scene |
| bar settings | `fact bar_edge top\|bottom`, `fact bar_h N`, `fact place.MODULE off\|left\|center\|right`, `fact order.MODULE N`, `text clock.format …`, `fact clock.show_date`, `fact notif.enabled` | bars |
| one output's share of metator | `fact wm.present true`, `text wm.state {"workspaces":[{"n":1,"active":true,"occupied":true,"urgent":false},…],"focus":{"title":…,"app_id":…} or null,"mode":"tiling"}` | that output's bar |
| the bell | `fact notif.count N`, `fact notif.dnd true\|false` (what the notifications scene says) | bars |
| the focused output | `text out.focused NAME` (metator's focused output; without metator, the name the bar's monitor has, `get screen.name`) | notifications, launcher |
| notifications settings | `fact corner top_left\|…`, `fact timeout_ms N`, `fact max_visible N` | notifications |

The bar's height: the `surface` slots take only literal numbers, so the supervisor copies `bar/` and `lib/` into `$XDG_RUNTIME_DIR/victi-shell-PID/scenes-H/` and writes the height into the two lines of bar.scn marked `// @bar-height`; the bar runs from there. The height is `[bar] height`, or more when the font is large (2.4 times the body text, so text always fits: 40 px at 11 pt, 64 px at 20 pt). A new height starts the bars again; everything else applies live.

### What the scenes ask

A scene asks through a live text the supervisor follows (`watch 0 PREFIX` on its socket, one line per change):

| Scene | Text | Request | Carried out as |
|---|---|---|---|
| bar | `shell.req` | `SEQ wm focus-workspace N` · `switch-workspace-up` · `switch-workspace-down` · `toggle-mode` | metator `action …`, after `focus-output-left/right` until that bar's output has the focus (metator's workspace actions act on the focused output) |
| bar | `shell.req` | `SEQ notifications centre` | `emit centre_toggle` to the notifications |
| launcher | `launch.req` | `SEQ term EXEC` | an entry with `Terminal=true`: `[launcher] terminal` + EXEC (desktop-entry quoting, field codes dropped), in a session of its own, with no xdg-activation token (see below) |
| notifications | `notif.count`, `notif.dnd` (facts) | — | the bell feed above |

`SEQ` makes two equal requests two changes. A bar may ask for those four actions only; anything else is refused and logged. Ordinary launcher entries are started by scaena itself (`apps.launch`), with an xdg-activation token, so the new window may take the focus.

Terminal entries are not: scaena's `apps.launch` opens them with `xdg-terminal-exec`, which picks the terminal from `xdg-terminals.list` (desktop ids) and knows nothing of `[launcher] terminal` (a command and its arguments), so routing them through it would ignore the setting (and `foot` in shell.toml would no longer be the terminal that opens). They stay with the supervisor, which has no token to give. What it takes to change that is in scaena: `apps.launch` must take the terminal to use (a list of words, or an environment variable the supervisor sets for the scene) and keep passing the activation token; the launcher then asks the scene for every entry and `launch.req` goes away.

### `victi-shell msg`

`$XDG_RUNTIME_DIR/victi-shell-DISPLAY.sock` (DISPLAY as for the scenes' sockets; or `$VICTI_SHELL_SOCKET`), one line each way, so `victi-shell msg` reaches the supervisor of its own session:

| Order | Does |
|---|---|
| `launcher toggle` · `open` · `close` | the launcher (a key binding, below) |
| `bar focus` | the keyboard to the bar of the focused output |
| `bar capture on\|off` | the capture indicator |
| `notifications dnd [on\|off\|toggle]` · `centre` · `clear` | do not disturb, the centre, dismiss all |
| `NAME EVENT [NUMBER]` | `emit EVENT [NUMBER]` to that group (`bar`, `notifications`, `launcher`, a component) |
| `status` | the groups and their pids |

A key for the launcher, in metator.toml:

```toml
[[bindings]]
chord = "Super+D"            # any chord metator.toml does not use already
action = "spawn"
command = ["victi-shell", "msg", "launcher", "toggle"]
```

and `command = ["victi-shell", "msg", "bar", "focus"]` for the bar from the keyboard.

## Shared pieces

- `lib/tokens.scn` is the single place for sizes and motion. Scenes do not hard-code them.
- `lib/materials.scn` and `lib/glass.scn` name the materials. A scene asks for a name; on limen the compositor draws the glass (`limen_materials_v1`), scaena the border and the shadow. Over bright windows a glass must be mostly its own colour for small text to read (limen mixes in linear light): the popup, note and panel glass tint 93 to 96 %; the bar's strip tints 46 % dark, 74 % light (a light glass over a dark desktop needs more of itself to stay light). High contrast makes every one an opaque plate with a full-strength border.
- `lib/theme.scn` declares the theme facts and the palette: `fg`, `fg_2`, `fg_3` (text), `edge`/`edge_line` (hairlines), `on_accent`, `tone_danger`/`tone_warning`/`tone_success`, `contrast_on` (high contrast from the settings **or** limen's `contrast.high`, with the text colour chosen for limen's fill `contrast.fill.*`), `solid_plate`, `ui` (the font size's scale for non-text sizes), `size_caption`/`size_heading`. The names avoid the ones the window manager's scenes use, since they include the same part.
- `lib/controls.scn`: the one way state is shown everywhere — a veil of the text colour for hover and press, of the accent for a selection (an outline in high contrast), a 2 px accent ring outside the item for keyboard focus (the text colour in high contrast).
- `lib/icons.scn`: status and control glyphs (speaker, Wi-Fi, wired, offline, battery, bell, search, close, chevron, the two window manager modes, record) drawn with paths, arcs and boxes on a 16-unit grid, in any colour, at any size. Application icons come from the icon theme (`image … = icon`, or an `image` field of a model).
- Theme values come from `victi-config` and reach scenes as facts set by the supervisor, so a change applies without a restart.

### How the theme reaches a scene

| Line | Scene declaration |
|---|---|
| `fact scheme dark` or `light` | `fact scheme: dark \| light` |
| `fact accent_r 0.3569` (and `_g`, `_b`) | numbers 0 to 1, read with `rgb(accent_r, accent_g, accent_b)` |
| `fact font_size 11` | a number, in points |
| `fact reduced_motion true` | a bool |
| `fact high_contrast false` | a bool |
| `text font Inter` | a live text, used as `family: font` |

Facts hold numbers, bools and enums only, never text or colours, which is why the accent travels as three channels and the font as a live text. A scene that is not up yet refuses the connection, so the supervisor retries every 250 ms until it is.

## The window manager's scenes

`metator` links scaena as a library and shows these scenes on its own surfaces (metator's `docs/architecture.md`, "Drawing"). They follow one division of work: metator decides every length and every state and sets them as facts; the scene draws them and, for the frame, catches the pointer.

The sizes metator needs before it can draw (they make a window's box, the size of a surface, where a live thumbnail goes, where a row is for the pointer) are the scenes' own: each scene says them as `let`s near its top, and metator reads them with scaena's `Scene::let_value` when it starts, before any instance, then sends them back as the facts the scene draws with. `let_value` works them out with the facts as the scene starts them, so they are the sizes at the default font size (11 pt); metator multiplies the ones that follow the text by `ui` (font size / 11), as the scenes do. A scene that does not say a size gets metator's own default (the values below).

| Scene | `let`s metator reads | Follow the font |
|---|---|---|
| `wm/frame/frame.scn` | `frame_border_width` 2, `frame_tiled_border_width` 2, `frame_reach` 8, `frame_radius` 12, `frame_button_inset` 4, `frame_button_gap` 4 | no (the title bar does: metator's `title_height`, grown so the title fits) |
| `wm/menu/menu.scn` | `menu_width` 228, `menu_row` 32, `menu_pad` 6 | yes |
| `wm/switcher/switcher.scn` | `sw_width` 520, `sw_row` 76, `sw_pad` 8, `sw_thumb_w` 96, `sw_thumb_h` 60, `sw_thumb_x` 8, `sw_thumb_radius` 4 | yes |
| `wm/overview/overview.scn` | `ov_margin` 32, `ov_gap` 24, `ov_label` 44, `ov_strip` 60, `ov_pill_w` 48, `ov_pill_h` 36 | the label, the strip and the pills |

| Scene | On | What it draws | What it says back |
|---|---|---|---|
| `wm/frame/frame.scn` | each framed window's decoration, below it (and, as the focus ring alone, round a tiled window that draws its own decorations) | the glass frame round the window: a title bar with the title and minimize, maximize and close buttons (`full`), a thin focus border (`border`, tiled windows), or nothing (`none`, maximized and fullscreen); the outline in the warning colour while the window asks for attention (`frame.urgent`), and a flash when it rings the bell (the `bell` event metator fires); the windows of a tabbed column as tabs in the title bar, in place of the title (`frame.tabs`, `frame.tab_sel`, `frame.tab.N`), the shown one a lit pill | `wm_close`, `wm_maximize` (the button, or a second press on the title bar within 400 ms), `wm_minimize`, `wm_move` (a press on the title bar), `wm_resize(edges)` (a press on an edge or corner), `wm_menu` (a right click on the title bar), `wm_tab(N)` (a press on tab N) |
| `wm/menu/menu.scn` | a shell surface the size of the menu | the window menu: rows, the selected one ringed in the accent, Close in red after a line | nothing: metator hit-tests it and reads its keys |
| `wm/switcher/switcher.scn` | a shell surface the size of the card | the windows of the workspace: a tile behind each live miniature (metator places a view of the window there, fitted with its proportions), the app's icon (`sw.N.icon`: an icon name or a file, `sw.N.has_icon`) or its letter on a plate, two lines (title, app id, ellipsized), a dot for one asking for attention, the selection gliding between rows | nothing |
| `wm/overview/overview.scn` | two output-sized shell surfaces: `ov.layer backdrop` below every window, `overlay` above them (the bar is hidden while it is open; notifications stay above) | the frosted, darkened desktop; each scaled live window's app icon on its bottom edge (or its letter), its label, the selection ring (the warning colour round one asking for attention), the workspace strip with a workspace's name (`ws.K.name`) in its pill when it has one and the workspace a dragged window is over lit (`ws.drop`), and what was typed to filter the windows in a pill (`ov.filter`) | nothing |
| `wm/hint/hint.scn` | an output-sized shell surface below a dragged window | a glass bar where the tiled window will land, or a whole zone (the place a list layout gives it, or the half, quarter or whole of the output a free window snaps to), lighter so what is under it shows (`hint.area`), sprung there | nothing |

The frame's zones are metator's hit zones (`src/chrome/geometry.rs`, `hit`) written out: the edges reach 8 px past the visible frame (`frame.reach`), corners are an L of both edges, the top 3 px of the title bar resize, buttons win over the title bar. Its look: the glass of the whole outer box (a translucent window has glass behind it too) with a soft shadow inside the reach, rounded 12 px outside and concentric with the window's clip (10 px), an accent outline on the focused window and a faint one on the others (the outline lies inside the outer box: a stroke is centred on its shape's edge, so the shape is inset by half the stroke; nothing is drawn past the box, and the line meets the window's content without a gap), the title centred between the buttons, quieter on an unfocused window; buttons show a background on hover and act on release over them, close turning red. High contrast makes the glass opaque, the outline and the text full strength; reduced motion turns every spring into a cut; the title bar grows with the font size (metator computes its height). The tabs of a tabbed column share the title's span in equal parts (at most 8), the shown one a lit pill (stronger in high contrast); their zones are declared after the title bar's, so a press on a tab picks it and a drag on the bar between them still moves the window.

## Rules every scene follows

- Every action is reachable from the keyboard, and the focused element is visible.
- With reduced motion on, springs settle at once.
- Elements that act carry a role and a label.
- Text uses the font size from settings as its base.

## The lock

`victi-lock` (`lock/`, see `lock/README.md`) is a Rust program, not a scene with logic: it owns the `ext-session-lock-v1` lock, a lock surface and a glass card subsurface per monitor, the keyboard (xkbcommon), the password (one locked, wiped buffer) and PAM (on a thread of its own, through the C interface), and shows `lock/lock.scn` with `pleamar::embed`. The scene only draws what it is told as facts: the phase (`entry`, `checking`, `failed`, `waiting`), how many dots, the message, Caps Lock, the layout, the clock and the date, each monitor's size and where its card goes. Typing never reaches the scene, so no part of the password is in the scene's state, its logic or what `--say` can read.

The card's size at the default font size is the scene's (`let card_w`, `let card_h`), which the program reads with `Scene::let_value` and scales by the font size and the monitor; no number of it is written in Rust. For assistive technology the field is a labelled region of the scene (`Password`, `agent: no`) and nothing more: there is no `input`, no value and no count in the scene (the lock is not bridged today, being embedded, but the scene is written as if it were). The program can be told to lock by a plain `victi-lock` (the daemon listens on a socket), and locks before the system sleeps (a logind delay inhibitor), see lock/README.md.

The scene follows the shared rules: keyboard only (type, Enter, Backspace, Escape), the field always has the focus and shows its ring, reduced motion changes the error ring at once, high contrast gives a black or white backdrop, an opaque card and full-strength text, and every size follows the font size (the card grows with it). The backdrop is the lock's own (limen shows nothing of the session while locked); the card's glass (`CardGlass`) is drawn by limen over it.

Its tests run against a headless `limen`, never against a live session, because a lock that dies leaves the session locked on purpose: `lock/tests/e2e.rs` locks a session, types through limen's debug socket and checks the screen; limen's own `tests/lock` checks the compositor's side frame by frame.

## The login screen

The login screen is a greeter for greetd (`greeter/`, see `greeter/README.md`), the later step the design names after a session file for an existing display manager. greetd (root) does all of PAM and starts sessions; its greeter, `victi-greeter-session`, runs as the `greeter` user in a logind session of class `greeter`: it starts limen on DRM with nothing else (no metator, no shell, `limen.toml` from `/etc/victi` or the keyboard layouts of systemd-localed), then `victi-greeter` as limen's only client, and ends limen when the greeter is done.

victi-greeter is built like the lock: a Rust program that owns the keyboard (xkbcommon) and every answer typed, and draws `greeter/greeter.scn` with `pleamar::embed`. limen has no single-client mode, so the greeter makes, on every monitor, a full-screen layer surface on the overlay layer (anchored to every edge, exclusive zone -1, keyboard `exclusive`: limen gives such a surface the keyboard with or without a window manager), with two subsurfaces: the card (glass over the backdrop, as the lock's) and above it the chrome, as big as the monitor (clock, the bar, its menus, which so open over the card when they meet it). The scene's plane holds monitor k's backdrop at (k·32768, 0), its chrome at +8192 and its card at +16384; only the monitor with the form (the first, or the pointer's) draws card and chrome. The backdrop is a scene shader (`greeter/backdrop.wgsl`): a quiet gradient with soft lights of the accent, still (it does not read the time), black or white in high contrast.

The conversation with greetd (greetd-ipc(7), length-prefixed JSON on `$GREETD_SOCK`) runs on a thread of its own; every message PAM sends is handled (secret and open questions, info and error messages acknowledged at once), a failed conversation is cancelled before the next, and a wrong answer backs off as the lock's does. The answer is written to greetd's socket straight from the locked buffer, in small wiped pieces; the scene only ever gets a count of dots for it. When greetd accepts `start_session` (the entry's `Exec`, quoted for greetd's `sh -c`, with `XDG_SESSION_TYPE`, `XDG_CURRENT_DESKTOP`, `XDG_SESSION_DESKTOP`, `DESKTOP_SESSION`), the greeter keeps its last frame and the wrapper stops limen first, so the login screen stays until the monitors are let go of.

The theme comes from the system's `victi.toml` through the supervisor's `facts.rs` (compiled in), with the greeter's accessibility menu (high contrast, large text, reduced motion, light) over it, remembered in `/var/lib/victi-greeter`. Its tests run against a headless limen and a fake greetd that speaks with greetd's own codec (`greeter/tests/e2e.rs`), never against greetd or a display manager.

## The bar, notifications and launcher

- **Bar.** A glass strip on the configured edge (`anchor:` follows the `bar_edge` fact, so top and bottom switch live), height as above, a hairline on the side that faces the windows. Each module is a part in `bar/modules/` drawn at an x the bar works out from every module's measured width, side and order (`side[]`, `rank[]`, `wid[]`, folds in bar.scn); a module whose data source is missing has `has[m]` false and takes no room. The title gets the room left beside the centre and ends in an ellipsis. Popups (calendar, tray menu, tooltip) open below a top bar and above a bottom one. Keyboard: `victi-shell msg bar focus` gives the bar the keyboard (`keyboard: exclusive while kb`) on **one monitor only**: the supervisor sends `kb_enter` to the bar process of the output that has the focus in metator, and, if that output has no bar (a `[bar] outputs` list that leaves it out) or metator names none, to the first bar by name (`plan::keyboard_bar`), never to all of them; each bar process has its own `kb`, so no other monitor's bar asks the compositor for the keyboard or draws a ring; every pressable thing is a stop, ordered by its x; Left/Right/Tab move a ring, Enter/Space press, Down opens a tray item's menu, Up/Down page the calendar, Escape closes what is open and then gives the keyboard back. How to add a module: docs/bar-modules.md.
- **Notifications.** scaena's server, told to keep every notification (`notifications.keep`), so the timeouts are the scene's: `[notifications] timeout_ms` per popup (critical ones stay), paused while the pointer is on a card, `max_visible` at once and the rest queued. A press is the default action, the cross dismisses, a swipe of a third of the card throws it away; buttons for up to three actions. A popup that times out stays in the centre (counted on the bell); one acted on or dismissed is gone. Do not disturb holds every popup but critical ones. The centre is a panel along the corner's side with the list, the switch and "Clear all"; it takes the keyboard while open.
- **Launcher.** On the focused output, 96 px from the top. Fuzzy matching: every typed word must be a prefix, a word start or a substring of the name (letters in order count for names only), or of the generic name, keywords, id or comment for less; entries opened before rise with how often and how lately (history.json in the scene's own folder); with nothing typed, the recent ones first. Up/Down/Tab choose, Enter opens, Escape closes; a row under the pointer is chosen, a press opens it.
- **Motion.** Critically damped springs from the tokens; the workspace indicator alone overshoots a little (`motion_lively`) and stretches with its speed. With reduced motion (the setting or `motion.reduced`) every animated value is replaced by its target (`still` in lib/theme.scn).

## Tests

- `sh tests/check.sh`: `scaena --check` on every scene, every part and library through the scenes that use them, the bar's height in step with its token and its two `@bar-height` marks.
- `cd supervisor && cargo test`: the plan, the feeds and lines, the restart policy, child handling, the socket protocols (said lines, complaints, `watch` lines), metator's state and each output's share, focus walking between outputs, `msg` parsing and its socket, Exec parsing and detached launches, the prepared bar scene.
- `tests/e2e/run.py OUTDIR [--gallery]`: limen headless, metator and victi-shell on a private runtime directory, a private `dbus-daemon`, and a private pipewire + wireplumber (every hardware monitor off) + pipewire-pulse with a null sink; driven through limen's debug socket. It checks: only the bar has a surface at rest; a click on a workspace cell switches the workspace in metator, and back; the mode switches; the clock opens and closes the calendar; the volume shows the sink's 62 % and a click mutes and unmutes it (pactl); a tray item of the test's own is activated by a click and its dbusmenu row reaches it; a notification's action button reaches `notify-send`; do not disturb keeps a popup back and the bell counts it; the launcher opens with the keyboard, filters as typed, and Enter starts a desktop entry's window; the bar takes and gives back the keyboard; a killed bar comes back with the state. `--gallery` adds pictures of the bar with the calendar and popups, the launcher and the centre in dark, light, high contrast and 16 pt. It fails if any process of the session is left. Software Vulkan by default, `VICTI_E2E_GPU=hardware` for the card.
- The window manager's scenes are drawn by metator under headless limen in metator's end-to-end test (`tests/e2e/frames.rs`).
- Lock scenarios: the compositor's side in `limen/tests/lock`, the program's in `lock/tests/e2e.rs` (including keys typed the moment the lock is confirmed).
- `cd greeter && cargo test`: greetd's protocol against greetd's own crate and recorded bytes, the greeter's state machine through every shape of PAM conversation, session entries, accounts, the remembered state, the wrapper. `VICTI_LIMEN=… cargo test --test e2e`: the login screen under headless limen and a fake greetd (a wrong and a right password, a conversation of several messages, another user, the session menu with an X session, the accessibility menu, power against a fake logind, two monitors, the whole wrapper), with pictures in each scheme.

## Where the scene language and the parts fall short

- `surface` slots (`size`, `reserve`, `margin`) take literal numbers: the bar's height is written into a prepared copy (above); the notification and launcher surfaces have fixed sizes large enough for their content at large font sizes.
- An `input`'s `size:` is read once: the launcher's field does not follow the font size.
- There is no keyboard navigation in scaena: the bar builds its own from stops and rules.
- limen ignores input regions: scaena unmaps closed layer surfaces instead (above); an open surface that is bigger than what it shows (the launcher's, the popups') still takes clicks over its transparent part.
- A fact the logic sets is not heard back by the logic's `on("fact:…")`: the logic calls its own handler.
- `watch` reports the value a text has at the end of a frame: two requests written in one frame are one change (requests come from presses, one at a time).
- Lists have no record identity: a card animates in when its record is marked `fresh` and out when marked `leaving`, rather than by its own identity.
- `role:` and `label:` reach assistive technology (AT-SPI, through scaena's AccessKit bridge) for standalone scenes: the bar, launcher, notifications and the shell's own components. Embedded scenes (the window manager's, the lock's) are not bridged. Every actionable element carries both; tests/e2e checks that every zone on a surface that is up has a role and a label.

## Open

- On-screen displays (volume, brightness) in `osd/`.
