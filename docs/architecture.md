# victi-shell architecture

## Role

This repository is the look of VictiDE. It holds scenes and their logic, one small supervisor binary, and the screen lock (`victi-lock`, a binary of its own). It has no rendering code and no window policy. What a scene cannot do in the frozen scene language and scaena's services (capture the screen, keep a clipboard history, fit a picture to an output's pixels, ask logind about inhibitors) the supervisor does, as a small Wayland and D-Bus client of its own, and tells the scenes.

## Layout

```
victi-shell/
  bar/                 the bar (one process per output)
    bar.scn            the strip, the layout of the modules, keyboard stops, the tooltip
    bar.luau           the logic: requests to the shell, Enter on a stop
    modules/           one part per module (see docs/bar-modules.md)
      workspaces.scn  title.scn  clock.scn  tray.scn  battery.scn
      network.scn  volume.scn  keyboard.scn  bell.scn  capture.scn  session.scn
    logic/             the modules' Luau: clock.luau (strftime, the calendar),
                       wm.luau (metator's state), tray.luau, status.luau
  dock/                the dock (one per output): dock.scn (the strip, the items, the menu and its
                       submenu, hiding, magnification, the keyboard), dock.luau (the items, the requests)
  notifications/       the notification server's popups and the notification centre
  launcher/            the application launcher
  wallpaper/           the wallpaper (one process per output): wallpaper.scn, its logic, mesh.wgsl (the shell's own)
  wallpapers/          the pictures VictiDE ships (victi-tide.png, the default; victi-blinds.png, victi-light.png): no scenes,
                       installed in PREFIX/share/victi/wallpapers/ beside the scenes, not with them
  osd/                 the on-screen display (volume, microphone, backlight, layout, locks)
  session/             the session menu (Settings; lock, log out, suspend, hibernate, restart, power off)
  screenshot/          the screenshot tool's overlay (region, window)
  clipboard/           the clipboard history's picker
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
    glass.scn          the shell's floating materials: strip (the bar), dock, popup, note, panel
    controls.scn       plate, focus ring, button, icon button, switch, menu row, badge, separator
    icons.scn          status and control glyphs drawn with shapes
    system-icons.scn   the login screen's glyphs: power, restart, suspend, desktop, keyboard, accessibility, person
    glyphs.scn         more glyphs: sun, microphone, keyboard, locks, power, gear, region, window, display, clipboard,
                       applications (the dock's launcher button)…
    overlay.scn        the overlays' pieces: OSD glass, the frosted scrim, tool glass, an opaque card plate,
                       key hints, a level bar
  supervisor/          the `victi-shell` binary (Rust)
    src/main.rs        arguments, wiring, the settings watchers, the main loop
    src/shell.rs       the running shell: feeds, routes, the groups matched to the plan
    src/plan.rs        which processes should run (pure)
    src/group.rs       one scaena process: restart, push feeds, say the inbox, follow requests
    src/feed.rs        feeds (lines pushed when they change) and inboxes (lines said once)
    src/say.rs         the scenes' control sockets: say, ask, follow
    src/dock.rs        the docks: programs per output, windows covering a dock, which window a press focuses,
                       [dock] pinned written into shell.toml, ~/.config/autostart, quitting a program (pid rules)
    src/metator.rs     metator's socket: the state, each output's share, the primary output, the pointer's, the keyboard's layouts
                       and their short labels, actions
    src/control.rs     `victi-shell msg`: the supervisor's own socket
    src/facts.rs       victi.toml and shell.toml as lines for the scenes
    src/scenefile.rs   the bar's height (and the dock's sizes) written into a prepared copy of it
    src/exec.rs        detached launches (a screenshot's Open, the lock, Settings)
    src/policy.rs      the restart back-off (quick failures, and exits in bursts)
    src/faults.rs      scene hosts that left over a Wayland protocol error: the scene named, counted, told
    src/wl/            the supervisor's Wayland client: the outputs (wl_output 4, xdg_output), screenshots
                       (ext-image-copy-capture-v1, turned upright), the clipboard (ext-data-control-v1,
                       wlr-data-control as a fallback)
    src/picture.rs     pictures: decode, fit to an output (cover, contain, center, tile, span), cut, PNG
    src/wallpaper.rs   what each output's wallpaper shows; pictures made at its pixels, cached
    src/screenshot.rs  freeze, pick, cut, where screenshots are saved
    src/clipboard.rs   the history: bounded, secrets left out, newest first
    src/power.rs       logind (Can…, inhibitors, actions), lock, log out
    src/notify.rs      notifications the supervisor sends (a screenshot, Settings that did not open), and their actions
  examples/
    shell.toml         a shell.toml with every bar module shown (what victi-config's default should be)
  tests/
    check.sh           every scene passes `scaena --check`
    e2e/run.py         the shell end to end under headless limen (see Tests)
    e2e/sni_item.py    a StatusNotifierItem with a menu, for it
    e2e/fake_login1.py a stand-in for logind's power side on the test's private system bus
```

## Processes

The supervisor runs the scenes in two `scaena host` processes (see "Hosts" below; a process per scene with `[shell] host = false`), and keeps every group going: a process or a host that exits is started again (0.5 s, doubling to 10 s; given up after 5 quick failures until its settings change; more than 3 exits within a minute, however long each run lasted, and the next waits at least 15 s, doubling to 2 minutes while they go on: nothing restarts in a loop), a hosted scene that fails is started again by its host. The groups:

| Process | Scene | Answers as | Why separate |
|---|---|---|---|
| a bar per output | `bar/bar.scn` (a prepared copy, see below) with `--screen OUTPUT` | `victi-bar-OUTPUT` | one per monitor: each its own workspaces and title; one dying leaves the others |
| a dock per output | `dock/dock.scn` (a prepared copy, see "The dock") with `--screen OUTPUT` | `victi-dock-OUTPUT` | one per monitor: each its own windows; one dying leaves the others |
| notifications | `notifications/notifications.scn` | `victi-notifications` | owns the `org.freedesktop.Notifications` name |
| launcher | `launcher/launcher.scn` | `victi-launcher` | resident, so it opens at once; has no surface while closed |
| a wallpaper per output | `wallpaper/wallpaper.scn` with `--screen OUTPUT` | `victi-wallpaper-OUTPUT` | each output its own picture and size; one dying leaves the others |
| on-screen display | `osd/osd.scn` | `victi-osd` | shows for a second at a time; resident, so it shows at once |
| session menu | `session/session.scn` | `victi-session-menu` | must work when anything else has failed |
| screenshot tool | `screenshot/screenshot.scn` | `victi-screenshot` | resident, so the overlay shows at once over the frozen frame |
| clipboard history | `clipboard/clipboard.scn` | `victi-clipboard` | its picker; the history itself is the supervisor's |
| each `[components]` entry | its `scene` (relative to the scenes directory, or absolute) | `victi-NAME` | the user's own scenes, themed like the rest |
| lock | `lock/` (`victi-lock`) | — | must not share a process with anything that can crash it |

The bars are per output because metator's state is per output and a scene copied per monitor (`screens: each`) cannot match a monitor's name to a list the logic got. `screens: each` is also not available to the bar for a language reason: its popups (calendar, tray menu, tooltip) are scene-level `popup`s, which the language refuses inside the per-monitor copy that `each` makes (`a popup goes at the scene level, not inside a group or a component`), and its facts (`kb`, `kb_pos`, `cal_open`, `menu_open`, the tooltip's) would be shared by the copies, so a calendar would open on every monitor at once. With one process per output and `--screen OUTPUT` the bar's single surface is on one monitor, and `screen.width` is that monitor's own (scaena's rule: the main surface measures the monitor it has been shown on the longest, and follows its mode). The outputs come from metator; until metator has named any (no window manager, or not up within 1.5 s of start), one bar runs where the compositor puts it, with `wm.present false`. Outputs once named are kept while metator restarts, so the bars stay.

The five built-in features (wallpaper, osd, session, screenshot, clipboard) run unless the table of shell.toml that is their own says `enabled = false` (`[wallpaper]`, `[osd]`, `[session]`, `[screenshot]`, `[clipboard]`; `plan::BUILTIN`). `[components]` is for scenes of one's own only; victi-config refuses those five names (and `host`) there, so a file from the days of the stop-gap, which turned a feature off or replaced its scene through `[components]`, is an error that says which table to use. What each table holds, and how the supervisor applies it, is in "The settings of the features" below.

The lock is its own program, `victi-lock`, not a scaena process the supervisor runs: it holds the session lock, reads the password and talks to PAM, and draws its scene through scaena's embedding. It runs as `victi-lock --daemon` (started by the session) to lock when the seat is idle for `[lock] idle_after` and before the system sleeps (`lock_before_sleep`); a key binding runs a plain `victi-lock`, which asks that daemon to lock over its socket and locks by itself if none answers, so it never starts a second program that fights the daemon for the session lock. The scenes in `wm/` are not started here: `metator` loads them.

### Hosts

