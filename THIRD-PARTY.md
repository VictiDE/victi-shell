# Third-party material in victi-shell

victi-shell is GPL-3.0 (`LICENSE`). It ships one piece of other people's
work, each under its own licence:

| What | Where | Licence | From |
|---|---|---|---|
| Iris's colour scheme generator, translated to Rust | `supervisor/src/palette.rs` (`victi-shell palette`) | MIT, `supervisor/src/palette.LICENSE-iris.txt` (Copyright (c) 2024, the Iris authors) | [Harman1307/iris](https://github.com/Harman1307/iris), the AUR's `iris-colors` 0.1.1, `iris/generator.py`, SHA-256 `b550efb9313499e20c1de1caa710efc9b250ef42fbd8753d1d522f64a342a449` |
| Phosphor Icons, Light weight (font) | `lib/fonts/Phosphor-Light.ttf` | MIT, `lib/fonts/Phosphor-Light.LICENSE.txt` (Copyright (c) 2020-2021 Phosphor Icons) | [phosphor-icons/web](https://github.com/phosphor-icons/web) at commit `70854726d7bd82ae21f0dc81b5b5c35240a77066`, `src/light/Phosphor-Light.ttf`, SHA-256 `a10ef7a0631da04626fca2eab921d14b391749fddfa3465749368f21b28fd46c` |

The font is the shell's icon set (lib/icons.scn and lib/glyphs.scn name its
glyphs by code point). It is installed with the scenes
(`share/victi/scenes/lib/fonts/`), its licence file beside it; the Arch
package also puts the licence at
`/usr/share/licenses/victi-shell/THIRD-PARTY-phosphor-icons.txt`.

The palette generator is a translation of Iris's Python (its constants and
steps), not a copy of its files; its notice is in the source file's header
and beside it, and the Arch package puts it at
`/usr/share/licenses/victi-shell/THIRD-PARTY-iris.txt`.

To update the font, take both files from the same commit of phosphor-icons/web,
and change the commit and the hash here.
