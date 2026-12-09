# Desktop widgets

Small plates of glass on the desktop, under every window and over the
wallpaper (layer-shell's bottom level), on the earlier design's grid: cells of 72
logical pixels with 16 between two, in four sizes (S 2 × 2, M 4 × 2, L
4 × 4, XL 6 × 4). Modelled on the widgets of an earlier shell design,
by design and not by code; none of its branding.

| | |
|---|---|
| `widgets.scn` | the scene of one output: its surface, the facts the supervisor says, the edit mode's backdrop and keys, every part (only the needed ones are left in the copy each output runs) |
| `widgets.luau` | the logic: the layout into each type's model, the edit mode's requests, what a few widgets work out (the month's grid, the moon's phase, the monitor's histories, the network's throughput, a note's text, the shortcuts' programs) |
| `lib/frame.scn` | what every widget shares: its glass (`WidgetGlass`), the frame that places, moves, sizes and removes it (`Frame`), a heading, a meter |
| `lib/ring.wgsl`, `lib/moon.wgsl` | the system widget's rings, the moon's lit part |
| `data/*.scn` | one per service the widgets listen to, its declarations once (`clock`, `seconds`, `media`, `audio`, `spectrum`, `battery`, `network`, `bluetooth`, `system`, `disks`, `processes`) |
| `types/*.scn` | one part per type, each drawing its widgets inside `Frame(c) { … }` |
| `gallery.scn` | the edit mode's sheet: the types to add, and Done |

## The widgets

| Type | Shows | Sizes | Its data |
|---|---|---|---|
| `clock` | the time, the date (`date`), the seconds (`seconds`) | S M L | `clock`; `clock.seconds` only with `seconds` |
| `analog` | a dial, the hands, a second hand (`seconds`) | S L | the same |
| `calendar` | the month, weeks from Monday (`monday`) or Sunday; small: today's date | S L | `clock` |
| `moon` | the moon tonight and its phase's name | S | `clock` |
| `media` | the cover, title, artist, progress, previous/play/next, the full-screen player (`victi-shell msg player open`, where the shell has one) | M L | `media` |
| `visualizer` | what plays, in bars, in the cover's colour, mirrored (`mirror`) | M L XL | `audio.spectrum` (its own permission), `media` |
| `volume` | the speaker's level; a press mutes, the wheel changes it | S | `audio` |
| `battery` | the battery, charging or not; "No battery" | S M | `battery` |
| `network` | Wi-Fi with its strength, wired, offline; its name | S M | `network` |
| `devices` | Bluetooth devices that say their battery | M L | `bluetooth` |
| `notifications` | how many wait; a press: do not disturb | S | the supervisor (the bell's) |
| `workspaces` | this output's workspaces; a press shows one | M L | the supervisor (the bar's share of metator) |
| `keyboard` | the layout; a press, the next | S | the supervisor (metator's keyboard) |
| `nightlight` | on or off; a press switches | S | the supervisor (the night light) |
| `note` | a few words, kept in the scene's folder | S M L | `files` |
| `shortcuts` | programs to start (`apps`: desktop ids; else the dock's kept ones) | S M | `apps` |
| `system` | processor, memory, temperature as rings; large: swap, graphics card, load, uptime | S M L | scaena's `system` |
| `monitor` | processor and memory over the last 90 s, and the network | M L XL | `system` (the logic keeps the history) |
| `netspeed` | down and up now, and over 90 s | S M | `system` |
| `disks` | each real file system, how full | M L | scaena's `system.disks` |
| `processes` | the busiest names (`count` of them) | M L | scaena's `system.processes` (its own permission) |
| `weather` | the weather, once allowed with a typed place; "Weather is off" until then | S M | the supervisor (Open-Meteo through curl) |
| `plugin:ID` | what an enabled plugin draws, in the kit's blocks (`lib/kit.scn`); its state while it does not run. The gallery lists the enabled plugins that have a widget | S M L | the supervisor (`text plugins.widgets`, `supervisor/src/plugins`) |

A type this version does not know (`types/missing.scn`) is a plate that
says so and can be removed; shell.toml keeps it.

## What runs, and what it costs

The supervisor (`supervisor/src/widgets.rs`, `supervisor/src/shell/desk.rs`)
runs this scene on an output only while `[widgets] enabled` and the output
has widgets, or while the edit mode is on, from a copy of this folder in
which only the parts of its widgets are left in (the lines marked
`// @widget NAME` and `// @data NAME`) and only their permissions asked
for (`// @widgets-permissions`). So an output with a clock listens to the
clock alone, and to the seconds only while a clock there shows them; a new
type on an output starts its scene again.

A full-screen window over the output (`wid.covered`, from metator's
windows as the dock reads them) closes the surface: scaena reads a service
only for a scene that shows something, so the seconds, the spectrum and the
machine's figures stop with it (the clock's minute goes on). A monitor
that is off gets no frames, and scaena stops reading for it the same way.
No widget has a timer of its own.

## The edit mode

`victi-shell msg widgets edit|done|toggle`, Settings' **Edit the desktop**,
or a right-click on a widget. The surface rises to the top level, over the windows, the
desktop dims and shows its cells, each widget can be carried (a ghost shows
the grid's place as it goes; let go, the supervisor lines it up with its
neighbours and keeps it on the output), sized (the letter, top left) and
removed (the cross); the sheet at the foot adds one (at the first free
place below the bar). Tab, the arrows (Shift: a cell), S, Delete, Escape.

## Saved

`[[widgets.item]]` in shell.toml, written by the supervisor with
`toml_edit` as the dock writes `[dock] pinned` (comments and every other
table kept, checked by victi-config before it is written, beside the file
and renamed over it). Each item's `output` is the monitor's make and model
(with its connector when two of one kind are plugged in): it follows the
monitor to another connector. A note's text is the scene's own file,
`note-ID.txt`.

## Tests

`sh tests/check.sh` checks the scene whole; `cd supervisor && VICTI_SCAENA_CHECK=…/scaena cargo test`
checks the copy of every type alone (no part leans on another's
declarations), the layout's maths, the identities, the file's edits and
the weather's questions and answers; `tests/e2e/run.py OUT --widgets` the
whole of it under headless limen.

## Later

Not in this first cut, from the earlier design's forty: world clocks (`run("date")` with
`TZ`), timer, stopwatch, countdown, to-do, habits (logic and `files`),
quick toggles (Wi-Fi, Bluetooth, do not disturb, stay awake), mixer
(`audio.apps`), app folder, quote, sun and air quality (Open-Meteo, as the
weather, opt-in), headlines (RSS: no XML reader in the logic), network
info, updates, Steam games, screen time, colour history, and the custom
script and QML widgets (a scene plug-in would be VictiDE's equivalent).
The graphics card is the large system widget's row rather than a widget of
its own.

**Folders outside the scene's own**: the photo frame, the
screenshots, the wallpapers and the agenda (`.ics`) need to list a folder
and read its files, which a scene cannot (`files` is its own folder only;
an `image` loads any path it is given, but nothing can list one). The
design that keeps the scene confined: the supervisor lists the folder a
setting names (`[widgets.photos] folder`, the screenshot folder it knows
already, `[widgets.agenda] calendars`) and sends the scene what it may
show (a JSON list of paths, or the next events read from the `.ics` files
by the supervisor), so no scene gains a permission to read the home
directory; a folder is read only while such a widget is shown, and only
the one written in shell.toml, never found by itself. A scaena service
(`folder:NAME` granted per folder) would be the alternative if other
scenes than the shell's need it.