A `scaena` process per scene cost 120–220 MB each (a Vulkan device, the driver's heap and pipelines, the fonts, an atlas, per process), and the shell now has a dozen scenes. scaena's host mode (scaena's `victi/host.md`) runs many standalone scenes in one process, each with its own state, logic, permissions, socket, surfaces and failures, sharing the connection, the device, the fonts, the atlas and the services. The supervisor (`plan::with_hosts`, `group::run_hosted`):

| Host | Scenes | Why |
|---|---|---|
| `victi-host` | the bars, the docks, the notifications, the launcher, the wallpapers, the on-screen display, the components of `[components]` | everything that is shown all the time or for a moment, and everything that takes input from other programs |
| `victi-host-private` | the session menu, the screenshot tool, the clipboard history | the scenes that act on the session (power off, log out) or hold what is sensitive (the frozen screen, what was copied), and take nothing from other programs: a native crash the main host may meet (in a driver, or decoding an icon a notification or a tray item sent, in a scene of the user's) takes neither the way out nor that data with it, and no scene of the user's shares their address space |
| (programs of their own) | the lock (`victi-lock`), the greeter | they hold the session's security: never a scene in a host |

- Each host is a group of its own (`scaena host --answer-as NAME`), run like any process (restart with back-off, give up), started before the scenes and stopped after them.
- A hosted scene is `add NAME ARGS` on its host's socket (the same arguments a process would get, quoted), not a process; its feeds, inbox and follow go to its own socket as before (the host keeps it across the scene's restarts). A thread per host reads its `list` once a minute for all its scenes and wakes them only when one's state changed; a scene reads it itself at once whenever a process of the supervisor's started (a host that came back): `running gen N` (a new N is a restart inside the host, which tells the new run every fact and text said before, so nothing is pushed again), `waiting`, `given-up` (given up, as a process would be, until its settings change), or missing (the host started again: added again, and its feeds pushed again). Stopping it is `remove NAME`; new arguments (a bar's new height) are a `remove` and an `add`.
- Between events the groups sleep: a feed that changes, an order, a stop and a child's exit (a pidfd per child, watched by a thread of its own) ring one bell they wait on, and only a push that failed is retried on a timer (250 ms). The followers and the metator client block in their reads, the main loop waits for a wake-up. An idle shell wakes the supervisor a few times a minute, its two looks (it was every 50 ms per group: a soak run; then once a minute per group). `tests/e2e/run.py OUT --idle` counts every thread's wake-ups at rest.
- `victi-shell msg status`: a hosted scene's `list` line (asked of its host then) and its host's pid (`bar:DP-1: running gen 2 up 120.4s restarts 1 scene … (in victi-host, pid 4242)`).
- A Wayland protocol error ends the host's connection and so the host, with every scene in it; scaena's host names the scene whose object it was before it leaves with 1 (`host   · the compositor ended the connection over a protocol error of scene NAME (…)`, scaena's victi/host.md). The supervisor reads each host's standard error for that line (every line said again on its own), and when the host has left after it (`faults.rs`): the log says `HOST: it left over a protocol error of scene NAME`; the count goes into `victi-shell msg status` (`host:victi-host: pid 4242 · restarted 2 times after a protocol error`, `bar:DP-1: … · broke the Wayland protocol 2 times`); and a notification says "The bar part restarted after an error" (the part's name from its kind: bar, notifications, launcher, wallpaper, on-screen display, session menu, screenshot, clipboard history, a component's name), at most once an hour per part. The host is started again with its back-off, which a scene that breaks it again and again slows down (above). Tests: `group::tests` with a stand-in host (`a_host_names_the_scene_that_broke_it_and_is_started_again`, `a_host_that_leaves_otherwise_names_nobody`, `a_host_that_keeps_breaking_is_slowed_down`), `policy::tests::exits_in_a_burst_slow_the_restarts_down`, `faults::tests`.
- Isolation lost against a process per scene (scaena's host.md): a native crash, a Wayland protocol error, a hang in shared code or a leak takes the whole host; its scenes come back together when the supervisor starts it again. Kept: a scene's render, logic or Wayland side failing, a runaway script, a scene that does not compile: that scene alone, started again alone.
- `[shell] host = false` in shell.toml: a process per scene, as before (for debugging, or to isolate everything). The environment variable `VICTI_SHELL_HOST=off` (or `on`) overrides the setting, for a test or a session being debugged (tests/e2e uses it). `[shell] private` (the scenes of the second host) is not a setting: which scene goes where is `plan::host_of`.

Measured with `tests/e2e/run.py OUT --measure` (one 1280 × 720 output, the eight scenes: a bar, the notifications, the launcher, a wallpaper, the on-screen display, the session menu, the screenshot tool, the clipboard history; resident memory summed over the scaena processes, 8 s after everything is up, then after each overlay has been shown once):

| | lavapipe, 8 processes | lavapipe, 2 hosts | RTX 4060, 8 processes | RTX 4060, 2 hosts |
|---|---|---|---|---|
| at rest | 805 MB | 313 MB | 1310 MB, 103 MiB video | 397 MB, 38 MiB video |
| after each overlay was shown | 1506 MB | 465 MB | 1777 MB, 433 MiB video | 483 MB, 166 MiB video |

Every process and hosted scene is started with `--stall 0` (scaena's default stalls the logic for 600 ms after each decision, a demonstration that the renderer does not wait for it) and `--no-hud`.

### Surfaces that are not there

A layer surface whose `open:` is false is unmapped by scaena (a null buffer once its close has played; mapped again, with its first frame, when it opens), so a closed launcher, popup stack or centre covers nothing and takes no clicks, with no help from the scenes (limen's debug state lists it with `mapped` false; tests/e2e counts only the mapped ones, and checks that only the bar is). The launcher, the notification popups and the centre still choose a monitor: their `screens:` follows a text (`launcher.where`, `notif.where`, `centre.where`) that is set when they open or a popup arrives (see "One monitor: where the person is, or the primary output") and is left alone when they close, so the surface stays on the monitor it last showed on, unmapped. Popups out of the bar (calendar, tray menu, tooltip) are `xdg_popup`s, which exist only while open.

One thing follows from a surface staying created: a bar that starts again (it crashed, or the font size changed its height) is newer than a notification stack that has shown a popup before. limen does not let that matter: it arranges the layer surfaces whose exclusive zone applies first, layer by layer and then in creation order, and the others in what is left (limen's docs/architecture.md, "Layers"), so the stack is still placed below the bar. `tests/e2e/run.py` reports where the popups land after a restart (it says, and does not fail).

## How the scenes are fed

Each process answers on its control socket (`$XDG_RUNTIME_DIR/scaena/DISPLAY/NAME.sock`, the one `scaena --say NAME` uses; DISPLAY is `$PLEAMAR_DISPLAY`, else the name of `$WAYLAND_DISPLAY` without a trailing `-wm`, so two sessions in one runtime directory keep their scenes apart; `supervisor/src/display.rs`). The supervisor writes to it directly, one connection per batch: **feeds**, sets of lines pushed whole whenever their version moves and again to every new process, and an **inbox**, lines said once (orders from `victi-shell msg`). It answers `? …` only to a line it does not understand, which the supervisor logs.

| Feed | Lines | Goes to |
|---|---|---|
| theme | `fact scheme`, `accent_r/g/b`, `font_size`, `reduced_motion`, `high_contrast`, `text font` (table below) | every scene |
| bar settings | `fact bar_edge top\|bottom`, `fact bar_h N`, `fact place.MODULE off\|left\|center\|right`, `fact order.MODULE N`, `text clock.format …`, `fact clock.show_date`, `fact notif.enabled` | bars |
| one output's share of metator | `fact wm.present true`, `text wm.state {"workspaces":[{"n":1,"active":true,"occupied":true,"urgent":false},…],"focus":{"title":…,"app_id":…} or null,"mode":"tiling"}` | that output's bar |
| the keyboard's layout (metator's `keyboard`) | `fact kbd.many true\|false` (more than one layout), `text kbd.label EN`, `text kbd.name English (US)` | bars |
| the bell | `fact notif.count N`, `fact notif.dnd true\|false` (what the notifications scene says) | bars |
| the primary output | `text out.primary NAME` (metator's primary output; from a metator that does not say it, the focused one; without metator, the name the bar's monitor has, `get screen.name`) | notifications (the popups), on-screen display |
| the output the person is on | `text out.current NAME` (metator's `outputs[].pointer`; not known, the focused output, then the primary one, then the first; without metator, the bar's monitor); said again before each order that summons something | notifications (the centre), launcher, session menu, clipboard history |
| notifications settings | `fact corner top_left\|…`, `fact timeout_ms N`, `fact max_visible N` | notifications |
| one output's wallpaper | `fact wall.kind generated\|color\|picture`, `fact wall.r/g/b`, `text wall.path PATH` (the picture made for this output), then `fact wall.told true` (last: the scene acts on it, once everything before it has arrived) | that output's wallpaper |
| logind | `fact can.suspend\|hibernate\|reboot\|poweroff\|logout`, `text session.problem`, `text session.inhibitors JSON` | session menu |
| the clipboard history | `fact clip.count N`, `text clip.list JSON` (newest first: id, kind, preview, detail, a picture's preview file, when) | clipboard |
| the power button | `fact session.button` (the session menu runs) | bars |
| `[dock]` | `fact dock.icon N`, `fact dock.mag X`, `fact dock.hide under_windows\|always\|never`, `fact dock.launcher`, `text dock.pinned ["foot",…]` | docks |
| one output's share for its dock | `fact wm.present`, `text dock.wm {"programs":[{"app_id","n","focused","minimized"},…],"mode"}`, `fact dock.covered`, `fact dock.fullscreen` (`dock.rs`, pushed only when they change: a window moving under a dock that stays covered pushes nothing) | that output's dock |

The bar's height: the `surface` slots take only literal numbers, so the supervisor copies `bar/` and `lib/` into `$XDG_RUNTIME_DIR/victi-shell-PID/scenes-H/` and writes the height into the two lines of bar.scn marked `// @bar-height`; the bar runs from there. The height is `[bar] height`, or more when the font is large (2.4 times the body text, so text always fits: 40 px at 11 pt, 64 px at 20 pt). A new height starts the bars again; everything else applies live.

### What the scenes ask

A scene asks through a live text the supervisor follows (`watch 0 PREFIX` on its socket, one line per change):

| Scene | Text | Request | Carried out as |
|---|---|---|---|
| bar | `shell.req` | `SEQ wm focus-workspace N` · `switch-workspace-up` · `switch-workspace-down` · `toggle-mode` · `switch-layout next` | metator `action …`, the workspace ones after `focus-output-left/right` until that bar's output has the focus (metator's workspace actions act on the focused output) |
| bar | `shell.req` | `SEQ notifications centre` | `text out.here OUTPUT`, `emit centre_toggle_here` to the notifications: the centre opens on that bar's output |
| notifications | `notif.count`, `notif.dnd` (facts) | — | the bell feed above |
| bar | `shell.req` | `SEQ session menu` | `text out.here OUTPUT`, `emit toggle_here` to the session menu: it opens on that bar's output |
| session menu | `session.req` | `SEQ refresh` · `SEQ check ACTION` · `SEQ do ACTION [force]` | logind's `Can…` and `ListInhibitors` into the logind feed; the inhibitors blocking ACTION as `text session.blockers` and `emit checked N`; the action (below), then `emit done` or `text session.error` and `emit failed` |
| session menu | `session.req` | `SEQ settings` | `victi-settings` started (see "Settings"), then `emit done`; or `text session.error` and `emit failed` |
| screenshot | `shot.req` | `SEQ region X Y W H` · `SEQ window ID` · `SEQ output` · `SEQ next` · `SEQ mode M` · `SEQ cancel` | the region cut from the frozen frame, the window captured alone, the frozen output; the next output's frame; saved, copied, notified |
| dock | `dock.req` | `SEQ activate APP` · `window ID` · `launch` · `launcher` · `pin ID [PLACE]` · `unpin ID` · `menu APP ID\|-` · `autostart ID on\|off` · `show APP` · `minimize APP` · `quit APP ID\|-` · `icons NAME…` | see "The dock" |
| dock | `dock.box_w`, `dock.box_h` (facts) | — | the dock's size at rest, against which windows are found to cover it |
| clipboard | `clip.req` | `SEQ pick ID` · `SEQ remove ID` · `SEQ clear` | the entry offered as the clipboard's selection again (and moved to the top), removed, everything forgotten |

`SEQ` makes two equal requests two changes. A bar may ask for those five actions only; anything else is refused and logged. Every launcher entry is started by scaena itself (`apps.launch`), with an xdg-activation token, so the new window may take the focus; one that runs in a terminal opens in `[launcher] terminal`, which the supervisor gives the launcher as `--terminal` (its words as a shell writes them; a new setting starts the launcher again). The supervisor's own `launch.req` is gone.

### `victi-shell msg`

`$XDG_RUNTIME_DIR/victi-shell-DISPLAY.sock` (DISPLAY as for the scenes' sockets; or `$VICTI_SHELL_SOCKET`), one line each way, so `victi-shell msg` reaches the supervisor of its own session:

| Order | Does |
|---|---|
| `launcher toggle` · `open` · `close` | the launcher (a key binding, below), on the output the pointer is on ("One monitor", below) |
| `launcher toggle\|open OUTPUT` | the launcher, on that output (`text out.here`, `emit toggle_here`/`open_here`) |
| `bar focus` | the keyboard to the bar of the focused output |
| `bar capture on\|off` | the capture indicator |
| `notifications dnd [on\|off\|toggle]` · `centre` · `clear` | do not disturb, the centre, dismiss all |
| `wallpaper set PATH [cover\|contain\|center\|tile] [OUTPUT]` | a picture (the client makes PATH whole) |
| `wallpaper color #RRGGBB [OUTPUT]` · `default [OUTPUT]` · `generated [OUTPUT]` · `span on\|off` · `wallpaper` | a colour, the picture VictiDE ships, the shell's own gradient, one picture across every output, what each output shows |
| `osd volume up\|down\|mute` · `osd mic mute` · `osd brightness up\|down` | change it and show it (the keys) |
| `osd layout NAME` · `osd caps on\|off` · `osd num on\|off` | show a keyboard change |
| `session [toggle\|open\|close]` | the session menu |
| `session lock` · `session logout\|suspend\|hibernate\|reboot\|poweroff` | lock now; the menu, opened on that action and asking |
| `session locked` | the lock says it locked (`victi-lock` does): the clipboard history is forgotten |
| `screenshot [region\|window\|output]` | a screenshot (`output` answers with the saved file's path) |
| `clipboard [toggle\|open\|close]` · `clipboard clear` | the history's picker; forget everything |
| `settings [PAGE]` | `victi-settings [--page PAGE]`, loose from the shell (see "Settings") |
| `dock focus` | the keyboard to the dock of the focused output (one only, as for the bar) |
| `dock pin ID [PLACE]` · `unpin ID` · `move ID PLACE` | `[dock] pinned` of shell.toml, edited (the order: move, or Settings) |
| `dock autostart ID [on\|off]` | the program started with the session, or not (without on or off: which) |
| `dock quit APP_ID [DESKTOP_ID]` | Quit, as the dock's menu does it |
| `NAME EVENT [NUMBER]` | `emit EVENT [NUMBER]` to that group (`bar`, `dock`, `notifications`, `launcher`, `osd`, `session`, `screenshot`, `clipboard`, a component) |
| `status` | the groups and their pids |

The runtime directory is used only if it is the user's alone (a folder of the user's, mode 0700, as logind makes it; `supervisor/src/rundir.rs`, which victi-lock compiles in too). Without one there is no socket of the supervisor's, none of victi-lock's, and the scenes' are not looked for: the supervisor says why and stops, rather than fall back to a name in a shared `/tmp` that another local user could have taken first. The supervisor's own folder (scene files, the freeze frames and clipboard previews) is `$XDG_RUNTIME_DIR/victi-shell-PID`, 0700, or without a runtime directory a new `/tmp/victi-shell-UID-XXXXXX` (made as new, 0700); without a home, screenshots go only to a folder named outright, and the scaled wallpapers to the supervisor's own folder.

A word with a space travels in double quotes (`victi-shell msg` quotes it; `\"` and `\\` inside), so a picture's path may have spaces.

A key for the launcher, in metator.toml:

```toml
[[bindings]]
chord = "Super+D"            # any chord metator.toml does not use already
action = "spawn"
command = ["victi-shell", "msg", "launcher", "toggle"]
```

and `command = ["victi-shell", "msg", "bar", "focus"]` for the bar from the keyboard.

## The dock

One per output (`[dock] outputs`, like the bar's), on the top layer, anchored to the bottom edge, as wide as the output and as tall as the dock can grow; no exclusive zone (`hide = "never"`: the strip's height, `reserve: N while dock.hide == never`). What it shows is drawn in the middle and only that takes the pointer: its zones are its input region (limen honours input regions), so the transparent rest of the surface, and a hidden dock, let every click through to the windows.

- **The sizes.** The surface's height, the room it reserves with `hide = "never"` and the size its icons are loaded at take plain numbers, so the supervisor runs a copy of `dock/` and `lib/` with them written into the lines marked `// @dock-height`, `// @dock-reserve` and `// @dock-icon` (`scenefile::prepare_dock`, `dock_sizes`; a new icon size or magnification starts the docks again). The icons are loaded at `icon_size × magnification` (scaena picks the theme's icon at that size times the output's scale), so a magnified icon is never an enlarged small one. The strip: the icon, 16 % of it above and below, the dots' row; 8 px over the edge.
- **The items** (dock.luau): the launcher's button (`launcher_button`; the glyph `IconApps`), the kept programs (`pinned`, in order; one not installed keeps its id as its name and the generic icon), a hairline, the running ones not kept in the order they first appeared (`dock::Seen`, the supervisor's; a program whose windows all went is forgotten and comes back last). A running program is the windows of one app id on this output (`dock::programs`); the logic matches an app id to a desktop entry of scaena's `apps` by the entry's id, its `StartupWMClass` or the id's last part, regardless of case, so a pinned `org.mozilla.firefox` and windows of `firefox` are one item. A pinned program running only on another output shows as not running here. An entry whose icon the themes do not have (`dock::icon_found`, asked as `icons NAME…`, said as `text dock.noicons` and `emit icons_checked`) and a program without an entry get the generic icon (`IconWindow` on a plate). Dots: one per window on this output, up to four, centred under the icon, growing a little with it, in the accent for the focused program.
- **Presses.** Not running: started with scaena's `apps.launch` (the launcher's path: the entry's `Exec`, in `[launcher] terminal` if it runs in one, an xdg-activation token), after the supervisor gave this output the focus (`launch` → metator `focus-output OUTPUT`), so the window opens on this output's shown workspace (metator puts new windows on the focused output; its activation policy focuses them). Running: `activate APP` → the window of it used last on this output (the supervisor keeps metator's focus history, `Seen::mru`), its workspace shown (metator `focus-window ID`, which also brings a minimized one back); focused already with several here, the next in metator's order. Middle press: the entry's `new-window` action if it has one, else its `Exec` again. The launcher's button: `msg launcher open OUTPUT`.
- **The menu** (right press, or Up / the Menu key from the keyboard): one popup with the menu and its Options submenu side by side, the submenu to the right of the menu beside the Options row (to its left where the output ends). One popup, because scaena closes the popup that holds the grab when another opens within 1.5 s of a press (scaena's `victi/runtime.md`, "Popup grabs"): a submenu as a second popup would close its menu. A running program: a row per window here (its title; focuses it), Options ▸, Show All Windows (`show APP`: each of its windows on the shown workspace focused, the one used last last, so minimized ones come back and it ends focused; metator's overview has a typed filter but no way to be given one over IPC, so it is not used), Minimize All Windows (stacking mode only: metator `minimize-window ID` for each here), Quit. Not running: Open, Options ▸. Options: Remove from Dock (kept) or Keep in Dock (running, not kept; dimmed without a desktop entry), Open at Login (dimmed without one). The submenu opens when the pointer has rested 150 ms on Options (or a press, or Right), and closes when it has rested 150 ms on another row, so the pointer can cross other rows on its way into it. Keyboard: Up, Down, Right into Options, Left or Escape out of it, Enter, Escape. Rows are `item`s of a `list` named "Menu of NAME" (and "Options"): scaena has no menu roles for assistive technology (its roles: button, toggle, slider, tab, link, item, list, region).
- **Kept programs** are `[dock] pinned` of shell.toml: Keep in Dock, Remove from Dock and `msg dock pin|unpin|move` edit the file with `toml_edit` as victi-settings does (`dock::with_pinned`: the comments, the key order and every other table stay; without a file, the commented default file is the start; the result is validated with victi-config before it is written, beside the file and renamed over it); the watcher brings the change back like any edit. Reordering is done in Settings (or `msg dock move`): dragging an item along the dock is not done, as scaena's `drag` would fight the magnification's moving targets.
- **Open at Login** (`dock::set_autostart`): on writes a copy of the program's desktop entry to `~/.config/autostart/ID.desktop` (`Hidden` and `X-GNOME-Autostart-enabled` taken out); off removes it, and where a system entry (`/etc/xdg/autostart`) would still start it, writes one with `Hidden=true` over it; on again removes that. The state read is the user's entry if there is one, else the system's. The session honours these (victi-session's `xdg-desktop-autostart.target`).
- **Quit** (`Shell::quit_program`): what each window's client is (metator's `windows[].pid`, limen's peer credentials: the host's pid even for a sandboxed client, which limen leaves out when the connection is a sandbox's proxy) and the program's tray items (the StatusNotifierWatcher's items, each bus name's pid, and their `Id`: an item is the program's by pid, or by `Id` against its app id or desktop id) are recorded with each process's start time and owner; every window of the app id is asked to close, on every output and workspace (`close-window ID`: xdg close, so it may ask to save); the supervisor waits up to 5 s for them to go. If one is still open, it stops there: nothing is signalled (a program asking whether to save is never ended). Once they have gone, each recorded process still the same (same start time and owner, `dock::still_same`) gets SIGTERM (never SIGKILL) if `dock::may_signal` allows: not pid 1, not another user's, not the supervisor, its ancestors (the session) or its descendants (the scene hosts), not the bridge X11 windows report (`xwayland-satellite`: X11 programs' windows are only closed, as `_NET_WM_PID` is not known here), nor a sandbox's own processes (`bwrap`, `xdg-dbus-proxy`). A tray item's own Quit entry is not used: dbusmenu has no standard mark for it, and matching labels is guesswork.
- **Hiding.** `under-windows`: up while no window on this output's shown workspace overlaps the strip at rest and none is full screen (`dock::covered`, with the size the dock reports, `dock.box_w`/`dock.box_h`, against the output's usable area); `always`: only when summoned; `never`: always (full screen still hides it). Hidden, the strip slides below the edge on `motion_base` (a cut with reduced motion) and a 2 px strip along the bottom edge under it catches the pointer: held there 120 ms, it comes up; 400 ms after the pointer has left both, it goes. It stays while its menu is open or it has the keyboard, and goes when the menu closes with the pointer elsewhere. The overview covers it (an overlay surface over the top layer). Locked, limen shows only the lock.
- **Magnification** (in the scene, no logic): each item's scale is `1 + (magnification − 1) × e × f(d)`, `d` the pointer's distance from the item's middle at rest in item slots, `f` a raised cosine reaching 0 at 2.5 slots, `e` the engagement (0 to 1 over 120 ms as the pointer comes onto the dock or leaves it); the pointer's x is `cursor.x`, which scaena updates on every motion over the surface, so the sizes follow the pointer directly. Each item and the gap after it grow together, the icons from the strip's bottom up out of the glass (the strip keeps its height: a glass that grew under one icon would be a capsule's bump), the strip widens to hold them and stays centred. Measured on lavapipe, a sweep of 610 pointer moves in 5.5 s: frame time median 16.7 ms, p95 20.9, p99 35.4 (2.2 % late, waiting on the software renderer), rules and springs 0.24 ms and composing 0.15 ms a frame, the dock's process 38 % of a core; on the RTX 4060 the same sweep is 60 frames a second with none late (median 16.7 ms, p99 17.1, worst 18.2; painting 0.26 ms), 6 % of a core. At rest (pointer elsewhere, nothing moving) the dock's own threads do not wake (measured as a process of its own, `VICTI_SHELL_HOST=off`: lavapipe 0, the NVIDIA driver's own thread 4 a second); `tests/e2e/run.py OUT --idle` with the dock: the shell 4.7 and 5.0 wake-ups a second without the driver's threads, the dock's group thread 0.1 (its look once a minute, as every group).
- **A narrow output**: the icons shrink so all fit, down to 24 px; past that the last items are left out (40 running programs and 4 kept ones on a 1280 px output: 43 of its 46 items shown at 24 px).
- **Without metator**: the kept programs and the launcher's button (`wm.present false`); with it back, the running ones again. A restarted supervisor or host starts the docks again with their feeds.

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

## The wallpaper

One process per output, on layer-shell's background level, `reserve: -1` so it lies under the bar's exclusive zone too (the bar is glass, and glass needs something behind it). Without metator to name the outputs, one where the compositor puts it, showing the first output's choice.

- **What it shows.** By default (`mode = "default"`, what a shell.toml that does not say `mode` gets) the picture VictiDE ships, `victi-tide.png`, with the fit of `[wallpaper]` (cover unless it says otherwise). The three pictures that come with the shell (`wallpapers/` of this repository: `victi-tide.png`, `victi-blinds.png`, `victi-light.png`, VictiDE's own, 3840 × 2160) are installed in `PREFIX/share/victi/wallpapers/`, beside the scenes; the supervisor looks for the default one beside its scenes directory, in it (a checkout used as `--scenes`, as the e2e test does), beside its own program and in `/usr/share/victi/wallpapers` (`wallpaper::picture_dirs`), and no path to it is written in any file. Not found (a checkout without it, a stripped install), the default is the shell's own gradient, and the log says so once. Blinds and Light are pictures like any other (`mode = "picture"` with their path, which victi-settings writes). The shell's own: `wallpaper/mesh.wgsl`, a scene shader that paints four soft lights in the accent's family (the accent, a neighbour either side of it on the hue wheel, a quiet one further round, never so far that it turns muddy) over a deep ground (dark) or a pale one (light), mixed in Oklab with half a level of noise so 8 bits do not band. It reads no time, so it is painted once; the scheme glides on a slow spring (a cut with reduced motion); high contrast flattens it to black or white. A plain colour. Or a picture, with a fit: `cover` (the whole output, the picture cut to its shape), `contain` (the whole picture, round it the picture's own mean colour, darkened), `center` and `tile` (the picture's own pixels). One choice for every output or one per output; `span` lays one picture over the rectangle of all outputs and gives each its part.
- **A picture is fitted by the supervisor**, never by the scene (`src/wallpaper.rs`, `src/picture.rs`): decoded once, fitted to the output's size *in pixels as it is seen* (its mode, turned by its transform; at 1.25 a 2560 × 1600 output turned 90 gets a 1600 × 2560 picture), written to `$XDG_CACHE_HOME/victi-shell/wallpaper/FILE-HASH-WxH.png` (FILE is a hash of the file's path, size and time; HASH of the fit, the background, the size and the span), and the scene draws that file over its surface with `fit: fill`. Made smaller (the usual case), each pixel is the mean of the area of the file it stands for, read from the decoded picture a row at a time (`Image::scaled_part`): no cut-out copy and none of the float buffer `image::imageops::resize` keeps (66 MB for a 3840 × 2160 picture made 1080 rows high); the decoded file is let go as soon as every output has its copy. So the scene holds a picture the size of its output, whatever the file's size, and draws it pixel for pixel at any scale; scaena's large-picture path (a texture of its own, never enlarged) keeps it sharp. The work runs on a thread; until it is done the scene keeps what it shows. The cache is the next login's: a copy found there is shown without decoding the file. When a choice has been applied with the outputs known, the copies of files that no output shows any more leave it (those of a file still shown stay at every size, for an output that comes back); before the outputs are known nothing is removed (until this was so, the first round at every start, with no outputs yet, emptied the cache, and every login decoded the picture again).
- **What the scene is told** ends with `fact wall.told true`, and the logic looks at what it was told only then. Facts reach a scene's logic through its render thread, texts straight away; the logic used to look 30 ms after the first line came, and while the render was in a slow frame (lavapipe, a busy machine) it could see the new path with the old kind, or at the start the scene's own defaults as if they had been said. Said last, the fact arrives after every line of its batch.
- **Changes cross-fade** (`wallpaper.luau`): two slots; the new choice goes into the one underneath (drawn, so its picture loads), after 350 ms the top one fades out over 700 ms, then the slots swap. Changes during a fade wait; only the last is shown. With reduced motion it is a cut. On start the scene is a plain colour (`wall.r/g/b`'s defaults, `#1e2127`) until the supervisor says what to show, never the gradient: the first plain choice is put on at once, a picture fades in over the colour once it has had its moment to load. A gradient first and the picture over it a second later would be a flash of another background; a dark plain colour that the picture fades in over reads as the picture appearing, not replacing something.
- **Settings.** `[wallpaper]` of shell.toml is the base (read through victi-config, live; below). A choice made at run time with `victi-shell msg wallpaper …` goes over it and is kept in `$XDG_STATE_HOME/victi-shell/wallpaper.json` together with the `[wallpaper]` it was made over. Precedence: the run-time choice wins while that `[wallpaper]` is unchanged, also over a restart; when `[wallpaper]` is edited the choice is let go (the file was changed on purpose, and what it says is wanted now; a line in the supervisor's log says so), and `victi-shell msg wallpaper reset` lets it go on demand. An order starts from what shell.toml says (its span and per-output choices stay), so `msg wallpaper color #123456 DP-1` changes one output only. `msg wallpaper` with no words says where what is shown comes from. A state file from before shell.toml had the section (it has no `base`) is kept, and takes the `[wallpaper]` it meets first. A picture that is missing or cannot be decoded is reported in the log when it is to be shown, and the scene keeps what it shows; it is never an error of the settings.

## The on-screen display

A card (`OsdGlass`, a rounded rectangle, not a capsule) 40 px above the bottom of the primary output, on the overlay level, no keyboard, unmapped when gone. A glyph on a plate (the accent while on; a quiet veil while muted or off), the name and value over a level bar (volume, microphone, backlight), or the name and the new state in larger type (layout, Caps Lock, Num Lock). It rises and fades in on a spring, stays 1.6 s after the last change (`hold_ms`), and fades out; a cut with reduced motion.

- **What shows it.** scaena's `audio` and `brightness` services, so a change made anywhere shows (the first report is not a change); and `victi-shell msg osd …` (the keys): the volume moves in steps of 5 %, held to 0–100 % and to whole steps (62 → 65), unmuting on the way up; it shows even when nothing moves (at 100 %). The microphone is the default source (monitors are not inputs). The backlight shows only where `brightness.present` is true (scaena sets it with `brightnessctl`).
- **The keyboard's layout.** No service of scaena's, and no client but the focused one, says the layout. metator does (limen tells it, `limen_seat_v1`): `keyboard` in its state and a `keyboard` event (`layouts`, the active `layout`, its `name`; metator's docs/ipc.md). The supervisor (`metator.rs`, `Keyboard`; `shell.rs`, `keyboard_changed`) tells the display `text osd.layout NAME` and `emit show_layout` when another layout is active than metator said before, whoever switched it (the bar, the keymap's own keys); a layout added to the keymap, and metator's first word, are not a switch. The bars show it too (see "The bar, notifications and launcher").
- **Caps Lock and Num Lock** are not in metator's protocol (limen does not tell a window manager the locks), so nothing shows them by itself: `victi-shell msg osd caps|num on|off` does, for a key binding or a script that knows. `msg osd layout NAME` shows a layout by hand.

## The session menu

The output the pointer is on (or, opened from a bar's power button, that bar's output; "One monitor" above), covered on the overlay level (over the bar, `reserve: -1`) by a frosted scrim (`ScrimGlass`), the clock and the date, and a row of tiles: Settings, set apart by a line, then Lock, Log out, Suspend, Hibernate, Restart, Power off (narrower where a large font would not fit them on the monitor). It takes the keyboard while open (Left, Right, Tab choose; Enter or Space acts; Escape goes back, then closes); the chosen tile has the accent's veil and, once the keyboard moved, the focus ring; hover chooses too. What logind does not allow is dimmed and skipped; Hibernate is left out where logind says it cannot be done; Log out is dimmed without a session launcher. Lock is chosen when it opens.

- **Asking.** Lock and Suspend act at once. Log out, Restart and Power off ask on a card (the tiles fade out under it, so nothing shows through its glass): "The computer restarts in 9 s.", a ring round the glyph running down, "Cancel" and "Restart now"; Enter acts now, Escape cancels, and at zero it acts. Before Suspend, Hibernate, Restart and Power off the supervisor asks logind for the inhibitors; a `block` one for that action (`sleep` or `shutdown`) puts a card up: "A program is holding back the restart", who and why ("Firefox — Playing video"), "Cancel" (chosen) and "Restart anyway" (then the countdown, and the action is asked for with `force`). The supervisor checks again when acting.
- **Doing.** logind's `Suspend`, `Hibernate`, `Reboot`, `PowerOff` with `interactive` true (polkit may ask; a refusal comes back on the card as "That did not work" and logind's words). Suspend and hibernate forget the clipboard history first. Lock runs `[session] lock_command` (`victi-lock` by default, which asks the session's lock daemon). Log out ends the VictiDE session the way victi-session ends it (its `docs/session.md`, "Ending"): SIGTERM to the session launcher, which stops every part in order. The launcher is `VICTI_SESSION_PID` (victi-session sets it to the launcher's own pid for every part, so it also works when the supervisor is not the launcher's direct child), else this shell's parent if its name is `victi-session`; without one, Log out is dimmed and asking for it says why. Never `TerminateSession`: under a nested or test session that would end the session it runs in.
- **Opened** from the bar's power button (module 9, stop 23: always last on the right while the menu runs), `victi-shell msg session`, and `victi-shell msg session reboot` (any action: the menu opens on it and asks; `session lock` locks at once).
- **Settings** (the first tile) asks the supervisor to start `victi-settings` (`SEQ settings`, see "Settings" below) and closes; if it cannot be started the card says why ("victi-settings is not installed …"), as it does for an action that failed.

## One monitor: where the person is, or the primary output

What is shown on one monitor only goes to one of three places, by who asked for it:

- **What a person summons opens where they are**: the launcher, the session menu, the clipboard history, the notification centre opened by a key or `msg`, and the screenshot tool (the output whose frozen picture it shows first; `screenshot output`, a capture with nothing shown, still takes the output with the focus). Where they are is the output the **pointer** is on, metator's `outputs[].pointer`; if metator does not say it (it has not heard where the pointer is yet, or is from before `pointer`), the output with the keyboard focus (`outputs[].focused`); then the primary output; then the first. The supervisor tells those scenes `text out.current NAME` as it changes, and says it again just before each order that summons one (`launcher toggle|open`, `session [toggle|open]` and its actions, `clipboard [toggle|open]`, `notifications centre`; `screenshot region|window` takes it the same way), from a `state` asked of metator then (at most 300 ms; else what the subscription said). That is what makes a key right: limen sends the pointer's position with every update it starts, and the press of a key binding starts one, so metator knows where the pointer was when the key went down before it starts `victi-shell msg …`, and publishes it as that update ends, long before the program it started has connected. From a script, `outputs[].pointer` is where the pointer was at the last update limen started (a key binding, a click on a window, a window that came or went); a move alone starts none, unless `[focus] follows_mouse` is on. With the pointer on monitor B and the keyboard focus in a window on monitor A, Super+D opens the launcher on B, and it takes the keyboard there.
- **What appears by itself stays on the primary output**, metator's `outputs[].primary` (limen.toml's `[[output]] primary = true`, else the output at the layout's origin): the notification popups and the on-screen display. The supervisor tells them `text out.primary NAME` (a metator from before `primary` says none: the focused output; without metator, the bar's monitor); a change of the primary output applies to what shows next (popups already shown follow it).
- **What a person opens from a place opens there**: a bar's power button opens the session menu on that bar's output, its bell the centre (`text out.here NAME` and the event's `_here` form, `toggle_here`, `centre_toggle_here`); `victi-shell msg launcher toggle|open OUTPUT` opens the launcher on a named output, wherever the pointer is.

Each chooses its monitor as it opens (`*.where`, set only then, so a surface that closes fades out where it was). With one monitor all three are the same. The bars stay on every output, as `[bar] outputs` says. shell.toml has no setting for this, and none was added: victi-config's `[bar] outputs` is the only one about outputs.

Why not leave it to the compositor: a layer surface asked for with no output is put by the compositor on one of its choosing (sway, Hyprland and niri choose the one under the pointer; limen the primary one). scaena always names an output for a layer surface (`screens:` is a list of names, or a text of them; empty is none at all, not "the compositor's choice"), and a closed overlay keeps its surface, unmapped, on the monitor it last showed on, so the choice has to be made as it opens. The shell makes it, from metator.

## Settings

`victi-shell msg settings [PAGE]` and the session menu's Settings tile start `victi-settings` (with `--page PAGE`), loose from the shell (`exec::spawn_watched`: a session of its own; its error output goes to the shell's log). A window already open shows that page instead (victi-settings hands over itself), so the order is safe to repeat. The launcher has Settings through victi-settings's own desktop entry. When `victi-settings` is not on the session's `PATH`, `msg settings` fails with "victi-settings is not installed (not found on PATH)" on its standard error, the supervisor logs it and sends a notification ("Settings could not be opened"), and the session menu's card says it; when it stops at once with an error (a page it does not know), a notification says so and the log has its words. The shell goes on in every case. No activation token is passed on: metator gives a new window the focus anyway.

## Screenshots

`victi-shell msg screenshot [region|window|output]` (region by default).

- **Capture** (`src/wl/capture.rs`): a connection made for the occasion; every output through `ext-output-image-capture-source-manager-v1` and `ext-image-copy-capture-v1` into shared memory (`XRGB8888`, else `ARGB8888`), all at once; a window through `ext-foreign-toplevel-image-capture-source-manager-v1` by its `ext-foreign-toplevel-list-v1` identifier, alone, as its client drew it (no frame of the window manager's, glass over the empty desktop, limen's `docs/capture.md`). A frame comes in the output's buffer orientation; it is turned upright by the inverse of the output's transform (`src/wl/upright.rs`; checked on all eight in tests/e2e). The cursor is not painted in.
- **Freeze.** For a region or a window every output is captured the moment the order comes; the focused output's frame is written to `$XDG_RUNTIME_DIR/victi-shell-PID/screenshot/freeze-OUTPUT.png` and the scene draws it under its veil, so nothing moves while picking and the region is cut from that very capture (logical pixels times the output's scale, `screenshot::cut`). The whole output is captured and saved at once, with no overlay.
- **The overlay** (`screenshot/screenshot.scn`): the frozen output; a bar at the top (Region, Window, Screen, Next display when there are several, close) and the keys at the foot, on opaque cards (`CardPlate`: glass would let the frozen frame show through, it being the scene's own). Region: drag (the rest dimmed, a line and corner marks round it, its size in pixels beside it), drag inside it to move it; from the keyboard an arrow makes one in the middle, arrows move it (Shift: by ten), Ctrl+arrows resize it; Enter takes it (with none, the whole output), Escape cancels, Tab switches to Window, Shift+Tab goes to the next output. Window: with metator's `windows` the window under the pointer lights up (its own surface, inside its frame; the one on top where they overlap) and a press takes it; without them a list of the compositor's toplevels with their apps' icons, the focused one first (Up, Down, Enter).
- **Afterwards**: saved as `Screenshot_YYYY-MM-DD_HH-MM-SS.png` (`-2`… if taken) in `$XDG_PICTURES_DIR/Screenshots`, else the pictures folder of `user-dirs.dirs`, else `~/Pictures/Screenshots`; put on the clipboard as `image/png` by the clipboard manager below (which stays alive as its source, and keeps it in the history); a notification "Screenshot saved" with the picture, `Open` (also the card's own press: `xdg-open`) and `Copy path`. A failure is a notification too.

## The clipboard history

The supervisor is a clipboard manager (`src/wl/watch.rs`, `src/clipboard.rs`) on its long-lived Wayland connection, through `ext-data-control-v1` (`zwlr_data_control_manager_v1` where only that is offered).

- **Reading.** Each new selection is read in one type, a picture if one is offered (`image/png`, `jpeg`, `webp`, `gif`), else text (`text/plain;charset=utf-8` and its kin), on a thread of its own with a limit of 16 MiB and 3 s, so a stuck owner never holds the shell. Not kept: a selection offered with `x-kde-passwordManagerHint` (KeePassXC, Bitwarden, KDE, `wl-copy --sensitive`; it is what `wl-paste --watch` reports as `CLIPBOARD_STATE=sensitive`), blank text, anything past the limit. The same content again moves to the top. 50 entries and 64 MiB at most (the oldest go first).
- **In memory only.** Nothing is written to disk but each picture's preview (480 × 240 at most) in the supervisor's runtime directory, which goes with it. Forgotten when the session locks (`victi-lock` says `session locked` to the supervisor when the compositor confirms the lock; the session menu's lock, suspend and hibernate do it themselves).
- **Offering.** A chosen entry becomes the selection again: a data-control source of the supervisor's in every type it was kept for, plus `application/x-victi-shell-clipboard`, by which its own offers are told from new ones. When the clipboard is emptied because its owner went away, the entry it held is offered again, so what was copied survives the program that copied it (a secret, never kept, is not).
- **The picker** (`clipboard/clipboard.scn`): a panel like the launcher's, where the launcher opens; type to filter (the logic keeps the query, so Delete stays free), Up and Down, Enter puts the entry back on the clipboard and closes, Delete removes it, Shift+Delete or "Clear all" forgets everything, Escape closes; rows show a picture's preview or a text glyph, the first line, the size and how long ago.

## The settings of the features

The shell reads them from `shell.toml` through victi-config (`ShellConfig`; the keys, ranges and defaults are in victi-config's docs and in `examples/shell.toml`), and a change applies without a restart. The defaults are the values the shell has without a file.

| Table | Keys | How the supervisor applies it |
|---|---|---|
| `[wallpaper]` | `enabled`, `mode` (`default`, `generated`, `picture`, `color`), `path`, `fit`, `color`, `background`, `span`, `[wallpaper.outputs.NAME]` | `wallpaper.rs`: the base of the choices, see "The wallpaper". `~` in a path is the home directory; the file is looked at when the picture is made. |
| `[osd]` | `enabled`, `timeout_ms`, `step` | `timeout_ms` is the scene's fact `hold_ms`, told to it (`facts::osd_lines`). `step` is a constant of `osd.luau` (`local STEP`): the supervisor runs the scene from a copy with it written in (`scenefile::prepare_tuned`, like the bar's height), only when it is not 5. |
| `[session]` | `enabled`, `countdown`, `lock_command`, `actions` | `countdown` is `local COUNTDOWN` of `session.luau`, written into the copy as above. `lock_command` is what Lock runs (`power::lock`). `actions` is cut from what the menu is told (`can.*`, `power::offered`): an action that is not listed is dimmed (Hibernate is not shown), and `msg session ACTION` and a tile pressed for it are refused with a word; Lock has no `can.*` in the scene, so its tile stays and refuses. |
| `[screenshot]` | `enabled`, `folder`, `file_name`, `copy`, `notify` | `shell.rs` (`shot_taken`): `screenshot::folder` (`~`, a relative name under the home directory, "" for the pictures folder) and `screenshot::file_name` (strftime in local time, a `/` it writes becomes `-`; a name that is taken gets `-2`, `-3`). `copy` false puts nothing on the clipboard; `notify` false says nothing on success (a failure is always said). |
| `[clipboard]` | `enabled`, `max_entries`, `max_bytes`, `clear_on_lock`, `keep_pictures` | `clipboard::Limits` (`History::set_limits`: what is beyond a new limit goes, oldest first). What of a new selection is read is asked of the supervisor for each one (`wl::watch::Keeps`), so `enabled = false` reads nothing and forgets what was kept, and `keep_pictures = false` reads text only and drops the pictures kept. The data-control device itself is always bound: the screenshot's copy goes through it. |
| `[shell]` | `host` | `plan::hosting`; `VICTI_SHELL_HOST` overrides it. |

Not settings, because the scenes would have to change for them: where the on-screen display sits (its surface is anchored to the bottom edge of the output, the card at the foot of it), and keeping the clipboard history on disk (it is in memory on purpose).

## Key bindings

victi-config's default `metator.toml` binds these (`spawn` with these commands; the shell's programs are on the session's `PATH`; a `[[bindings]]` list in the user's file replaces the defaults as a whole, so one who writes their own copies these in):

```toml
[[bindings]]
chord = "XF86AudioRaiseVolume"
action = "spawn"
command = ["victi-shell", "msg", "osd", "volume", "up"]

[[bindings]]
chord = "XF86AudioLowerVolume"
action = "spawn"
command = ["victi-shell", "msg", "osd", "volume", "down"]

[[bindings]]
chord = "XF86AudioMute"
action = "spawn"
command = ["victi-shell", "msg", "osd", "volume", "mute"]

[[bindings]]
chord = "XF86AudioMicMute"
action = "spawn"
command = ["victi-shell", "msg", "osd", "mic", "mute"]

[[bindings]]
chord = "XF86MonBrightnessUp"
action = "spawn"
command = ["victi-shell", "msg", "osd", "brightness", "up"]

[[bindings]]
chord = "XF86MonBrightnessDown"
action = "spawn"
command = ["victi-shell", "msg", "osd", "brightness", "down"]

[[bindings]]
chord = "Print"
action = "spawn"
command = ["victi-shell", "msg", "screenshot", "region"]

[[bindings]]
chord = "Shift+Print"
action = "spawn"
command = ["victi-shell", "msg", "screenshot", "output"]

[[bindings]]
chord = "Super+Shift+S"
action = "spawn"
command = ["victi-shell", "msg", "screenshot", "region"]

[[bindings]]
chord = "Super+Shift+W"
action = "spawn"
command = ["victi-shell", "msg", "screenshot", "window"]

[[bindings]]
chord = "Super+Escape"
action = "spawn"
command = ["victi-shell", "msg", "session"]

[[bindings]]
chord = "Super+V"
action = "spawn"
command = ["victi-shell", "msg", "clipboard"]
```

## What the overlays need from elsewhere

- **metator's IPC** (`docs/ipc.md`): `windows` is there and used (the screenshot tool picks the window under the pointer, at its `content`); `keyboard` and its event are used (the bar's layout, the on-screen display), as is `outputs[].primary`. Still missing: Caps Lock and Num Lock, which limen's window-management protocol does not carry; until it does, only `msg osd caps|num` shows them. The shell has no other place to learn them: scaena's keyboard (`Keys::caps_lock`, `num_lock`) knows them only from `wl_keyboard.modifiers`, which the compositor sends to the client that has the keyboard, and the shell's scenes do not have it while someone types elsewhere. What it takes: in limen-protocols, a `limen_seat_v1.keyboard_locks` event (Caps Lock and Num Lock as booleans, or the locked modifiers' mask), sent after `keyboard_layout` and whenever they change, as `keyboard_layout` is; in metator, `caps_lock` and `num_lock` in its `keyboard` state and event; here, the supervisor's bridge showing the display on a change, as it does for the layout.
- **victi-config**: done. `shell.toml` has the tables above (with `[shell] host`), the key names the bindings need (`Print`, `XF86AudioMicMute`, … with their xkb keysyms from `Chord::keysym()`) and the default bindings. metator needs nothing of its own for the keys: it binds `Chord::keysym()` and keeps no table.
- **victi-session**: done. It exports the launcher's pid to the parts as `VICTI_SESSION_PID` (logging out sends it SIGTERM, which stops every part in order) and keeps `victi-lock` on the parts' `PATH`.
- **limen**: the same identifier in `ext-foreign-toplevel-list-v1` as in `limen_window_v1` (and so metator's `windows[].id`): the list's are its own today, so a window picked where metator says it is is found in the list by its app id and title (and, when two windows share both, cut from the frozen screen instead of captured alone); honour `captures: hidden` (it does not; the screenshot tool does not use it anyway, as a surface with it is not told to assistive technology either); after an output is turned at run time (`output-set … transform=…`) it sometimes showed only black on that output although the wallpaper and the bar were mapped there (seen turning an output from flipped to flipped-90 under tests/e2e on lavapipe, in most runs, never on the RTX 4060; tests/e2e says `KNOWN ISSUE` with the state when it happens); limen's blur at the edge of an output-sized glass (the session menu's scrim) darkens the outermost pixels.
- **scaena**: done for popups: a tooltip never grabs, one popup of the process holds a grab, and opening a second menu closes the first (scaena `victi/runtime.md`, "Popup grabs"), so the bar's tooltips show after a press too (the keyboard layout's used to be held back until the pointer left, because its opening under a grab ended the main host with limen's "xdg_popup was not created on the topmost popup"). Still wanted: a way to know a picture has been loaded (`image … = from` loads on the workshop thread; the wallpaper waits a fixed 350 ms before fading, so a slow load shows the fade starting late); `capture.freeze` exists but the supervisor's own capture is used so that the region is cut from what is shown.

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

victi-greeter is built like the lock: a Rust program that owns the keyboard (xkbcommon) and every answer typed, and draws `greeter/greeter.scn` with `pleamar::embed`. The greeter does not use limen's single-client mode (`limen --kiosk -- COMMAND`, see greeter/README.md) yet; the wrapper starts limen on a socket of its own and the greeter is a client of it. It makes, on every monitor, a full-screen layer surface on the overlay layer (anchored to every edge, exclusive zone -1, keyboard `exclusive`: limen gives such a surface the keyboard with or without a window manager), with two subsurfaces: the card (glass over the backdrop, as the lock's) and above it the chrome, as big as the monitor (clock, the bar, its menus, which so open over the card when they meet it). The scene's plane holds monitor k's backdrop at (k·32768, 0), its chrome at +8192 and its card at +16384; only the monitor with the form (the first, or the pointer's) draws card and chrome. The backdrop is a scene shader (`greeter/backdrop.wgsl`): a quiet gradient with soft lights of the accent, still (it does not read the time), black or white in high contrast.

The conversation with greetd (greetd-ipc(7), length-prefixed JSON on `$GREETD_SOCK`) runs on a thread of its own; every message PAM sends is handled (secret and open questions, info and error messages acknowledged at once), a failed conversation is cancelled before the next, and a wrong answer backs off as the lock's does. The answer is written to greetd's socket straight from the locked buffer, in small wiped pieces; the scene only ever gets a count of dots for it. When greetd accepts `start_session` (the entry's `Exec`, quoted for greetd's `sh -c`, with `XDG_SESSION_TYPE`, `XDG_CURRENT_DESKTOP`, `XDG_SESSION_DESKTOP`, `DESKTOP_SESSION`), the greeter keeps its last frame and the wrapper stops limen first, so the login screen stays until the monitors are let go of.

The theme comes from the system's `victi.toml` through the supervisor's `facts.rs` (compiled in), with the greeter's accessibility menu (high contrast, large text, reduced motion, light) over it, remembered in `/var/lib/victi-greeter`. Its tests run against a headless limen and a fake greetd that speaks with greetd's own codec (`greeter/tests/e2e.rs`), never against greetd or a display manager.

## The bar, notifications and launcher

- **Bar.** A glass strip on the configured edge (`anchor:` follows the `bar_edge` fact, so top and bottom switch live), height as above, a hairline on the side that faces the windows. Each module is a part in `bar/modules/` drawn at an x the bar works out from every module's measured width, side and order (`side[]`, `rank[]`, `wid[]`, folds in bar.scn); a module whose data source is missing has `has[m]` false and takes no room. The title gets the room left beside the centre and ends in an ellipsis. Popups (calendar, tray menu, tooltip) open below a top bar and above a bottom one. Keyboard: `victi-shell msg bar focus` gives the bar the keyboard (`keyboard: exclusive while kb`) on **one monitor only**: the supervisor sends `kb_enter` to the bar process of the output that has the focus in metator, and, if that output has no bar (a `[bar] outputs` list that leaves it out) or metator names none, to the first bar by name (`plan::keyboard_bar`), never to all of them; each bar process has its own `kb`, so no other monitor's bar asks the compositor for the keyboard or draws a ring; every pressable thing is a stop, ordered by its x; Left/Right/Tab move a ring, Enter/Space press, Down opens a tray item's menu, Up/Down page the calendar, Escape closes what is open and then gives the keyboard back. The keyboard layout (module 10, stop 24, `modules/keyboard.scn`) is always on the right before the bell while the keymap has more than one layout, and nothing otherwise: the active one's short label from its xkb name (`English (US)` → EN, `Russian` → RU; a language not in `metator::LANGUAGES`, its first two letters; a second layout of the same language numbered, EN2), its whole name in the tooltip and the label; a press, or Enter on its stop, asks metator for `switch-layout next`. victi-config has a `switch-layout` binding action but no default chord for it: to switch from the keyboard, add a `[[bindings]]` entry (`action = "switch-layout"`, optionally `keyboard_layout = "next"` or a layout's number from 0; the list you write replaces the default list, so copy `defaults/metator.toml` first) or set an xkb option such as `grp:alt_shift_toggle` in `limen.toml`. It is not a module of `[bar] modules_*` (victi-config's `BarModule` has no such name; like the bell, it needs no place of its own). How to add a module: docs/bar-modules.md.
- **Notifications.** scaena's server, told to keep every notification (`notifications.keep`), so the timeouts are the scene's: `[notifications] timeout_ms` per popup (critical ones stay), paused while the pointer is on a card, `max_visible` at once and the rest queued. A press is the default action, the cross dismisses, a swipe of a third of the card throws it away; buttons for up to three actions. A popup that times out stays in the centre (counted on the bell); one acted on or dismissed is gone. Do not disturb holds every popup but critical ones. The popups show on the primary output. The centre is a panel along the corner's side with the list, the switch and "Clear all", on the output the pointer is on (from a bar's bell, on that bar's output); it takes the keyboard while open.
- **Launcher.** On the output the pointer is on (or the one `msg launcher open OUTPUT` names), 96 px from the top. Fuzzy matching: every typed word must be a prefix, a word start or a substring of the name (letters in order count for names only), or of the generic name, keywords, id or comment for less; entries opened before rise with how often and how lately (history.json in the scene's own folder); with nothing typed, the recent ones first. Up/Down/Tab choose, Enter opens, Escape closes; a row under the pointer is chosen, a press opens it.
- **Motion.** Critically damped springs from the tokens; the workspace indicator alone overshoots a little (`motion_lively`) and stretches with its speed. With reduced motion (the setting or `motion.reduced`) every animated value is replaced by its target (`still` in lib/theme.scn).

## Tests

- `sh tests/check.sh`: `scaena --check` on every scene, every part and library through the scenes that use them, the bar's height in step with its token and its two `@bar-height` marks, the dock's three marks.
- `cd supervisor && cargo test`: the plan (and the built-in features, each turned off by its own table; the two hosts and which scenes go in which, `[shell] host` and the environment's override; the launcher's terminal), a hosted scene added, added again when its host lost it, and removed (against a stand-in host), the feeds and lines, the restart policy, child handling, the socket protocols (said lines, complaints, `watch` lines), metator's state and each output's share (and its `windows`, its `keyboard` with the layouts' short labels, the primary output and what stands in for it, the output the pointer is on and what stands in for it, a `state` asked at once), what the bars and the on-screen display are told of the keyboard, focus walking between outputs, `msg` parsing (every new order, quoted words, the launcher on an output, `settings [PAGE]`) and its socket, Exec parsing and detached launches (and a watched one's end, a program that is not there), the prepared bar scene; pictures fitted (cover, contain, center, tile, span) and cut at a scale; the wallpaper's choices, shell.toml as their base, the run-time choice over it (kept, let go when `[wallpaper]` changes, reset), a state file of the earlier shape, jobs at each output's upright pixels, its worker and cache; the constants written into the on-screen display's and the session menu's logic (and that the scenes still have them); the session menu's actions cut to the settings; the clipboard's new limits and what a selection keeps; the file name pattern and the folder of screenshots; a buffer turned upright for every transform; the clipboard history (order, duplicates, limits, secrets, previews); logind's inhibitors and lines without a system bus; where screenshots go and the windows offered.
- `tests/e2e/run.py OUTDIR [--gallery]`: limen headless, metator and victi-shell on a private runtime directory, a private `dbus-daemon`, a second one standing in for the system bus with `fake_login1.py` on it, and a private pipewire + wireplumber (every hardware monitor off) + pipewire-pulse with a null sink and a virtual microphone; stand-ins for `victi-lock`, `xdg-open`, `victi-settings` (when the test puts one there) and the session launcher (a sleeping process as `VICTI_SESSION_PID`); limen's own `limen.toml` (one layout, `us`, not the build machine's); driven through limen's debug socket. Besides the checks below, the features: the wallpaper (a fresh session shows the shipped picture, its pixels checked against the file made 1280 × 720 as the supervisor makes it; `mode = "generated"` in shell.toml is a gradient; a 4000 × 3000 picture covering, made at 1280 × 720; the cross-fade's midway values, and none with reduced motion; a colour; contain; a second output at 1.25, turned 90, 270, flipped, flipped-90 and 180, its picture and its screenshot upright; `msg wallpaper generated`, `default`, `set` and `reset` back to the shipped picture), the on-screen display (the volume key to 65 %, a change made with pactl, mute and the key that unmutes, the microphone, Caps Lock, the layout, the backlight keys showing nothing without a backlight, gone by itself), the keyboard's layouts (none in the bar with one; `us,ru` written into limen.toml: EN on the right before the bell, a click switching metator to Russian, RU and the display saying Russian, a switch made in limen followed, Enter on its stop, gone with one layout again), two outputs (a bar on each; the display and a popup on the primary output while the other has the focus, the launcher, the session menu and the clipboard history where the pointer is; `msg launcher open OUTPUT` there; the second bar's power button and bell opening the menu and the centre on that output, `msg notifications centre` where the pointer is; limen.toml marking the second primary and the display following), what is summoned where the pointer is (`pointer_outputs`: two outputs, a window with the keyboard focus on the first, the pointer moved to each through the debug socket; victi-config's default keys, through metator: Super+D on the pointer's output each time, typing reaching the launcher, Super+Escape, Super+V, Super+N and Super+Shift+S on the pointer's output; `msg launcher open`, `msg session` and `msg clipboard` there too; `msg launcher open OUTPUT` winning; the display and a popup on the primary output all the while), the session menu (the bar's power button, hibernate left out, suspend from the keyboard, a restart held back by Firefox's inhibitor and said so, Escape on the countdown doing nothing, the countdown running out, Enter powering off now, lock, log out ending the launcher), Settings (without `victi-settings`: `msg settings` failing with the reason on stderr and a notification, the shell going on; `msg settings keyboard` starting `victi-settings --page keyboard`; the menu's Settings tile, first in the row, by a press and from the keyboard, closing the menu; one that stops at once said in a notification; missing, the menu's card saying why), screenshots (the output equal to limen's frame, the notification's Copy path and Open, a dragged region cut from the freeze, a region from the keyboard, Escape, a window alone, picked where metator says it is, and from the keyboard), the clipboard (text kept, a `--sensitive` secret not, a picture, the picker's filter and Enter, Delete, a copy that outlives its owner, locking clears it), the dock (`dock`; alone with `--dock`: on an empty desktop with the launcher's button only, which opens the launcher there; kept programs in order, started by a press on this output, a dot per window for 1, 2 and 3 windows read off the picture, a press focusing and a second cycling; the menu's rows, Minimize All Windows absent while tiling and there while stacking and bringing a press back, the submenu to the right of the menu, Open at Login writing and removing `~/.config/autostart/ID.desktop`, a window's row, Show All Windows, Remove from Dock and Keep in Dock in shell.toml with the rest of the file kept; Quit of a GTK program of its own (`dock_app.py`) that stays in the tray, its window, process and tray item gone, and of one that refuses to close, not signalled; `hide = "never"` keeping the strip from the windows; covered, slid away, back at the bottom edge, away again; a click where the hidden dock was reaching the window; the sizes it tells with the pointer on three items, the largest under it at the magnification, falling off both ways, none overlapping, the strip centred, the grown icon drawn above the strip; a sweep pictured step by step; nothing grows with reduced motion or a magnification of 1; the light look; the keyboard; a second output turned at 1.5 with its own dock that starts programs there). It checks: only the bar has a surface at rest; a click on a workspace cell switches the workspace in metator, and back; the mode switches; the clock opens and closes the calendar; the volume shows the sink's 62 % and a click mutes and unmutes it (pactl); a tray item of the test's own is activated by a click and its dbusmenu row reaches it; a notification's action button reaches `notify-send`; do not disturb keeps a popup back and the bell counts it; the launcher opens with the keyboard, filters as typed, and Enter starts a desktop entry's window; the bar takes and gives back the keyboard; in hosts: the bar's render made to fail (`fault render`, with `PLEAMAR_HOST_FAULTS`) gets a new surface alone (the other scenes keep theirs), with its state; the on-screen display's logic made to fail starts again and works; the main host killed comes back with every scene while the private host goes on (with `VICTI_SHELL_HOST=off`: a killed bar process comes back with the state). `--measure` only measures the scene processes' memory, at rest and after each overlay was shown. `--gallery` adds pictures of the bar (with two layouts, so the layout shows) with the calendar and popups, the launcher and the centre, the wallpaper, the on-screen display, the session menu (and a restart held back, and its countdown), the screenshot tool (a region, the window list) and the clipboard history, in dark, light, high contrast and 16 pt. It fails if any process of the session is left. Software Vulkan by default, `VICTI_E2E_GPU=hardware` for the card.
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


