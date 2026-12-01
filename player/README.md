# The player

A full-screen media player: what plays now, over its own cover blurred, on
the output the person is on. `player.scn` draws it, `player.luau` is its
logic (opening and closing, the media commands, the cover's two slots, the
lyrics), `logic/core.luau` the sums and decisions the supervisor's tests run
on their own.

## Opening it

- `victi-shell msg player [toggle|open|close]`, bound by default to
  `Super+Alt+M` and to the media key (`XF86AudioMedia`) some keyboards have.
- `victi-shell msg player toggle|open OUTPUT` opens it on that output: what a
  bar's now-playing element should send (`text out.here OUTPUT`, `emit
  toggle_here`, as the bar's power button does for the session menu).
- It opens where the pointer is (`out.current`, said by the supervisor just
  before the order) and stays on that output while it is open: an order to
  open it again from elsewhere does not move it. It is an overlay layer
  covering the whole output (over the bar), and takes the keyboard while
  open. With nothing to play for 4 s it closes itself.
- `[player] enabled = false` in shell.toml: it does not run.

## What it shows

Modelled on the earlier design's full-screen player (by decision
the player keeps its own look, not the shell's glass):

- the backdrop: the cover twice, small and stretched, blurred, one turned
  round, drifting against each other while it plays, under a veil of the
  backdrop's colour that is deeper at the top and the bottom so the words
  read; with no cover, a soft light of the colour instead;
- the cover (rounded, a glow of its colour under it; stepping back a little
  when paused), or a plate with a note when there is none; a new cover fades
  in over the last one;
- the title (two lines at most), the artist, the album;
- the progress as a wave in the cover's colour (`media.art_color`, the
  accent where a cover has none of its own): a sine that travels while it
  plays and lies flat when paused, a faint track after it and a knob where
  the song is; the time gone and the time left;
- shuffle, previous, play or pause (round, on the accent), next, loop (with a
  1 when it loops one track); the player's own volume;
- with several players, a chip for each (`media.choose`);
- along the bottom, the spectrum of what plays (`audio.spectrum`) as one soft
  outline in the cover's colour, low notes in the middle;
- with `[player] lyrics` on, the lyrics beside the block (wide screens) or
  under it (tall ones): timed ones scroll with the song, the line being sung
  large two fifths of the way down and the others smaller and fainter the
  further they are, faded towards the column's ends; a press on a line goes
  to it. Untimed ones are a column to scroll (wheel, ↑ ↓).

Graceful states: nothing playing ("Nothing playing", then it closes); no
cover; a cover with no colour of its own (grey, black and white); a player
that cannot seek (no knob, the line cannot be pressed, ← → do nothing) or
cannot be controlled (shuffle, loop and volume dimmed); an http(s) cover
while scaena fetches it (no cover until then).

## Keys

Space plays and pauses, ← → seek 5 s, N and P the next and the previous
track, S shuffle, R loop, ↑ ↓ the player's volume a step (or scroll lyrics
that are not timed), Tab and Shift+Tab the next or the previous player,
Escape closes.

## Lyrics

Off by default (`[player] lyrics = false`:
what goes to the internet is opt-in). With it on, the player asks the
supervisor for the lyrics of what plays (`player.req`, "SEQ lyrics JSON"
with the artist, title, album and length only) while it is shown; the
supervisor fetches them from lrclib.net (`supervisor/src/lyrics.rs`: curl,
5 s to connect, 8 s a question, three questions at most, kept in
`~/.cache/victi-shell/lyrics`) and answers `text lyrics.data`. With it off
the supervisor answers "off" and fetches nothing; the scene has no
permission to run anything and could not either.

## Motion, contrast, sizes

- Springs and durations of the design language, by the shared tokens' names
  (`dur_fast`, `dur_std`, `dur_emph`): the entrance is one run of 760 ms
  (twice the emphasized 380), the backdrop, the block and the lyrics each
  eased out of their part of it; out in `dur_std`; the colour eases over
  `dur_std`, the pause over `dur_emph`, the knob over `dur_fast`. With reduced motion every
  spring is a cut, the wave lies flat and nothing drifts.
- High contrast: a plain backdrop, no washes and no spectrum, outlined
  buttons, the text colour for the wave.
- Type from the shared sizes (`size_heading`, `size_title`, `size_small`…)
  grown for a screen read from across the room; the layout unit follows the
  font size (`ui`).

## Not here

No logo or branding of any kind. The glyphs are drawn shapes of its own,
not an icon font. Video is not shown (scaena has no video surface). The
pin to one screen of the earlier design is how it always behaves while open; there
is no setting to keep it on one output between openings.
