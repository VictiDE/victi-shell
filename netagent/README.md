# The network and Bluetooth dialog

`netagent/netagent.scn` is the session's **NetworkManager secret agent** and **BlueZ's default pairing agent**: the dialog that asks for a Wi-Fi password the first time a network is joined (or again after a wrong one), for a VPN's password when the VPN asks for it every time, for an enterprise network's user name and password; and, for Bluetooth, the number a device that pairs by itself shows, its PIN, or whether a paired device that is not trusted may use a service.

It is scaena's `netagent` service (being NetworkManager's agent: `scaena/src/platform/networkmanager/agent.rs`) and `bluetooth` service with `pairing` (scaena `src/platform/bluez.rs`), drawn in the shell's look, like the polkit dialog (`polkit/`). A self-contained part: this directory and nothing else.

## What it shows

A card over a frosted scrim, on the overlay level of the output the pointer is on when it opens (`out.current`, from the supervisor, as for the polkit dialog), with the keyboard while shown:

- **A network's password.** "Wi-Fi network “Home”" (or "VPN “Office”", "Network “…”"), what is wanted, a hidden field (`secret: true`, `agent: no`): Connect (Enter) or Cancel (Escape). A wrong password: NetworkManager asks again (`REQUEST_NEW`), the card shakes, says "That did not work: the password may be wrong", and the field is empty. An enterprise network (802.1X): a user name above the password, filled with the one the connection has. A VPN: its plugin's own message ("Your token, please") when it sends one. "N more waiting" in the corner when other questions wait behind (one is shown at a time, in the order they came).
- **Bluetooth.** "Pair with Buds?" and the six digits to compare (Pair, Cancel); the digits to type on the device; a field for a PIN or a passkey; "It shows no code" for a device that asks nothing; "Keys asks for a service: Audio (A2DP)" for a paired, untrusted device (Allow, Cancel).

Pairing that Settings starts is asked in Settings' own window (BlueZ asks the agent of whoever pairs); this dialog is asked by devices that pair by themselves, and for services.

## Where a password goes

