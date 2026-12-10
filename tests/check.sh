#!/bin/sh
# Runs `scaena --check` on every .scn file of the repository and fails if any
# of them fails.
#
#   SCAENA=/path/to/scaena sh tests/check.sh      (default: `scaena` on PATH)
#
# Scenes are checked directly. A library or a part cannot be opened on its own,
# so those are checked through the scenes that import them; a library or part
# that no scene uses is reported as a failure, because nothing checks it.
set -u
cd "$(dirname "$0")/.." || exit 2
scaena=${SCAENA:-scaena}
status=0
checked=0
used=$(mktemp)

files=$(find . -name '*.scn' -not -path '*/target/*' -not -path './.git/*' | sort)
[ -n "$files" ] || { echo "no .scn files found" >&2; exit 2; }

faces=$(mktemp -d)
trap 'rm -f "$used"; rm -rf "$faces"' EXIT

for f in $files; do
    if grep -q '^[[:space:]]*scene[[:space:]]' "$f"; then
        target=$f
        case $f in
        ./looks/*/*/*.scn)
            # A look's face is compiled beside the shell's lib/, in a copy
            # (lock/src/faceshow.rs), and a look's part runs in the look's
            # tree, its folder beside lib/ (supervisor/src/looks.rs): both
            # are checked the same way.
            look=$(echo "$f" | cut -d/ -f3)
            part=$(echo "$f" | cut -d/ -f4)
            if [ ! -d "$faces/$look/$part" ]; then
                mkdir -p "$faces/$look"
                cp -R "looks/$look/$part" "$faces/$look/$part"
                [ -e "$faces/$look/lib" ] || ln -s "$PWD/lib" "$faces/$look/lib"
            fi
            target="$faces/$look/$part/$(basename "$f")"
            ;;
        esac
        if out=$("$scaena" --check "$target" 2>&1); then
            echo "ok    $f"
        else
            echo "FAIL  $f"
            echo "$out" | sed 's/^/      /'
            status=1
        fi
        checked=$((checked + 1))
        # Remember every file this one pulls in, by its base name.
        grep -h -o '\(import\|include\)[[:space:]]*"[^"]*"' "$f" | sed 's/.*"\(.*\)"/\1/' >>"$used"
    fi
done

for f in $files; do
    if ! grep -q '^[[:space:]]*scene[[:space:]]' "$f"; then
        if grep -q "$(basename "$f")" "$used"; then
            echo "ok    $f (through the scenes that use it)"
        else
            echo "FAIL  $f (no scene uses it, so nothing checks it)"
            status=1
        fi
    fi
done

# The bar's surface cannot name a token, so the room it keeps is written out
# in its `reserve:`. Keep the two in step. The supervisor writes the
# configured room into the line marked @bar-height (supervisor/src/scenefile.rs):
# the `reserve:` line must be marked (the surface is the whole monitor).
marks=$(grep -c 'reserve:.*// @bar-height' bar/bar.scn)
if [ "$marks" = 1 ]; then
    echo "ok    bar height: the surface's reserve carries @bar-height"
else
    echo "FAIL  bar height: $marks reserve lines of bar/bar.scn carry @bar-height, the supervisor needs 1"
    status=1
fi
token=$(sed -n 's/^[[:space:]]*let bar_height[[:space:]]*=[[:space:]]*\([0-9][0-9]*\).*/\1/p' lib/tokens.scn)
reserve=$(sed -n 's/^[[:space:]]*reserve:[[:space:]]*\([0-9][0-9]*\).*/\1/p' bar/bar.scn)
if [ "$token" = "$reserve" ]; then
    echo "ok    bar height: token $token = reserve $reserve"
else
    echo "FAIL  bar height: token '$token', reserve '$reserve' must be equal"
    status=1
fi

# A look's own bar keeps its room the same way: its `reserve:` line is
# marked once, and the room it says is its islands' 30 px and twice its
# `island_gap` (the token as the look sets it, else the shell's).
for scene in looks/*/bar/bar.scn; do
    [ -f "$scene" ] || continue
    look=$(echo "$scene" | cut -d/ -f2)
    marks=$(grep -c 'reserve:.*// @bar-height' "$scene")
    gap=$(sed -n 's/^island_gap[[:space:]]*=[[:space:]]*\([0-9][0-9]*\).*/\1/p' "looks/$look/look.toml")
    [ -n "$gap" ] || gap=$(sed -n 's/^[[:space:]]*let island_gap[[:space:]]*=[[:space:]]*\([0-9][0-9]*\).*/\1/p' lib/tokens.scn)
    reserve=$(sed -n 's/^[[:space:]]*reserve:[[:space:]]*\([0-9][0-9]*\).*/\1/p' "$scene")
    if [ "$marks" = 1 ] && [ "$reserve" = $((30 + 2 * gap)) ]; then
        echo "ok    $look's bar: its reserve ($reserve) carries @bar-height and is 30 + 2 × $gap"
    else
        echo "FAIL  $look's bar: $marks reserve lines carry @bar-height (1 needed), reserve '$reserve' should be 30 + 2 × $gap"
        status=1
    fi
