# victi-shell

The VictiDE shell: the scenes for the bar, launcher, notifications, on-screen displays and lock screen, and the scenes the window manager shows (frames, overview, switcher). Everything here runs on `scaena`.

- License: GPL-3.0
- Design: [docs/architecture.md](docs/architecture.md)

Status: milestone 1. In place and passing `scaena --check`: `lib/tokens.scn`, `lib/theme.scn`, `lib/materials.scn`, the top bar with a clock (`bar/`), and the window manager's scenes (`wm/`: the window frame, the window menu, the switcher, the overview, the drop hint), which `metator` draws with scaena embedded. The supervisor (`supervisor/`, binary `victi-shell`) starts the bar, restarts it with a back-off, and pushes the theme from `victi.toml`. The screen lock (`lock/`, binary `victi-lock`, see [lock/README.md](lock/README.md)) locks with `ext-session-lock-v1`, checks the password with PAM and draws `lock/lock.scn` with scaena's embedding; it has been run end to end under headless `limen`. The bar has been drawn under `limen` (headless, software Vulkan) by the end-to-end scenario in `victi-session/tests/scenarios`; without `limen_materials_v1` its glass is scaena's fallback, a tinted strip with a lit rim and no blur.

```
sh tests/check.sh                              # scaena --check on every scene (SCAENA=path to the binary)
cd supervisor && cargo test                    # restart policy, fact formatting, child handling
cd lock && cargo test                          # the lock's state machine, password buffer, PAM saying no
cargo run -- --scenes .. --scaena PATH         # run the shell
```
