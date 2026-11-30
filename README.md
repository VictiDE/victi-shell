# victi-shell

The VictiDE shell: the scenes for the bar, launcher, notifications and lock screen, the wallpaper, the on-screen display, the session menu, the screenshot tool and the clipboard history, the scenes the window manager shows (frames, overview, switcher), and the supervisor that runs the shell. Everything here runs on `scaena`.

- License: GPL-3.0
- Design: [docs/architecture.md](docs/architecture.md)
- Adding a bar module: [docs/bar-modules.md](docs/bar-modules.md)

## What is here

- **The bar** (`bar/`), one per output, driven by `shell.toml`: workspaces from metator (active, occupied, urgent; a click switches, the wheel cycles; an indicator that travels on a spring), the window manager's mode (tiling or stacking, a click switches it), the focused window's title and app id, the clock (`[bar.clock]` format and date) with a month calendar, the tray (StatusNotifierItem, with menus), battery, network and volume (the wheel changes it, a click mutes), the keyboard layout (EN, RU… from metator, while there is more than one; a click switches to the next; no key is bound to it by default: add a `[[bindings]]` entry with `action = "switch-layout"` to metator.toml, for example on `Super+comma`, or use an xkb option such as `grp:alt_shift_toggle` in limen.toml; a `[[bindings]]` list of your own replaces victi-config's default list, so start from `defaults/metator.toml`), the notification bell, a capture indicator and the power button. Top or bottom, any height. Each module takes no room when its data source is missing. Keyboard: `victi-shell msg bar focus`, then arrows, Enter, Escape, with a visible ring.
- **Notifications** (`notifications/`): the `org.freedesktop.Notifications` server, glass cards at the configured corner of the primary output with actions, urgency, timeouts that pause under the pointer, dismissal by click, cross or swipe, `max_visible`, do not disturb, and a notification centre (on the output the pointer is on, or a bar's from its bell).
- **The launcher** (`launcher/`): fuzzy search over the desktop entries with icons, the ones used most and lately first, keyboard first; toggled with `victi-shell msg launcher toggle` (Super+D) on the output the pointer is on (`… toggle OUTPUT` on a named one).
- **The wallpaper** (`wallpaper/`), one per output on the background layer: by default VictiDE's own picture, Tide (`wallpapers/victi-tide.png`; with it `victi-blinds.png` and `victi-light.png`, installed in `PREFIX/share/victi/wallpapers/`), or the shell's own (a still, soft gradient in the accent's family, dark or light, flat in high contrast), a plain colour, or a picture (cover, contain, center, tile; per output, or one picture spanning every output). The supervisor fits a picture to each output's own pixels (fractional scales and turned outputs included) before the scene sees it; a change cross-fades (a cut with reduced motion). Until the picture is ready the scene is a plain dark colour and the picture fades in; each output's copy is kept in the cache for the next login. `[wallpaper]` of shell.toml (`mode = "default"`, `"generated"`, `"picture"`, `"color"`), or `victi-shell msg wallpaper set PATH` (over it, until `msg wallpaper reset` or an edit of `[wallpaper]`).
- **The on-screen display** (`osd/`): a small glass card on the primary output for the volume, the microphone, the backlight (where there is one), the keyboard layout (whenever metator says another one is active), Caps Lock and Num Lock (only when told: metator does not know them); shown on any change the services report and on `victi-shell msg osd …`, which the volume and brightness keys run.
- **The session menu** (`session/`): Settings, then lock, log out, suspend, hibernate (where logind can), restart, power off; asks with a countdown before the destructive ones, says who holds an inhibitor and asks before going past it; keyboard driven, over everything; on the output the pointer is on from `victi-shell msg session`, on a bar's own output from its power button.
- **Settings**: `victi-shell msg settings [PAGE]` and the session menu start `victi-settings` (on that page); when it is not installed the order says so and a notification does too. The launcher has it through its desktop entry.
- **The screenshot tool** (`screenshot/`): `victi-shell msg screenshot [region|window|output]`; a region dragged (or made from the keyboard) or a window picked over a frozen picture of the output the pointer is on (the others a key away), or the whole output with the focus at once; saved to `~/Pictures/Screenshots/`, copied, and announced with "Open" and "Copy path".
- **The clipboard history** (`clipboard/`): text and pictures copied lately, in memory only, never what a password manager marks secret, cleared on lock; a picker that filters as it is typed into (`victi-shell msg clipboard`, on the output the pointer is on). The supervisor keeps what was copied on the clipboard when the program that copied it quits.
- **The supervisor** (`supervisor/`, binary `victi-shell`): runs every scene `shell.toml` asks for in two `scaena host` processes (or a process each) and starts them again when they fail, reloads `victi.toml` and `shell.toml` live, sends the theme to every scene, bridges metator's socket to the bars and the bars' clicks back to metator, answers `victi-shell msg`, tells the one-monitor scenes which output is primary and which one the pointer is on, and does what a scene cannot: fits wallpapers to the outputs, captures screenshots (`ext-image-copy-capture-v1`), runs the clipboard history (`ext-data-control-v1`), asks logind.
- **The design system** (`lib/`): tokens, the palette (dark, light, high contrast from the settings or from limen), glass materials, controls and glyphs that all of the above share (`overlay.scn` and `glyphs.scn`: the overlays' materials and pieces, and their glyphs).
- **The window manager's scenes** (`wm/`: frame, window menu, switcher, overview, drop hint), which `metator` draws with scaena embedded.
- **The screen lock** (`lock/`, binary `victi-lock`, see [lock/README.md](lock/README.md)): `ext-session-lock-v1`, PAM, `lock/lock.scn` drawn with scaena's embedding; `[lock]` of `shell.toml` (idle time, PAM service, lock before sleep), and a running `--daemon` that a plain `victi-lock` asks to lock.
- **The login screen** (`greeter/`, binaries `victi-greeter` and `victi-greeter-session`, see [greeter/README.md](greeter/README.md)): a greetd greeter. The wrapper runs limen on DRM with the greeter as its only client; the greeter lists the users (pictures or initials) and the sessions (`wayland-sessions`, `xsessions`; VictiDE first), carries any PAM conversation through greetd, has suspend, restart and power off, the accessibility settings of the system's `victi.toml` and a menu for them, every monitor, and starts the chosen session with the environment a display manager gives.

## Running

```
sh tests/check.sh                     # scaena --check on every scene (SCAENA=path to the binary)
cd supervisor && cargo test           # plan, feeds, sockets, metator's state, msg, Exec parsing, restarts, examples/shell.toml
cd lock && cargo test                 # the lock's state machine, password buffer, PAM saying no, the daemon's socket, sleep
cd greeter && cargo test              # greetd's protocol, the greeter's state machine, sessions, users, the wrapper
VICTI_LIMEN=… cargo test --test e2e   # (in greeter/) the login screen under headless limen and a fake greetd
tests/e2e/run.py OUT [--gallery]      # the whole shell under headless limen (below)
victi-shell [--scenes DIR] [--scaena PATH] [--config-dir DIR]
victi-shell msg launcher toggle       # see victi-shell --help for every order
```

The supervisor finds the scenes at `--scenes`, `$VICTI_SCENES`, `PREFIX/share/victi/scenes` next to its binary, `/usr/share/victi/scenes`, or the current directory. A key for the launcher, in metator.toml:

```toml
[[bindings]]
chord = "Super+D"
action = "spawn"
command = ["victi-shell", "msg", "launcher", "toggle"]
```

The bindings for the volume, brightness and screenshot keys, the session menu and the clipboard history are victi-config's defaults (listed in [docs/architecture.md](docs/architecture.md#key-bindings)); the settings of the features are in `examples/shell.toml`.

## The end-to-end test

`tests/e2e/run.py` runs limen (headless), metator and victi-shell on a private runtime directory with a private session bus, a private system bus with a fake logind (`tests/e2e/fake_login1.py`: nothing can be turned off) and a private sound server (pipewire, wireplumber with every hardware monitor off, pipewire-pulse, a null sink, a virtual microphone), drives them through limen's debug socket and checks what happens: workspaces switched by clicking the bar, the mode, the calendar, the volume, a tray item and its menu, a notification's action, do not disturb, the launcher typed into and launching, the bar from the keyboard; the wallpaper (its fits, the cross-fade and its cut, a second output turned every way at 1.25); the on-screen display; the keyboard's layouts in the bar and on the display; two outputs (the primary one, what a bar opens on its own; what a key or `msg` summons on the output the pointer is on, though the focus is on the other); the session menu (suspend, restart and power off past an inhibitor, the countdown, lock, log out); screenshots (the output, a region dragged and one from the keyboard, a window, the notification's actions); the clipboard history; Settings (missing, started on a page, from the session menu); a scene failing inside its host and a host killed, each coming back. `--gallery` adds pictures of every surface in dark, light, high contrast and a large font. Binaries come from `VICTI_LIMEN`, `VICTI_STUB_CLIENT`, `VICTI_METATOR`, `VICTI_SCAENA`, `VICTI_SHELL` or the side-by-side checkouts' release builds; it needs python3 with PIL, dbus-python and PyGObject, `dbus-daemon`, `notify-send`, pipewire, wireplumber and `pactl`. Software Vulkan by default, `VICTI_E2E_GPU=hardware` for the card. It has passed on both (lavapipe and an RTX 4060).

## Status and limits

- limen takes input regions into account when it decides what is under the pointer, and arranges layer surfaces by layer and exclusive zone, not by age, so a bar that starts again still pushes the notification popups down. scaena nevertheless unmaps every closed layer surface, so nothing transparent covers the windows (docs/architecture.md, "Surfaces that are not there").
- The default `shell.toml` (victi-config) is the whole bar and every feature with the shell's own values; `examples/shell.toml` is the same with every key explained (`[wallpaper]`, `[osd]`, `[session]`, `[screenshot]`, `[clipboard]`, `[shell]`).
- The scenes run in two `scaena host` processes (the session menu, the screenshot tool and the clipboard history in a second one); a native crash in a host takes its scenes down until the supervisor starts it again, a second or so later. `[shell] host = false` (or `VICTI_SHELL_HOST=off`) runs a process per scene (docs/architecture.md, "Hosts").
- Battery could not be tested with real data (the build machine has no battery); network was seen only as the kernel's view (no NetworkManager on the test's private system bus). The backlight keys could not be tried with a backlight (the build machine has none): without one they show nothing, as they should.
- What the shell still needs from its neighbours (Caps Lock and Num Lock from metator, limen's window identifiers): docs/architecture.md, "What the overlays need from elsewhere".
- What a person summons (the launcher, the session menu, the clipboard history, the notification centre from a key, the screenshot tool) opens on the output the pointer is on, as metator last heard it from limen (a key's own press tells it), else the focused one, else the primary one; what shows by itself (notification popups, the on-screen display) goes to metator's primary output (docs/architecture.md, "One monitor: where the person is, or the primary output"); tested with two headless outputs.
- On a multi-monitor setup a click on another output's workspace walks metator's focus there with `focus-output-left/right` first (metator's `focus-workspace` acts on the focused output); tested on one output only.
