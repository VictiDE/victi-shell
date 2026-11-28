# victi-shell

The VictiDE shell: the scenes for the bar, launcher, notifications, on-screen displays and lock screen, and the scenes the window manager shows (frames, overview, switcher). Everything here runs on `scaena`.

- License: GPL-3.0
- Design: [docs/architecture.md](docs/architecture.md)

Status: milestone 1. In place and passing `scaena --check`: `lib/tokens.scn`, `lib/theme.scn`, `lib/materials.scn`, the top bar with a clock (`bar/`), and the window frame scene (`wm/frame/`, not wired to metator yet). The supervisor (`supervisor/`, binary `victi-shell`) starts the bar, restarts it with a back-off, and pushes the theme from `victi.toml`. Nothing has been drawn on a real compositor yet.

```
sh tests/check.sh                              # scaena --check on every scene (SCAENA=path to the binary)
cd supervisor && cargo test                    # restart policy, fact formatting, child handling
cargo run -- --scenes .. --scaena PATH         # run the shell
```