What is typed lives in the field and in one Luau string handed to `netagent.answer`; the logic prints nothing, keeps nothing, and empties the field when it sends, when it is asked again, on Cancel, when the question is withdrawn (NetworkManager's `CancelGetSecrets`: the network went, NetworkManager gave up after its two minutes), when another question comes, and when the session locks. scaena's service hands the answer to NetworkManager in its reply and wipes its own copy; its value (`ask.*`) never holds a secret, typed or kept.

Where NetworkManager keeps it is the connection's to say, as NetworkManager has it:

| The secret's flags | Kept by | So |
|---|---|---|
| `0` (the default) | NetworkManager, with the connection (system-owned) | the network is joined before anyone logs in, and by every user |
| `1`, agent-owned | the session's keyring (the Secret Service: GNOME Keyring, which the session starts), under `connection-uuid`, `setting-name`, `setting-key` as nm-applet keeps them; found there first the next time, without asking | one user's; asked again in another session |
| `2`, not saved | nobody | asked every time |

Settings makes a new connection system-owned, unless polkit's rules let the user change their own connections but not the machine's (NetworkManager's `GetPermissions`): then the connection is theirs (`connection.permissions`) and its secret agent-owned, in the keyring.

## How it runs

The supervisor keeps it as it keeps the polkit dialog (`supervisor/src/netagent.rs`, docs/architecture.md, "The network and Bluetooth dialog"):

- **Behind two switches.** `[network] agent` (NetworkManager's secret agent) and `[bluetooth] agent` (BlueZ's default pairing agent) of shell.toml, both on by default; Settings has them on its Network and Bluetooth pages. The scene runs while either is on, with only the permissions of the roles it takes: the supervisor runs a copy whose permissions line (marked `// @netagent-permissions`) leaves out `netagent` or `bluetooth`, and without the permission scaena registers no such agent.
- **In the private host** (`victi-host-private`), beside the polkit dialog, the session menu and the clipboard: it holds a password while it is typed, and takes nothing from other programs. Restarted with the host's back-off when it fails. When it leaves the host or changes its roles the host is started again after it: scaena keeps NetworkManager's agent registered for as long as its process lives.
- **Passive while another agent holds a role.** NetworkManager asks the agent registered last first, and BlueZ has one default agent, the last to ask: two would fight. The supervisor follows the names nm-applet (`org.freedesktop.network-manager-applet`), blueman-applet (`org.blueman.Applet`) and GNOME Shell (`org.gnome.Shell`) own on the session bus; while one runs the dialog leaves it that role (the log says so once, `msg status` while it lasts), and takes the role back when it goes.
- **Where the person is**: `out.current`, the output the pointer is on, as it opens.
- **Hidden while the session is locked**, its fields emptied: `session.locked`, from victi-lock through the supervisor. A question asked meanwhile waits (NetworkManager gives up after two minutes and asks again the next time).
- **`msg status`**: `network agent: NetworkManager's secret agent · bluetooth agent: BlueZ's default pairing agent` (or `off ([network] agent = false)`, `passive: nm-applet holds it`, `not registered (no NetworkManager on the bus?)`), from what the scene says of itself (`agent.network`, `agent.bluetooth`), never a field.

By hand (another session, a test): `scaena --scene /usr/share/victi/scenes/netagent/netagent.scn --no-hud`, then `scaena --say netagent text out.current OUTPUT` so it knows where to open. Without `--no-hud` scaena draws its frame-time graph under the scene (the strip at the bottom of the first pictures of this dialog: victi-settings' e2e started it without the flag); every part the supervisor runs gets `--no-hud` (`plan::tests::no_scene_shows_the_frame_graph`).

scaena keeps the agents registered for as long as the process lives: NetworkManager's again whenever NetworkManager comes back to the bus, BlueZ's default agent again whenever bluetoothd does.

## Security

| Property | How it holds |
|---|---|
| Only NetworkManager and BlueZ ask it | The agents refuse any caller that is not NetworkManager's (BlueZ's) unique name on the bus (`NotAuthorized`, `Rejected`): no program can put a question of its own on the screen. Tests: scaena `only_networkmanager_may_ask_the_agent`, `only_bluez_asks_the_agent`. |
| It cannot be opened to phish | It is shown only while a question is asked; nothing said to its socket opens it. A same-user program could `--say` a text over a field's, which the service's next word replaces (scaena `victi/security.md`, "The trust model"). |
| What is typed reaches no log | The field is `secret: true` and `agent: no`; the logic prints nothing; scaena's logic echo writes `«…»` for a secret field's text and for every key while one exists. Test: victi-settings' e2e `a_network_is_joined_through_the_dialog_and_forgotten` searches the window's and the dialog's logs, limen's state, the dialog's `describe` and every file of the session's runtime directory for the password, the wrong one included. |
| …nor what is told about the scene | A secret field gives no text and no length to `describe`, AT-SPI, `watch`; `get` and `wait` keep it as scaena's `secretfield` work does. |
| The field is emptied on every outcome | `netagent.luau`: on send, on a question asked again, on Cancel, on a new or withdrawn question, on the lock. |

## Tests

- `sh tests/check.sh`: the scene compiles; `supervisor` `netagent::tests`: the copies with one role compile too (with `SCAENA` set), the roles left to nm-applet and blueman-applet, the status line.
- `tests/e2e/run.py OUT --netagent`: the supervisor runs it against fake NetworkManager and BlueZ on the test's private system bus (scaena's `tests/fakes/netbt.py`): registered with both, a question shown on the pointer's output and hidden while locked, nm-applet's and blueman-applet's names taken on the session bus (the roles left, the host started again, the agents gone from the fakes) and let go (taken back), `[network] agent = false`.
- victi-settings `tests/e2e.rs` `a_network_is_joined_through_the_dialog_and_forgotten` (with `VICTI_SCENES` set to this checkout and `VICTI_SCAENA` to scaena's binary): this scene as the agent of a fake NetworkManager on a private system bus (`scaena/tests/fakes/netbt.py`), a password typed wrong and asked again, then right; where it went; nowhere else.
- scaena's tests of the services underneath (`src/platform/networkmanager/bus_tests.rs`, `src/platform/bluez_bus_tests.rs`).

## What only a real session shows

See victi-session's manual, "Networks and Bluetooth", for the order to try it on a machine whose network matters.
