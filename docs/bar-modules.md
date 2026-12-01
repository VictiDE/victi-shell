# Adding a bar module

A module is a part in `bar/modules/`, included by `bar/bar.scn`, with its logic (if any) in `bar/logic/` and required from `bar/bar.luau`. The bar places it: the module draws one named layout at the x the bar gives it and says how wide it is by being measured. The modules of one side share an island of glass (the earlier design's floating islands: `IslandGlass`, drawn by the bar under them, springing to their width); the bar works out each island from the modules in it. Use `bar/modules/battery.scn` (a service, no logic of its own) and `bar/modules/volume.scn` (a service, a press, the wheel) as models.

## 1. The part

`bar/modules/weather.scn`:

```
// Weather: the temperature, from … . Takes no room until it has reported.

part Weather {
    fact weather_ok = false          // the data source answered (set by the logic)
    text weather.text = ""
    text weather.tip = ""
    event weather_press ->

    // Its plate, ring and zone, the same for every module: first, so what is
    // on (lit glass) and the hover veil lie under the glyph and the words.
    group {
        move: mx[12], item_y
        show: vis[12]
        Plate(m_weather.width, item_h, weather_hit.hover, weather_hit.pressed)
        FocusRing(m_weather.width, item_h, radius_button, if(ring_at == 26, 1, 0))
        zone box weather_hit { from: 0, 0; size: m_weather.width, item_h; corner: radius_button; cursor: pointer
                               role: button; label: "Weather, {weather.text}" }
    }
    // The module itself: one layout named m_NAME, at mx[K] (K = 12 here), centred in its island.
    row m_weather {
        at: mx[12], cy
        anchor: left middle
        show: vis[12]
        gap: space_1 + 2
        align: center
        space bar_item_pad - space_1 - 2
        // a glyph from lib/icons.scn, or a new one added there
        text weather.text { size: size_small; weight: weight_medium; color: fg; family: font }
        space bar_item_pad - space_1 - 2
    }
    on press weather_hit { emit weather_press }
    on hover weather_hit for 500ms { tip_text = weather.tip; tip_x = mx[12] + m_weather.width / 2; tip_open = true }
    on leave weather_hit { tip_open = false }
}
```

Rules every module follows:

- Sizes from `lib/tokens.scn` and the bar (`item_h`, `item_y`, `cy`, `icon_s`, `bar_item_pad`), colours from the palette (`fg`, `fg_2`, `accent`, `tone_*`; not `fg_3` on an island: its clear glass leaves it under 4.5:1, which `tests/e2e/run.py --contrast` checks), text in `family: font` at `size_small`/`size_body`. Nothing hard-coded, so dark, light, high contrast and every font size work.
- Hover and press through `Plate`, and what is on (a panel it opened, a switch that is on) as `Plate`'s `selected` (lit glass); keyboard focus through `FocusRing`, a `role:` and a `label:` on every zone.
- Glyphs from `lib/icons.scn` and `lib/glyphs.scn`: Phosphor Light by name (a new one is a component there with `PhGlyph` and the glyph's code point), drawn shapes only for a glyph that shows a value as it changes.
- No room without data: its `has[K]` is false until the source has said something.
- Sheets are `popup` blocks placed at `if(top_edge, pop_y, -H - pop_m)` (a gap under a top bar's islands, a gap above a bottom one's) with `pop_m` of room for the shadow, drawn with `PopupGlass` (radius 20).

## 2. The bar

In `bar/bar.scn`:

1. The setting: `fact place.weather: off | left | center | right = off` and `fact order.weather = 0`.
2. Give it the next number K in the layout arrays (they are 12 long today: 0 to 6 the configurable modules, 7 the bell, 8 the capture mark, 9 the power button, 10 the keyboard layout, 11 the night light, configurable too) — make them one longer, and set `side[K] = pick(place.weather, 0, 1, 2, 3)`, `rank[K] = order.weather`, `has[K] = weather_ok`, `wid[K] = m_weather.width`. Every `repeat … in 0..12` over the modules becomes `0..13`. (A module that always goes at the far right, as the bell and the keyboard layout do, has `side[K] = 3` and a high fixed rank instead of shell.toml's place and order. One that has an island of its own, as the capture indicator and the power button do, gets its own `slot[K]`: see the islands in bar.scn.)
3. `include "modules/weather.scn"` with the others.
4. If it can be pressed, a keyboard stop: make `stop_x`/`stop_on` and `stop_order` one longer (`0..27`), and set `stop_x[26] = mx[K]`, `stop_on[26] = vis[K]`, and `ring_at`'s clamp `0, 26`. Enter on it emits `activate(26)`; handle it in bar.luau or with a rule (`on activate(v) while v == 26 { … }`).

## 3. The logic

`bar/logic/weather.luau`, returning a function that takes the shared `shell` table, and `require("logic/weather")(shell)` in bar.luau. A service needs its permission in bar.scn's `permissions` (listening is not commanding: `"audio"` reads, `"audio.*"` changes). Set `weather_ok` true on the first report, not when `sys.watch` returns true: a service may exist and never answer (no sound server).

Anything the shell must do outside the scene goes through `shell.request(TARGET, WORDS…)` (the `shell.req` text the supervisor follows); add the target to `Shell::bar_request` in `supervisor/src/shell.rs`.

## 4. shell.toml

The module names are victi-config's (`BarModule`): a new one needs its name added there, and then `supervisor/src/facts.rs` sends its `place.` and `order.` facts like the others (it walks `BarModule::ALL`).

## 5. Checks

Every zone that can be pressed carries a `role:` and a `label:` (they reach assistive technology; tests/e2e audits what each surface tells), the label saying what the thing is and, when it changes, what it is now (`"Network: {net.tip}"`). `sh tests/check.sh` (the part is checked through bar.scn), a look under headless limen (`tests/e2e/run.py OUT --gallery`) in dark, light, high contrast and at 16 pt, and a check in `tests/e2e/run.py` if it acts on something.