done

# The dock's surface and its icons' size take plain numbers too: the
# supervisor writes its sizes into the lines marked @dock-height,
# @dock-reserve and @dock-icon (supervisor/src/scenefile.rs, `with_dock_sizes`),
# one each.
for mark in dock-height dock-reserve dock-icon; do
    n=$(grep -c "// @$mark" dock/dock.scn)
    if [ "$n" = 1 ]; then
        echo "ok    dock: one line carries @$mark"
    else
        echo "FAIL  dock: $n lines of dock/dock.scn carry @$mark, the supervisor needs 1"
        status=1
    fi
done

# The player's spectrum: the supervisor writes [player] bands into the line
# marked @player-bands and, with the spectrum off, takes out the two lines
# marked @player-spectrum (`with_player`). Its scene is checked as it is
# above (with the spectrum); here also without it, as the supervisor runs it
# then.
n=$(grep -v '^[[:space:]]*//' player/player.scn | grep -c '// @player-bands')
m=$(grep -v '^[[:space:]]*//' player/player.scn | grep -c '// @player-spectrum')
if [ "$n" = 1 ] && [ "$m" = 2 ]; then
    echo "ok    player: one line carries @player-bands, two @player-spectrum"
else
    echo "FAIL  player: $n lines carry @player-bands (1 needed), $m @player-spectrum (2 needed)"
    status=1
fi
quiet=player/.player-quiet.scn
sed -e '/@player-spectrum/s/, "audio.spectrum"//' -e '/^[[:space:]]*service audio.spectrum.*@player-spectrum/s/^/\/\/ /' \
    -e 's/max 24 { level: number }/max 8 { level: number }/' player/player.scn > "$quiet"
if out=$("$scaena" --check "$quiet" 2>&1); then
    echo "ok    player without the spectrum, with 8 bands"
else
    echo "FAIL  player without the spectrum, with 8 bands"
    printf '%s\n' "$out" | sed 's/^/      /'
    status=1
fi
rm -f "$quiet"

# Only the polkit dialog may be the session's polkit agent: no other scene
# declares the service or a permission for it (polkit/README.md, "Security").
# shellcheck disable=SC2086 # one word per file, as in the loops above
holders=$(grep -l -E '^[^/]*(service[[:space:]]+polkit\b|"polkit"|"polkit\.)' $files 2>/dev/null | tr '\n' ' ')
if [ "$holders" = "./polkit/polkit.scn " ]; then
    echo "ok    polkit: only polkit/polkit.scn declares the polkit service"
else
    echo "FAIL  polkit: the scenes that declare the polkit service are '$holders'; only ./polkit/polkit.scn may"
    status=1
fi

# A part hears in its logic only the events its scenes declare with `->`
# (scaena: the others stay in the scene): every `on("NAME", …)` of a part's
# logic needs `event NAME ->` in that part's scenes; a look's parts, and
# VictiDE's own (`frame` and `key` are scaena's own, not declared).
for part in looks/*/*/ bar/ clipboard/ dock/ launcher/ netagent/ notifications/ osd/ player/ plugpop/ polkit/ screenshot/ session/ wallpaper/ widgets/; do
    [ -n "$(find "$part" -maxdepth 2 -name '*.luau' 2>/dev/null | head -n 1)" ] || continue
    names=$(grep -rhoE 'on\("[a-z_0-9]+"' --include='*.luau' "$part" | sed 's/on("//; s/"//' | sort -u)
    missing=""
    for n in $names; do
        case "$n" in frame | key) continue ;; esac
        grep -rqE "^[[:space:]]*event $n([[:space:]]*\(.*\))?[[:space:]]*->" --include='*.scn' "$part" || missing="$missing $n"
    done
    if [ -z "$missing" ]; then
        echo "ok    ${part%/}: every event its logic hears is declared with ->"
    else
        echo "FAIL  ${part%/}: its logic listens to events its scenes keep to themselves (declare them with ->):$missing"
        status=1
    fi
done

# A zone's name says which zone a press or an agent means: within one part
# of a look (its scene and the files it includes) no two zones share one.
for part in looks/*/*/; do
    dups=$(cat "$part"*.scn "$part"parts/*.scn 2>/dev/null | grep -oE 'zone[[:space:]]+(box|circle|path)[[:space:]]+[a-z_0-9]+' |
        awk '{print $3}' | sort | uniq -d | tr '\n' ' ')
    if [ -z "$dups" ]; then
        echo "ok    ${part%/}: its zones' names are its own"
    else
        echo "FAIL  ${part%/}: zone names used twice: $dups"
        status=1
    fi
done

echo "$checked scene(s) checked"
exit $status
