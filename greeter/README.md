# victi-greeter

The VictiDE login screen: a greeter for [greetd](https://git.sr.ht/~kennylevinsen/greetd). greetd runs `victi-greeter-session` as its greeter user; that starts `limen` on DRM with nothing but the login screen (no window manager, no shell) and runs `victi-greeter` as limen's only client. The greeter shows `greeter.scn` with scaena (`pleamar::embed`), reads the keyboard itself, talks to greetd over `$GREETD_SOCK` (greetd-ipc(7)), and once PAM is satisfied tells greetd which session to start; then the wrapper ends limen and greetd starts the session.

```
victi-greeter-session [--backend drm] [--config-dir /etc/victi] [--limen-arg ARG]... [-- victi-greeter options]
victi-greeter [options]                  # needs $GREETD_SOCK and a compositor ($WAYLAND_DISPLAY)
```

It is the same family as the lock (`lock/`): a Rust program that owns the keyboard and every answer typed and draws a scene that only shows what it is told.

## What it does

- **The list.** The regular accounts (uid `UID_MIN`..`UID_MAX` of `/etc/login.defs`, a shell one can log in with, not marked `SystemAccount=true` by AccountsService where that can be read), by name, with their picture (AccountsService's `/var/lib/AccountsService/icons/NAME`, else `~/.face` if the greeter's user can read it) or their initials on a colour; and "Other user…" for a name typed in. Up and Down choose, a letter jumps to the next name starting with it, Enter picks. The user who logged in last is picked at start (their password field is there at once), and so is the only account.
- **The login** is greetd's conversation with PAM, whatever it asks: each question (hidden: a dot per character; open: the text, a verification code say) is labelled with PAM's own words; info and error messages are shown above the field and acknowledged at once (so a fingerprint reader's "place your finger" does not block). A wrong answer clears the field and says "Wrong password" (or "Login failed" when an open question was asked too); from the third failure in a row the next try waits 5 s, doubling to 60 s (typing goes on, Enter waits, a countdown says how long). greetd keeps a failed conversation until it is cancelled, so the greeter cancels it and begins a new one for the same user. An error that is not a wrong answer, or a refusal before anything was typed (a locked account), is said and waits for Enter: a broken PAM never makes the greeter ask greetd in a loop. Escape clears the field, then goes back to the list.
- **Sessions.** The entries of `wayland-sessions/` and `xsessions/` in `$XDG_DATA_DIRS` (else `/usr/local/share`, `/usr/share`): applications that are not `Hidden` or `NoDisplay`, with an `Exec`, whose `TryExec` is there; names in the locale (`Name[de]`). VictiDE (`victi.desktop` of victi-session) first and by default; each user's last choice remembered. X sessions are listed only when the X wrapper is there (`startx /usr/bin/env` by default) and run inside it.
- **Starting.** `start_session` with the entry's `Exec` (desktop-entry quoting read, field codes dropped, every word quoted again for the shell, since greetd runs `sh -c "exec CMD"` with the words joined) and the environment a display manager gives: `XDG_SESSION_TYPE` (`wayland` or `x11`), `XDG_CURRENT_DESKTOP` (`DesktopNames`, `:`-separated), `XDG_SESSION_DESKTOP` and `DESKTOP_SESSION` (the entry's name). greetd puts them into PAM's environment before the session opens, so logind records the session's type and desktop. VictiDE's own session sets the same itself (victi-session `docs/session.md`).
- **The end.** When greetd says yes, the greeter prints `started` and keeps its surfaces; the wrapper stops limen first (so its last frame, the login screen, stays on the monitors until limen lets go of them, never an empty compositor's), then the greeter (which sees its compositor gone and exits 0), then exits itself. greetd waits for that (it nudges after 5 s) and starts the session. What the monitors show between limen's exit and the session's first frame is the kernel's (see "What would make it better").
- **The bar**, at the bottom of the monitor with the form: the session (a menu), the keyboard layout (with more than one: the next one, on the login screen only), accessibility (a menu), and suspend, restart and power off, each only when logind answers `yes` to `CanSuspend`, `CanReboot`, `CanPowerOff` (not `challenge`: nobody can type a polkit password here), each asking first. Tab and Shift+Tab go round the field (or the list) and the bar; Left and Right along the bar; Enter or Space press; Up or Escape back to the field. Everything has a visible focus ring. A pointer works too: every row, button and menu row is a zone that does what its key does.
- **Accessibility**: the system's `victi.toml` (`/etc/victi/victi.toml`, `[appearance]`: scheme, accent, font, font size, reduced motion, high contrast; its defaults when there is none), and the accessibility menu over it: high contrast, large text (the font half as big again, at least 16 pt), reduce motion, light appearance. What is changed there is remembered for the next start. High contrast: a black or white backdrop, an opaque card and plates, every text full strength; reduced motion: nothing glides; the card, the bar and every text follow the font size, and the clock shrinks (or goes) when a large font leaves it no room.
- **Monitors.** The backdrop on every monitor; the clock, the card and the bar on one: the first, or the one the pointer went to last. Up to four monitors get the scene; more get a plain dark surface.
- **Keyboard layouts.** limen's `[input.keyboard]`: the wrapper points limen at `/etc/victi/limen.toml` if there is one, else writes one with the layouts systemd-localed keeps (`/etc/X11/xorg.conf.d/00-keyboard.conf`, `localectl set-x11-keymap us,de`). The layout in use is shown in the field and on the bar; Caps Lock is said. Keys are turned into text by scaena's keyboard (`Host::keymap`, `Host::modifiers`, `Keys::translate`), which composes dead keys and the Compose key with the locale's compose table, so every layout types its own letters and accents. Caps Lock, the layouts and their names come from the same keyboard (`Keys::caps_lock`, `layout_name`, `layouts`); the layout chosen on the screen is given to it as the group. The greeter keeps no keymap of its own.
- **Assistive technologies.** The scene is told to AT-SPI (scaena's `Instance::expose`) as the window "Login" of the application `victi-greeter`: the people to pick, the bar's buttons with their names ("Session: VictiDE", "Keyboard layout: …", "Accessibility", the power buttons), the menus, PAM's messages, the field named by PAM's question, what went wrong. Never a hidden answer: it is not in the scene, and `dots`, the count drawn for it, is kept from the bus with all that reads it (`Accessible::secret`); an open answer (a name, a code) is told, as it is shown. A screen reader must run in the greeter's session to read it (the wrapper starts none). The greeter's focus ring is its own (`state.rs`: the keys never reach the scene), and it tells AT-SPI where it is as it moves (`Instance::set_focus`, `scene::focused_zone`): the selected person in the list, the answer's field, a button of the bar, the chosen row of an open menu or button of a confirmation, so a screen reader follows it.

It prints one line per step on its standard output (greetd's journal), never anything typed and never a user's name: `users N sessions M`, `ready`, `shown` (every monitor shows the scene), `phase list|other|waiting|prompt|failed|backoff|idle|starting|started`, `focus …`, `menu …`, `create_session`, `answer`, `acknowledge`, `cancel_session`, `start_session`, `started`, `power reboot`, `layout NAME`, `access N`, `form K`.

## Options

`victi-greeter`:

| Option | |
|---|---|
| `--scene PATH` | the scene; by default `$VICTI_SCENES/greeter/greeter.scn`, `PREFIX/share/victi/scenes/greeter/greeter.scn` for `PREFIX/bin/victi-greeter`, the sources' in a debug build only (a release binary carries no path of the machine it was built on), else `/usr/share/victi/scenes/greeter/greeter.scn` |
| `--config-dir DIR` | the system's `victi.toml` (default `/etc/victi`) |
| `--state-dir DIR` | what it remembers (default `/var/lib/victi-greeter`, owned by the greeter's user) |
| `--sessions-dir DIR`, `--xsessions-dir DIR` | where the session entries are (repeat; default: those of `$XDG_DATA_DIRS`) |
| `--x11-wrapper WORDS` | runs an X session, its command after it (default `startx /usr/bin/env`; `""` lists no X session) |
| `--session-wrapper WORDS` | put before every Wayland session's command (default none) |
| `--passwd FILE`, `--login-defs FILE`, `--accounts-dir DIR` | other account sources (tests) |
| `--no-faces` | initials only (see Security) |
| `--no-power` | no suspend, restart, power off |
| `--linger MS` | after `started`, how long it keeps its last frame waiting for the compositor to go (default 3000) |

`victi-greeter-session`: `--limen PATH`, `--greeter PATH` (default: next to it, else on `PATH`), `--backend drm|headless|nested` (default `drm`; the others for trials and tests), `--config-dir DIR` (default `/etc/victi`, passed on to the greeter), `--keyboard-file FILE` (default localed's), `--limen-arg ARG` (repeat), and after `--` the greeter's options.

## Layout

```
greeter/
  Cargo.toml        two binaries; scaena, victi-config, wayland-client (libwayland), wlr layer shell, xkbcommon, zbus
  greeter.scn       the scene: backdrop, card (list, login), chrome (clock, bar, menus)
  backdrop.wgsl     the backdrop's gradient and lights (a scene shader)
  data/             greetd-config.toml, sysusers and tmpfiles snippets
  src/
    main.rs         arguments, hardening, wiring
    app.rs          Wayland: a layer surface, a card and a chrome subsurface per monitor; keyboard, pointer; the loop
    keys.rs         what a key means: the keysym and composed text scaena's keyboard makes, as the state machine's key
    state.rs        the state machine: keys, presses and greetd's answers in; orders out; what is shown (no I/O)
    ipc.rs          greetd's protocol: framing, requests, responses; the answer written straight from the locked buffer
    link.rs         the connection to greetd on a thread of its own
    users.rs        the accounts and their pictures
    sessions.rs     session entries, and the command and environment greetd is given
    memory.rs       the remembered user, sessions, accessibility (state.toml)
    power.rs        logind: CanSuspend/…, Suspend/Reboot/PowerOff
    theme.rs        victi.toml and the accessibility menu as the theme facts
    scene.rs        the scene through pleamar::embed: three sheets per monitor; the facts
    bin/victi-greeter-session/
      main.rs       limen, then the greeter; the order at the end
      keyboard.rs   the system's keyboard layouts as a limen.toml
  tests/
    e2e.rs          under a headless limen with a fake greetd (and a fake logind)
    fake_greetd/    greetd's behaviour, with greetd's own codec
    fake_logind.py  logind's power calls on a private bus
```

The lock's `secret.rs` and `clock.rs` and the supervisor's `facts.rs` and `exec.rs` are compiled in (`#[path]`), so there is one of each.

## Security

- **Who runs what.** greetd runs as root and does all of PAM itself (its session worker): `pam_authenticate`, `pam_acct_mgmt`, `pam_setcred`, `pam_open_session`, and it starts the session as the user. The greeter's processes (`sh`, `victi-greeter-session`, `limen`, `victi-greeter`) run as greetd's greeter user (`greeter`), in a logind session of class `greeter` on the VT greetd chose, with logind handing limen the DRM and input devices. The greeter never calls PAM, never reads `/etc/shadow`, and has no privilege: it can only send greetd the user's answers and say which session to start once greetd has authenticated the user.
- **What the greeter user can read.** World-readable files only: `/etc/passwd` (and NSS), `/etc/login.defs`, the session entries, `/etc/victi/*.toml`, AccountsService's `icons/` (its `users/` is root's, 0700; so `SystemAccount` and `Icon=` are honoured only where an administrator made them readable), a `~/.face` only in a home it may read. Its own: `/var/lib/victi-greeter` (0700) and its runtime directory. Not other users' homes, not their sessions, not greetd's state.
- **Where an answer lives, and for how long.** Each key's text goes from scaena's keyboard (xkbcommon, with its compose state) into a `String` that is wiped when the key is dropped (the name of its keysym, returned with it, is wiped at once: `keys.rs`), and into the field: one 512-byte buffer allocated once, locked into memory (`mlock`: never swapped), never grown (no stray copies from reallocation), wiped when cleared, on Escape, on a failure and when dropped (the lock's `secret.rs`). Enter moves it into a new locked buffer (the field is wiped), which goes to the greetd thread and is written to the socket in pieces of at most 96 bytes through a stack buffer that is wiped after each piece (the JSON escaping is done on the way, `ipc.rs`), then dropped and wiped. So the answer exists in the greeter from the first key until a few microseconds after Enter, plus the kernel's socket buffer until greetd reads it; greetd then holds it in its own (root) memory for PAM. `Debug` of keys, orders and states never shows it; nothing typed is printed (the e2e test checks the output). The process is not dumpable (`PR_SET_DUMPABLE` 0, no core files), so other processes of the greeter's user cannot read its memory. limen sees every key (it is the compositor); it is the greeter's own, runs as the same user, and has no debug socket unless one is asked for (only the tests do: never add `--debug-socket` to the wrapper's limen).
- **Why the scene cannot see a password.** Keys never go to the scene (the greeter asks scaena's keyboard with `Keys::translate`, never `Sheet::key_event`, and its sheets are `TextTo::Nothing`, so not one key would if one were handed to them). For a hidden answer the scene is given only `dots`, the number of characters; open answers (a user name, a code) are given as text, since they are shown. The scene has no `input`, no `value:`; its field is a named region an agent may not use (`agent: no`); embedded scenes have no control socket (`--say`). On AT-SPI `dots` is kept secret (`scene::ACCESSIBLE_SECRETS`): not the count, nor anything drawn with it. `scene::tests` checks this, and that every value sent is declared.
- **Pictures are other people's files.** A `~/.face` is the user's; AccountsService's icons too (users choose them). The greeter opens such a file itself without following it into a FIFO or a device (`O_NONBLOCK`, checked on the open descriptor), takes only a regular PNG or JPEG of at most 4 MiB, and copies it into a private directory, so the scene reads a file nobody else can change. The picture is still decoded inside the greeter: a decoder bug could let a local user run code as the greeter user, which sees what later users type. `--no-faces` turns pictures off where that matters more than faces.
- **What is remembered**: in `/var/lib/victi-greeter/state.toml` (0600), the login that started a session last, each login's last session and the accessibility settings. Never anything typed into a field; a name typed for "Other user" only once a session was started with it.
- **Brute force.** After the third failure in a row each try waits (5 s doubling to 60 s), on top of PAM's own delays and `pam_faillock`.

## Install (a machine with greetd, a person with root)

Arch Linux; other distributions differ in package names and the `greeter` user.

1. Build (as yourself), in a checkout where `scaena`, `limen`, `limen-protocols`, `victi-config` and `victi-shell` sit side by side: `(cd limen && cargo build --release)`, `(cd victi-shell/greeter && cargo build --release)`. limen must already have run on this machine's DRM (`victi-session/docs/trying.md`, "On the console").
2. greetd: `pacman -S greetd` (it makes the `greeter` user).
3. The programs and the scene:
   ```
   install -Dm755 limen/target/release/limen /usr/bin/limen
   install -Dm755 victi-shell/greeter/target/release/victi-greeter /usr/bin/victi-greeter
   install -Dm755 victi-shell/greeter/target/release/victi-greeter-session /usr/bin/victi-greeter-session
   install -Dm644 -t /usr/share/victi/scenes/greeter victi-shell/greeter/greeter.scn victi-shell/greeter/backdrop.wgsl
   install -Dm644 -t /usr/share/victi/scenes/lib victi-shell/lib/*.scn
   ```
   (victi-session's `just install /usr` installs all of this: the two binaries, the sysusers and tmpfiles files, an example greetd configuration in `share/victi/greeter/`, and every file of the greeter's scene directory including `backdrop.wgsl`; the lines above are for a build outside it.)
4. The greeter's user and its state directory:
   ```
   install -Dm644 victi-shell/greeter/data/victi-greeter.sysusers.conf /usr/lib/sysusers.d/victi-greeter.conf
   install -Dm644 victi-shell/greeter/data/victi-greeter.tmpfiles.conf /usr/lib/tmpfiles.d/victi-greeter.conf
   systemd-sysusers && systemd-tmpfiles --create /usr/lib/tmpfiles.d/victi-greeter.conf
   ```
5. greetd's configuration: `install -Dm644 victi-shell/greeter/data/greetd-config.toml /etc/greetd/config.toml` (keep the old one: `cp /etc/greetd/config.toml /etc/greetd/config.toml.orig` first).
6. No PAM file is needed: greetd authenticates with its own service (`/etc/pam.d/greetd`, from its package) and opens the greeter's session with `greetd-greeter`, or `greetd` when that is missing; the greeter calls no PAM itself.
7. Optional: the login screen's look in `/etc/victi/victi.toml` (`version = 1`, `[appearance]` as in `~/.config/victi/victi.toml`); its keyboard layouts with `localectl set-x11-keymap us,de` (or `[input.keyboard]` and `[[output]]` in `/etc/victi/limen.toml`).
8. Switch display managers: `systemctl disable sddm` (or whichever), `systemctl enable greetd`, reboot. To try it before rebooting: from a text console (Ctrl+Alt+F3, log in as root) `systemctl stop sddm; systemctl start greetd`.
9. Back: `systemctl disable greetd; systemctl enable sddm`, reboot. Logs: `journalctl -u greetd -b` (the greeter's and limen's lines).

## What only a machine with greetd can show (a checklist)

1. After boot: the login screen on every monitor, the card on the first, no text console between; the pointer moves the card to its monitor.
2. Keyboard only: the list, Enter, typing (dots), Caps Lock said; the layouts of localed's configuration, the layout button switching them.
3. A wrong password: "Wrong password", the field empty, the next try works; after three, the countdown.
4. The right password with VictiDE: the session starts (limen on DRM again, as the user) within a second or two; note what shows in between (expected today: the login screen until the greeter's limen exits, then briefly black or the console, then the session); `loginctl show-session $(loginctl | awk '/seat0/{print $1}')` shows `Type=wayland`, `Desktop=victi`, `Class=user`; logging out brings the login screen back.
5. Another session (Plasma), an X session through `startx` (if installed), "Other user…" with a typed name.
6. The user and session remembered after a reboot; the accessibility settings too.
7. Restart and power off asking first and working; suspend, and the login screen after resume.
8. A VT switch away and back (Ctrl+Alt+F3, Ctrl+Alt+F1) while the login screen is up.
9. Two monitors, one plugged in or out while the login screen is up.
10. With fprintd or a second factor (pam_google_authenticator, pam_u2f): the messages shown, the questions answered.
11. `journalctl -u greetd -b`: no password, no user name typed, in the lines.

## Tests

```
cargo test                                    # unit tests: protocol, state machine, sessions, users, memory, theme, wrapper
VICTI_LIMEN=…/limen/target/release/limen cargo test --test e2e -- --test-threads 1   # end to end; pictures in target/e2e/
```

- The protocol (`ipc.rs`, `link.rs`): every request checked against greetd's own crate (`greetd_ipc` 0.10.3, a dev-dependency) and as recorded bytes, the man page's example, every response greetd writes read back, answers with quotes, backslashes, control characters, non-ASCII and 300 characters escaped and read back whole, the answer written in pieces of at most 96 bytes, a broken or huge response refused.
- The state machine (`state.rs`): every shape of conversation (one secret, info and error messages acknowledged, a secret then an open question, an empty open answer allowed and an empty secret not), a wrong password (cancel and begin again), "Login failed" after an open question, a refusal before anything was typed waiting for Enter, a greetd error, back-off and its countdown, Escape (clear, back, while greetd thinks: done when it answers, a late success cancelled), another user by name, the list scrolling and letters, sessions by key and pointer, remembered user and session, the focus going round what there is, power asking first, accessibility, a start that fails, greetd gone, nothing typed in `Debug`.
- `sessions.rs` (desktop entries, locale names, TryExec, X only with the wrapper, ordering, quoting read back by `sh`, victi-session's `data/victi.desktop`), `users.rs` (a fake passwd and AccountsService directory, login.defs, pictures from a FIFO, `/dev/zero`, too big, not a picture), `memory.rs`, `theme.rs`, the wrapper's arguments, keyboard file and its stubborn children killed with their group.
- `tests/e2e.rs`: a headless limen, a fake greetd on a private socket, accounts, sessions and settings in a private directory; everything typed through limen's debug socket. The list (with a picture), a wrong password (the error shown, greetd's conversation cancelled and begun again) and the right one (`start_session` with `victi-session` and the environment above, the greeter exiting 0, the state remembered, the next start beginning with that user); bob's conversation (an info and an error message acknowledged, a password, a code typed in the open); "Other user…"; the session menu (Plasma, and i3 through the X wrapper with `XDG_SESSION_TYPE=x11`); the accessibility menu from the keyboard (high contrast at once, large text, both remembered); suspend refused by logind (`challenge`: no button), power off asking first, restart done (a fake logind on a private bus); two monitors with the form following the pointer; and the whole wrapper (limen started by it with localed's `us,de`, the German layout chosen on the screen typing `zed`, the session started, limen gone, nothing left); on limen's keyboard of US international and Russian, "Other user" dora's password typed with a dead key and the Russian letters (the same keys uncomposed are wrong); and, on a private session bus with AT-SPI (skipped without `dbus-daemon`, `at-spi-bus-launcher` and python3 with GObject's Atspi; `lock/tests/a11y/`), the window "Login" read: the people, the bar's buttons, the focus on the selected person, on the bar's first button after Tab and back after Escape, the field named "Password" and focused, the failure, nothing typed and the same tree before and after typing. `keys::tests`: dead keys, Russian, the greeter's keys in any layout, chords. Pictures of every state in dark, light, high contrast (both) and 16 pt.

## Not done

- The greeter does not use limen's kiosk mode (`limen --kiosk -- COMMAND [ARG...]`: runs the one client, its windows full-screen on every output, no window manager, limen exits with the program's status and keeps the last frame on the monitors). The wrapper starts limen on a socket of its own, waits for it, starts the greeter and stops limen itself (below).
- No AccountsService D-Bus: accounts come from NSS and files the greeter can read. No hidden user list option, no language chooser, no on-screen keyboard; the scene is on AT-SPI, but the wrapper starts no screen reader.
- The layout chosen on the login screen is not handed to the session.
- More than four monitors get a plain surface.

## What would make it better

- **limen** has the means for both of these, and the greeter does not use them yet. Kiosk mode (`--kiosk -- victi-greeter ...`) would let the wrapper drop its wait for a socket and its own handling of the end: it would run `limen --backend drm --kiosk -- victi-greeter ARGS` and exit with limen's status (the greeter's layer surfaces are arranged as they ask; limen passes SIGTERM on to the program). The wrapper would still have to pass `--config-dir` and the keyboard file to limen as now, and `started` would have to reach the wrapper some other way than the greeter's pipe, or the wrapper would stop caring (limen exits when the greeter does). A hand-over without a flash: with `--kiosk` limen keeps the last frame on the monitors at exit (`--drm-keep-frame-on-exit`, on by default there; `DRM_IOCTL_MODE_CLOSEFB`, Linux 6.9, docs/drm.md in limen), where the wrapper's limen, started without it, removes its framebuffers and the monitor goes dark until the session's first modeset (`--limen-arg --drm-keep-frame-on-exit` would give the wrapper the same today, untried here). limen now also reads `high_contrast` and `reduced_motion` from a `victi.toml` in its settings directory and takes the keyboard layouts from systemd-localed's files when `limen.toml` has none, so the `limen.toml` the wrapper writes by hand for the layouts (`keyboard.rs`) could go; this was not tried either.
- **The menus' rows** could light under the pointer now: scaena gives a zone in a nested group its hover spring (`ms.$i.hover`, `ma.$i.hover`), and `greeter.scn` still passes 0 there.
- **victi-config**: a `greeter.toml` (or `[greeter]` in `victi.toml`): the X wrapper, a session wrapper, hiding the user list, the default session, instead of command-line options in greetd's configuration.
- **victi-session**: `just install` installs `victi-greeter`, `victi-greeter-session`, the sysusers and tmpfiles files and every scene file, `backdrop.wgsl` included; what is still missing is a run with a real greetd (the checklist above).
