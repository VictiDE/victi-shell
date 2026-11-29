# victi-lock

The VictiDE screen lock. A program of its own, so that nothing else can crash it: it takes the session lock (`ext-session-lock-v1`), shows `lock.scn` with scaena (`pleamar::embed`) on a lock surface per monitor, reads the password from the keyboard itself, checks it with PAM on a thread of its own, and unlocks when it is right. The guarantees are the compositor's: while locked, limen shows nothing but the lock surfaces and gives input to nothing else, and if victi-lock dies, the session stays locked (a new victi-lock can take over).

```
victi-lock                          # lock now; exits once unlocked (asks a running daemon first)
victi-lock --daemon                 # stay running; lock when idle, on request, and before sleep
victi-lock --daemon --lock-now      # both: lock now, then on every idle
```

| Option | |
|---|---|
| `--lock-now` | lock at once (the default without `--daemon`). Without `--daemon` it first asks a running daemon to do it (below) and exits when the daemon says `locked`; if none answers, the session launcher; if neither, it locks the session itself. One handed its connection by the launcher (`WAYLAND_SOCKET`) asks nobody |
| `--daemon` | stay running: lock when the seat has been idle for `idle_after`, when a plain `victi-lock` asks, and before the system sleeps |
| `--idle-after SECONDS` | with `--daemon`: idle time before locking. Default: `[lock] idle_after` of `shell.toml` (300; 0 there means never lock when idle) |
| `--lock-before-sleep`, `--no-lock-before-sleep` | with `--daemon`: lock before the system suspends or hibernates. Default: `[lock] lock_before_sleep` (on) |
| `--scene PATH` | the scene; by default `$VICTI_SCENES/lock/lock.scn` (the shell's scenes, as the session launcher names them), `PREFIX/share/victi/scenes/lock/lock.scn` for a victi-lock installed as `PREFIX/bin/victi-lock`, `/usr/share/victi/scenes/lock/lock.scn`, or the one next to the sources |
| `--config-dir DIR` | where `victi.toml` and `shell.toml` are (default `~/.config/victi`); the appearance is read at each lock |
| `--pam-service NAME` | the PAM service, a file in `/etc/pam.d`. Default: `[lock] pam_service` of `shell.toml` (`victi-lock`, shipped as `pam.d/victi-lock`: `auth include login`). Only `victi-lock`, `login`, `system-auth`, `system-local-login` and `common-auth` are taken (below) |

**The PAM service is not the user's to choose freely.** `shell.toml` is the user's file, and the session launcher passes its `pam_service` on as `--pam-service`, so any process of the user could name an installed service that lets anyone in. A name is therefore taken only if it is on a list compiled in (`victi-lock`, `login`, `system-auth`, `system-local-login`, `common-auth`: the lock's own and the distributions' usual password stacks) and PAM has a file for it in one of its directories (`/etc/pam.d`, `/usr/lib/pam.d`, `/usr/etc/pam.d`, `/lib/pam.d`, all root's). Any other name is ignored with one line on stderr (`PAM service 'x' ignored: ...; using 'victi-lock'`), and the lock uses `victi-lock`, or `login` where that is not installed. Only a build with the `test-auth` feature (the end-to-end test's, never installed) takes any installed service, so the test can use `vlock`.

The command line wins over `shell.toml`'s `[lock]` table (`idle_after`, `pam_service`, `lock_before_sleep`, read with `victi-config`). `idle_after` is read again before each wait for idleness, so a change applies after the next lock; `pam_service` and `lock_before_sleep` are read at start. A `shell.toml` that cannot be read gives the defaults, said on stderr: a lock must start whatever the settings say.

**Locking on request.** The daemon listens on `$XDG_RUNTIME_DIR/victi-lock-DISPLAY.sock` (DISPLAY: `$PLEAMAR_DISPLAY`, else the name of `$WAYLAND_DISPLAY` without a trailing `-wm`, as scaena names its sockets; or `$VICTI_LOCK_SOCKET` outright), so two sessions in one runtime directory each have their own daemon. A key binding runs a plain `victi-lock`: it connects, says `lock`, and exits 0 when the daemon answers `locked` (the compositor has confirmed the lock; asked while locked it answers at once and takes no second lock). With no daemon (no socket, or one left by a dead daemon) it locks by itself, so the same binding works either way and a second program never fights the daemon for the session lock. A daemon that finds another listening at its socket says so and runs without one. The socket never holds the lock screen up: connections are read without blocking, one line of at most 64 bytes each, sixteen at most at once, and one that says nothing for 2 s is closed (security review).

**Under the session launcher's channel.** With limen's launcher channel (`victi-session` uses it whenever limen takes `--launcher-fd`) only a lock program the launcher started may lock: the launcher hands each one its connection to limen as `WAYLAND_SOCKET` (`Connection::connect_to_env` takes it first), and limen hides the lock manager from every other client. So a plain `victi-lock` with no daemon answering (none running, or one that does not answer within 10 s) asks the launcher: `lock` on `$VICTI_SESSION_SOCKET`, one line back, `locked` once the launcher's own `victi-lock --lock-now` holds the lock (it prints `locked (by the session)` and exits 0), or `error: ...`. Only after that does it try to lock by itself (a session without the channel, another compositor); when the compositor does not let it, it exits 1 saying what it tried (`cannot lock: the compositor has no ext-session-lock-v1. The compositor lets only the session's own lock program lock ...; no lock daemon answered; the session launcher could not help: ...`). A victi-lock started with `WAYLAND_SOCKET` (the launcher's daemon and take-over) asks neither: it is the trusted one, and the launcher may be waiting for it. The launcher gives its own lock programs no `VICTI_SESSION_SOCKET` either.

**logind.** After the compositor confirms the lock (`locked`), victi-lock sets logind's `LockedHint` of its session to true (`org.freedesktop.login1.Session.SetLockedHint` on the system bus; the session is `$XDG_SESSION_ID`, else the one of its process, `GetSessionByPID`; its user needs no privilege), and to false after the unlock; a lock that was refused, or lost with the compositor, leaves the hint as it was. Other programs read the lock state there: victi-portal refuses every capture while it is set, `loginctl show-session -p LockedHint` shows it. The calls run on a thread of their own and never hold the lock up; without a system bus or logind it says once `cannot set logind's LockedHint (...)` and locks all the same. A one-shot victi-lock waits at most 2 s for its last call before it exits. The daemon also listens to its session's `Lock` signal (`loginctl lock-session`, logind's idle or lid policy) and locks. The `Unlock` signal (`loginctl unlock-session`) is **ignored**, with a line on stderr: any process of the user can send it through logind, and an unlock without the password would make the lock worthless.

**Locking before sleep** (`--daemon`, `lock_before_sleep`): the daemon holds a delay inhibitor on `sleep` over the system bus (logind), locks when logind sends `PrepareForSleep(true)`, waits until the compositor confirms the lock (`locked`), releases the inhibitor so the system can go, and takes a new one after the resume. If the lock does not come (the compositor refuses it) the inhibitor is released all the same: the system is never held back for a lock that is not there. If the system bus is unavailable it says so on stderr (`lock before sleep: no connection to the system bus (...); the screen will not be locked before the system sleeps`) and goes on without; if logind gives no inhibitor, it locks when it hears of the sleep without holding the system back. The state machine is `sleep::Machine` (no I/O, unit-tested); `lock/tests/e2e.rs` runs it against a fake logind on a private bus.

It prints one line per step on stdout, never anything typed: `locking`, `locked` (the compositor confirmed it), `checking`, `failed N`, `unlocked`. Exit status 0 after an unlock; 1 if the compositor refused the lock (another one holds the session) or the connection went.

## Layout

```
lock/
  Cargo.toml      the `victi-lock` binary; scaena, victi-config, wayland-client (libwayland), xkbcommon
  lock.scn        the scene: backdrop, clock and date, the glass card with the field
  pam.d/          the PAM service file, for packaging
  src/
    main.rs       arguments, `[lock]` of shell.toml, hardening, the lock-now and daemon modes
    app.rs        Wayland: the lock, a lock surface and a card subsurface per monitor, keyboard (xkb), idle; the loop
    control.rs    the daemon's socket: `victi-lock` asking it to lock, and the daemon's answer
    sleep.rs      lock before sleep: logind's delay inhibitor, the state machine and its driver (system bus)
    logind.rs     the session's LockedHint (set after `locked`, cleared after the unlock) and its Lock/Unlock signals
    triggers.rs   what can start a lock besides idleness (the socket, sleep, logind's Lock), looked at while waiting
                  and while locked; what is told when the lock comes and goes (clients, the inhibitor, the hint)
    state.rs      the state machine: keys in, actions and what is shown out; failures and back-off (no I/O)
    secret.rs     the password buffer: one fixed, mlock'd buffer, wiped on clear and drop, never printed
    auth.rs       the authenticator on its own thread (PAM; with the `test-auth` feature, a stand-in)
    pam.rs        PAM through its C interface: pam_start, pam_authenticate, the conversation
    scene.rs      the scene through pleamar::embed: two sheets per monitor, facts sent when they change
    theme.rs      victi.toml's appearance as the scene's theme facts (the supervisor's facts.rs, compiled in)
    clock.rs      time and date in the user's locale
  tests/e2e.rs    under a headless limen
```

## How it works

- **Surfaces.** For each monitor (up to four drawn; more get a plain dark surface), a lock surface showing the scene's plane at (k·16384, 0) (the backdrop: a dim colour with a soft light of the accent, the clock, the date), and a desynchronised subsurface over its middle showing the plane at (k·16384 + 12288, 0) (the card). The card is glass (`CardGlass` in `lib/materials.scn`); limen draws it over the backdrop below it, so the blur sees the lock's own backdrop and never the session. The card grows with the font size; its size at 11 pt is the scene's (`let card_w`, `let card_h` in lock.scn, read with `Scene::let_value`), not a constant of the program.
- **Configure.** The first configure is acked before the scene is attached. A later one with a new size is acked from scaena's render thread right before the first commit at that size (`Change::before_commit`), together with the card's new place, so no frame of the old size follows the ack (the compositor would end the client for it).
- **Keyboard.** victi-lock binds the seat's keyboard itself and turns keys into text with xkbcommon and the compositor's keymap; keys never reach the scene. Enter submits, Backspace deletes a character, Escape or Ctrl+U clears, keys repeat as the compositor says. Caps Lock and the layout's name (when the keymap has more than one) are shown.
- **Checking.** The password moves out of the field into the checker's thread (`Checker`), which wakes the loop through a pipe when PAM answers; the screen keeps drawing meanwhile. A wrong password clears the field and says so; from the third failure in a row the next try waits 5 s, doubling up to 60 s (typing is allowed, Enter is not). A PAM error ("cannot check the password") counts as a failure.
- **Memory.** The password lives in one fixed 512-byte buffer locked into memory and wiped when cleared, moved or dropped; the characters each key produced are wiped when the key is dropped; PAM's copies are freed by PAM. The process is not dumpable (`PR_SET_DUMPABLE` 0, no core files), so other processes of the user cannot read it.
- **Accessibility.** The scene is embedded, and scaena's AT-SPI bridge is for standalone scenes, so the lock is not exposed today. Written for when it is: the password field is a labelled region (`role: region`, `label: "Password"`, `agent: no`) and nothing else. The scene has no `input`, no `value:` and no count of the characters typed (the password never reaches the scene: it is in the program's locked buffer), and `scene::tests` checks that lock.scn keeps it so.
- **Settings.** `victi.toml`'s appearance (scheme, accent, font, font size, reduced motion, high contrast) is read at each lock and given to the scene as the shell's theme facts; reduced motion also settles every spring; high contrast makes the backdrop black or white, the card opaque, muted text full strength. limen's own high-contrast mode reaches the scene as `contrast.high` and draws the glass opaque too.
- **Without a scene.** If the scene cannot be opened (a broken file, no GPU), the monitors get a plain dark surface and the password is still taken and checked: a lock that cannot draw still locks and still unlocks.

## Tests

```
cargo test                                   # the state machine, the buffer, arguments, the theme, and PAM saying no
VICTI_LIMEN=…/limen/target/debug/limen VICTI_STUB_CLIENT=…/limen/target/debug/stub-client \
    cargo test --features test-auth --test e2e   # end to end; pictures in target/e2e/
```

- `auth::tests::pam_says_a_wrong_password_is_wrong` runs the real PAM with a password that is wrong on purpose, through a service that uses pam_unix alone (`VICTI_LOCK_PAM_SERVICE`, default `vlock`, which Arch has; skipped where it does not exist). No test can type a real password: success is tested with the stand-in.
- `tests/e2e.rs` (feature `test-auth`, where `VICTI_LOCK_TEST_PASSWORD` stands in for PAM; never in an installed build) starts the `limen` binary headless with a red window, runs victi-lock, types through limen's debug socket and reads the screen: locked with nothing of the window, typed dots cleared by Escape, a wrong password shown as an error, the right one unlocking (the window back); the real PAM saying no, then victi-lock killed and the session staying locked and black, and a new victi-lock taking over; the settings (light, high contrast, 16 pt, reduced motion) reaching the screen; with a fake logind on a private bus (never the system's: every lock the tests start gets a `DBUS_SYSTEM_BUS_ADDRESS` of their own), the hint set after `locked` and cleared after the unlock (by `XDG_SESSION_ID` and by pid), `loginctl lock-session` locking the daemon and `unlock-session` ignored; without a bus, the lock still locking and saying so once; a plain victi-lock with no daemon asking a stand-in for the session launcher and not locking by itself; and under limen's launcher channel (`--launcher-fd`, the test playing the launcher) a plain victi-lock failing with the reason, also after the launcher refused, while the lock program handed in as `l` locks and unlocks. It runs on software Vulkan (`VK_ICD_FILENAMES`) and on the GPU.

## Not done

- Lock before sleep is only for the daemon (a one-shot `victi-lock` is not resident to hold an inhibitor), and `lock_before_sleep` and `pam_service` of shell.toml are read at start, not live.
- Settings are read at each lock, not watched while locked.
- More than four monitors get black, not the scene.
- PAM is not timed out: a module that hangs leaves the screen saying "Checking…" (Escape does not cancel it).
