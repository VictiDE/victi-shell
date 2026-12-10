<p align="center">
  <img src="docs/pictures/victide-logo.svg" alt="VictiDE logo" height="112">
</p>

<h1 align="center">victi-shell</h1>

<p align="center">The VictiDE shell: bar, dock, launcher, notifications, screen lock, login screen, and their supervisor.</p>

victi-shell is the shell of VictiDE, a Wayland desktop environment written in Rust: what you see and press that is not an application window. It holds the scenes for the bar, the dock, the launcher, notifications and the rest, the scenes the window manager draws (frames, switcher, overview), and three programs: the supervisor `victi-shell` that runs the scenes, the screen lock `victi-lock` and the login screen `victi-greeter`. The scenes are drawn by [scaena](https://github.com/VictiDE/scaena).

```mermaid
flowchart TD
    victi_session["victi-session<br/>launcher: starts the parts, keeps them running"]
    apps["applications<br/>X11 programs through xwayland-satellite"]
    limen["limen<br/>compositor"]
    limen_protocols["limen-protocols<br/>the limen_* protocol XML that limen and its clients share"]
    metator["metator<br/>window manager"]
    victi_shell["victi-shell<br/>bar, dock, lock, ..."]
    victi_portal["victi-portal<br/>screenshots, screen casts"]
    xdp["xdg-desktop-portal"]
    scaena["scaena<br/>scene runtime: draws their frames, panels and dialogs"]
    victi_settings["victi-settings<br/>the Settings window"]
    victi_config["victi-config<br/>settings schema and defaults"]
    files[("~/.config/victi/*.toml")]

    victi_session -->|"starts"| limen
    victi_session -.->|"starts"| metator
    victi_session -.->|"starts"| victi_shell
    victi_session -.->|"starts"| victi_portal
    apps -->|"Wayland"| limen
    metator -->|"window management, one client only"| limen
    victi_shell -->|"layer shell, glass"| limen
    victi_portal -->|"screen capture"| limen
    victi_portal <-->|"D-Bus"| xdp
    limen --- limen_protocols
    metator -->|"drawn with"| scaena
    victi_shell -->|"drawn with"| scaena
    victi_portal -->|"drawn with"| scaena
    victi_settings -->|"drawn with"| scaena
    victi_settings -->|"writes"| files
    files -->|"read by every part through"| victi_config

    classDef here stroke:#888,stroke-width:4px
    class victi_shell here
```

You are here: **victi-shell** (the node with the thick border). Solid arrows point from a client to what it uses; the launcher starts every part.

![The VictiDE desktop: the bar, two desktop widgets and the dock over the default wallpaper](docs/pictures/desktop.jpg)

*The bar, a clock and a calendar widget, and the dock. Rendered by the end-to-end tests on software Vulkan, with placeholder dock entries. The bar with its calendar open: [looks/victi/previews/dark.png](looks/victi/previews/dark.png).*

## Status

Version 0.3.0 (all nine VictiDE repositories carry the same version and are released together). Linux on Wayland, x86_64. Tested by the project's own suites on software Vulkan (lavapipe) and on one desktop computer: an NVIDIA GeForce RTX 4060 with NVIDIA's proprietary driver, one monitor, an Arch-based system. **Not tested:** AMD and Intel graphics (Mesa's drivers), laptops, more than one real monitor, sleep and resume, and a real screen reader. For the shell in particular: the battery, the backlight keys, NetworkManager, BlueZ and power-profiles-daemon were tested only against fakes, and the login screen only against a fake greetd.

## What it does

- A bar on each monitor: workspaces, the window manager's mode, the title, clock and calendar, tray, network, Bluetooth, volume, battery, night light, notifications.
- A dock, a launcher that finds applications and files, notifications with a notification centre, an on-screen display for volume and brightness.
- A session menu (lock, log out, suspend, restart, power off), a screenshot tool, a clipboard history, a full-screen player, desktop widgets, a night light.
- The wallpaper: three pictures of VictiDE's own, a generated one, a colour or your picture.
- The password dialogs of the session: polkit, and NetworkManager's and BlueZ's.
- `victi-lock`: the screen lock (`ext-session-lock-v1`, PAM), on request, when idle and before sleep.
- `victi-greeter`: a login screen for greetd (optional; set up by hand).
- Plugins: small additions written in Luau (an indicator with its popup, a desktop widget, search results), each in a sandboxed process with only the permissions it was approved for, drawn in the look in use. Seven ship, all off: weather, system monitor, calculator, clipboard history, a window switcher with window thumbnails, and for the window manager centred-master and monitor rules.
- Looks: whole setups of the desktop's appearance, applied live and turned back if a part does not come up. Three come with VictiDE: VictiDE (`victi`), Victi Classic (`victi-classic`) and Planum (`victi-planum`), a desktop in the classic manner.

Nothing here contacts the network unless you turn it on: synced lyrics (lrclib.net), the weather widget (Open-Meteo) and the count of pending updates are off by default.

## Install

victi-shell is installed as one of VictiDE's packages, together with the others and at the same version. On Arch Linux, from the AUR:

```
yay -S victi          # the meta package: builds and installs every part
```

This repository becomes the packages `victi-shell` and, for the login screen, `victi-greeter` (optional: it enables and configures nothing; its install message prints the steps). Without an AUR helper, building from source and the build dependencies: [victi-session, "Install"](https://github.com/VictiDE/victi-session#install).

From source, the repositories build against each other by relative path, so they sit side by side:

```
git clone https://github.com/VictiDE/victi-session.git
sh victi-session/dev/setup.sh       # clones the other eight repositories next to it
cd victi-shell/supervisor && cargo build --release     # likewise in ../lock and ../greeter
```

## Use

The session launcher starts `victi-shell` and `victi-lock --daemon`. From a key binding or a terminal:

```
victi-shell msg launcher toggle     # the launcher (Super+D by default)
victi-shell msg session             # the session menu
victi-shell msg look list           # the looks installed; `look apply ID`, `look revert`
victi-shell msg plugin list         # the plugins and their state; `plugin enable ID`, `plugin disable ID`
victi-shell msg status              # what runs
victi-lock                          # lock now (Super+L by default)
```

`victi-shell --help` lists every order. Settings are in `~/.config/victi/shell.toml`; [examples/shell.toml](examples/shell.toml) explains every key. The bar at the bottom, for example:

```toml
[bar]
position = "bottom"
```

## Documentation

| | |
|---|---|
| [docs/architecture.md](docs/architecture.md) | the design: the supervisor, the hosts, each component, the key bindings |
| [docs/reference.md](docs/reference.md) | details kept out of this page: every component at length, the end-to-end test |
| [docs/bar-modules.md](docs/bar-modules.md) | adding a module to the bar |
| [examples/shell.toml](examples/shell.toml) | `shell.toml` with every key explained |
| [lock/README.md](lock/README.md) | the screen lock: options, PAM, the daemon, sleep |
| [greeter/README.md](greeter/README.md) | the login screen and its setup with greetd |
| [polkit/README.md](polkit/README.md), [netagent/README.md](netagent/README.md) | the password dialogs |
| [widgets/README.md](widgets/README.md), [player/README.md](player/README.md) | the desktop widgets, the player |
| [wallpapers/LICENSE.md](wallpapers/LICENSE.md) | the licence of the wallpapers |

## Tests

```
sh tests/check.sh                 # scaena --check on every scene (SCAENA=path to the binary)
cd supervisor && cargo test       # likewise in lock/ and greeter/
tests/e2e/run.py OUT              # the whole shell under headless limen; pictures and logs in OUT
tests/e2e/run.py OUT --plugins    # the plugins alone
```

The end-to-end test runs limen, metator and the shell on private buses, with a fake logind and a private sound server, and drives them through limen's debug socket.

## Known limits

- The login screen has never run against a real greetd on a real machine.
- The battery, the backlight, Wi-Fi and Bluetooth have been tested with fakes only.
- The night light has no sunset schedule and has not been tried on a real monitor.
- If the supervisor itself stops, the bar, the dock and the wallpaper are gone until the session launcher starts it again, a second or two later.
- The lock, the login screen, the password dialogs and the portal's pickers are never replaced by a look; a look may only give the lock and the login screen a face around their password field, drawn by a sandboxed worker, which the field, the keyboard and the buttons stay out of.

## Contributing and security

Report a problem in the issue tracker of the repository it belongs to; when it is not clear which part is at fault, use [victi-session's](https://github.com/VictiDE/victi-session/issues) and attach the output of `victi-session --version --all`. Changes come as pull requests against `main`. `sh tests/check.sh` and, in `supervisor/`, `lock/` and `greeter/`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` should pass.

Do not open a public issue for a vulnerability. Use GitHub's private vulnerability reporting on this repository: the Security tab, "Report a vulnerability".

## Licence

GPL-3.0-only: [LICENSE](LICENSE) is the text of the GNU General Public License, version 3. The wallpapers are VictiDE's own, under the same licence ([wallpapers/LICENSE.md](wallpapers/LICENSE.md)). The icon font (Phosphor Light, MIT) and other third-party parts are named in [THIRD-PARTY.md](THIRD-PARTY.md).

Logo: the VictiDE logo (`docs/pictures/victide-logo.svg`) is VictiDE's own artwork, Copyright (C) 2026 The VictiDE authors, under the GNU General Public License, version 3, as victi-settings (where it ships) records it.
