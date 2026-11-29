# victi-shell

The VictiDE shell: the scenes for the bar, launcher, notifications and lock screen, the scenes the window manager shows (frames, overview, switcher), and the supervisor that runs the shell. Everything here runs on `scaena`.

- License: GPL-3.0
- Design: [docs/architecture.md](docs/architecture.md)
- Adding a bar module: [docs/bar-modules.md](docs/bar-modules.md)

## What is here

- **The bar** (`bar/`), one per output, driven by `shell.toml`: workspaces from metator (active, occupied, urgent; a click switches, the wheel cycles; an indicator that travels on a spring), the window manager's mode (tiling or stacking, a click switches it), the focused window's title and app id, the clock (`[bar.clock]` format and date) with a month calendar, the tray (StatusNotifierItem, with menus), battery, network and volume (the wheel changes it, a click mutes), the notification bell and a capture indicator. Top or bottom, any height. Each module takes no room when its data source is missing. Keyboard: `victi-shell msg bar focus`, then arrows, Enter, Escape, with a visible ring.
- **Notifications** (`notifications/`): the `org.freedesktop.Notifications` server, glass cards at the configured corner with actions, urgency, timeouts that pause under the pointer, dismissal by click, cross or swipe, `max_visible`, do not disturb, and a notification centre.
- **The launcher** (`launcher/`): fuzzy search over the desktop entries with icons, the ones used most and lately first, keyboard first; toggled with `victi-shell msg launcher toggle`.
- **The supervisor** (`supervisor/`, binary `victi-shell`): starts and restarts every scene process `shell.toml` asks for, reloads `victi.toml` and `shell.toml` live, sends the theme to every scene, bridges metator's socket to the bars and the bars' clicks back to metator, and answers `victi-shell msg`.
- **The design system** (`lib/`): tokens, the palette (dark, light, high contrast from the settings or from limen), glass materials, controls and glyphs that all of the above share.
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

## The end-to-end test

`tests/e2e/run.py` runs limen (headless), metator and victi-shell on a private runtime directory with a private session bus and a private sound server (pipewire, wireplumber with every hardware monitor off, pipewire-pulse, a null sink), drives them through limen's debug socket and checks what happens: workspaces switched by clicking the bar, the mode, the calendar, the volume, a tray item and its menu, a notification's action, do not disturb, the launcher typed into and launching, the bar from the keyboard, a bar restarted. `--gallery` adds pictures of every surface in dark, light, high contrast and a large font. Binaries come from `VICTI_LIMEN`, `VICTI_STUB_CLIENT`, `VICTI_METATOR`, `VICTI_SCAENA`, `VICTI_SHELL` or the side-by-side checkouts' release builds; it needs python3 with PIL, dbus-python and PyGObject, `dbus-daemon`, `notify-send`, pipewire, wireplumber and `pactl`. Software Vulkan by default, `VICTI_E2E_GPU=hardware` for the card. It has passed on both (lavapipe and an RTX 4060).

## Status and limits

- limen does not honour input regions yet; scaena unmaps every closed layer surface so nothing transparent covers the windows (docs/architecture.md, "Surfaces that are not there"). limen arranges layer surfaces in the order they were made, so after a bar restart the notification popups are placed over it (same section; the e2e test says `KNOWN ISSUE`).
- The default `shell.toml` (victi-config) shows only the clock; `examples/shell.toml` lists every module (`[bar] modules_left/center/right`), and it is what victi-config's default should become.
- Entries that run in a terminal are started by the supervisor, in `[launcher] terminal`, and get no activation token (scaena's `apps.launch` would use `xdg-terminal-exec` and ignore that setting).
- Battery could not be tested with real data (the build machine has no battery); network was seen only as the kernel's view (no NetworkManager on the test's private system bus).
- On a multi-monitor setup a click on another output's workspace walks metator's focus there with `focus-output-left/right` first (metator's `focus-workspace` acts on the focused output); tested on one output only.
