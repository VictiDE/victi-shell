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
trap 'rm -f "$used"' EXIT

files=$(find . -name '*.scn' -not -path '*/target/*' -not -path './.git/*' | sort)
[ -n "$files" ] || { echo "no .scn files found" >&2; exit 2; }

for f in $files; do
    if grep -q '^[[:space:]]*scene[[:space:]]' "$f"; then
        if out=$("$scaena" --check "$f" 2>&1); then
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

# The bar's surface cannot name a token, so its height is written out twice.
# Keep the two in step. The supervisor writes the configured height into the
# two lines marked @bar-height (supervisor/src/scenefile.rs): both must be marked.
marks=$(grep -c '// @bar-height' bar/bar.scn)
if [ "$marks" = 2 ]; then
    echo "ok    bar height: both surface lines carry @bar-height"
else
    echo "FAIL  bar height: $marks lines of bar/bar.scn carry @bar-height, the supervisor needs 2"
    status=1
fi
token=$(sed -n 's/^[[:space:]]*let bar_height[[:space:]]*=[[:space:]]*\([0-9][0-9]*\).*/\1/p' lib/tokens.scn)
surface=$(sed -n 's/^[[:space:]]*size:[[:space:]]*full,[[:space:]]*\([0-9][0-9]*\).*/\1/p' bar/bar.scn)
reserve=$(sed -n 's/^[[:space:]]*reserve:[[:space:]]*\([0-9][0-9]*\).*/\1/p' bar/bar.scn)
if [ "$token" = "$surface" ] && [ "$token" = "$reserve" ]; then
    echo "ok    bar height: token $token = surface $surface = reserve $reserve"
else
    echo "FAIL  bar height: token '$token', surface '$surface', reserve '$reserve' must be equal"
    status=1
fi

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

echo "$checked scene(s) checked"
exit $status
