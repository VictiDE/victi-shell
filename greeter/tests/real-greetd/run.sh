#!/bin/sh
# The login screen under the real greetd, without root.
#
#   tests/real-greetd/run.sh GREETD LIMEN BINDIR [KEEP_DIR]
#
# GREETD: a greetd 0.10 binary (Arch's package: bsdtar -xf greetd-*.pkg.tar.zst
# usr/bin/greetd). LIMEN: a limen with kiosk mode, headless backend and debug
# socket (the installed /usr/bin/limen does). BINDIR: victi-greeter and
# victi-greeter-session (target/debug or target/release; a debug build finds
# the scene in the sources). Needs unprivileged user namespaces
# (`unshare -rm`), a C compiler, python3, Vulkan (lavapipe:
# VK_ICD_FILENAMES is passed on).
#
# greetd runs in a user and mount namespace of its own as that namespace's
# root (which is the calling user outside): /etc/pam.d and /run are this
# test's directories there, PAM is pam_echo (an info message), pam_exec
# (the password, `correct horse`) and pam_permit, the greeter and the
# session run as "root" (the calling user), on no VT (`vt = "none"`), limen
# headless. shim.c makes the three calls such a namespace refuses succeed
# (setgroups, initgroups, mlockall). Everything else is greetd's own code:
# its IPC, its PAM conversation, its session worker, how it starts the
# greeter and the session and what it does when either ends. drive.py then
# types on the login screen through limen's debug socket and checks what
# greetd did. Nothing outside the namespace is touched; nothing is left
# behind unless KEEP_DIR is given (the run's directory is copied there).
set -eu
[ $# -ge 3 ] || { echo "usage: run.sh GREETD LIMEN BINDIR [KEEP_DIR]" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
greetd=$(realpath "$1")
limen=$(realpath "$2")
bindir=$(realpath "$3")
keep=${4:-}
for f in "$greetd" "$limen" "$bindir/victi-greeter" "$bindir/victi-greeter-session"; do
    [ -x "$f" ] || { echo "run.sh: $f is not a program" >&2; exit 2; }
done
unshare -rm true 2>/dev/null || { echo "run.sh: no unprivileged user namespaces here" >&2; exit 2; }

w=$(mktemp -d "${TMPDIR:-/tmp}/victi-real-greetd.XXXXXX")
pid=
# shellcheck disable=SC2329 # called from the trap
cleanup() {
    # greetd's process group: greetd and the session workers that have not
    # started a session (greetd 0.10 leaves the worker of a conversation in
    # progress behind when it exits; under systemd the unit's cgroup goes
    # with it, here the group does).
    if [ -n "$pid" ]; then
        kill -TERM -- "-$pid" 2>/dev/null || true
        sleep 1
        kill -KILL -- "-$pid" 2>/dev/null || true
    fi
    if [ -n "$keep" ]; then
        mkdir -p "$keep"
        cp -r "$w"/. "$keep"/ 2>/dev/null || true
    fi
    rm -rf "$w"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

cc -shared -fPIC -O2 -o "$w/shim.so" "$here/shim.c"
mkdir -p "$w/pam.d" "$w/run" "$w/xdg" "$w/state" "$w/sessions" "$w/etc" "$w/accounts"
chmod 700 "$w/xdg" "$w/state"

cat > "$w/check-password" <<'EOF'
#!/bin/sh
# pam_exec expose_authtok: the answer on standard input, NUL-terminated.
[ "$(tr -d '\000')" = "correct horse" ]
EOF
chmod 755 "$w/check-password"

cat > "$w/pam.d/greetd" <<EOF
auth     optional pam_echo.so Welcome to the real greetd test
auth     required pam_exec.so type=auth expose_authtok quiet $w/check-password
auth     optional pam_permit.so
account  required pam_permit.so
session  required pam_permit.so
password required pam_deny.so
EOF

# The session: what it was started with, then it ends; greetd then starts
# the login screen again.
cat > "$w/session.sh" <<EOF
#!/bin/sh
env | sort > "$w/session-env.tmp"
mv "$w/session-env.tmp" "$w/session-env"
echo "the test session ran"
sleep 1
EOF
chmod 755 "$w/session.sh"
printf '[Desktop Entry]\nName=Real greetd test\nExec=%s\nType=Application\n' "$w/session.sh" > "$w/sessions/test.desktop"

# The account the greeter lists: root here (the namespace's root is the
# caller), with a uid the list takes.
printf 'root:x:1000:1000:Test Root:/root:/bin/sh\n' > "$w/passwd"
printf 'UID_MIN 1000\nUID_MAX 60000\n' > "$w/login.defs"
printf 'Section "InputClass"\n  Identifier "system-keyboard"\n  Option "XkbLayout" "us"\nEndSection\n' > "$w/kbd.conf"

vk=
[ -n "${VK_ICD_FILENAMES:-}" ] && vk="VK_ICD_FILENAMES=$VK_ICD_FILENAMES"
cat > "$w/config.toml" <<EOF
[terminal]
vt = "none"

[general]
source_profile = false
runfile = "$w/greetd.run"

[default_session]
user = "root"
command = "/usr/bin/env $vk XDG_RUNTIME_DIR=$w/xdg PATH=/usr/local/bin:/usr/bin:/bin $bindir/victi-greeter-session --backend headless --limen $limen --greeter $bindir/victi-greeter --config-dir $w/etc --keyboard-file $w/kbd.conf --limen-arg --size --limen-arg 1280x720 --limen-arg --debug-socket --limen-arg $w/debug -- --state-dir $w/state --passwd $w/passwd --login-defs $w/login.defs --accounts-dir $w/accounts --sessions-dir $w/sessions --no-power --login-shell"
EOF

# greetd in its namespace, in a process group of its own; its output (and,
# with no VT, the greeter's, which inherits it) in greetd.log.
# shellcheck disable=SC2016
setsid unshare --user --map-root-user --mount sh -c '
    mount --bind "$1/pam.d" /etc/pam.d && mount --bind "$1/run" /run &&
    exec env LD_PRELOAD="$1/shim.so" "$2" --config "$1/config.toml"' sh "$w" "$greetd" \
    > "$w/greetd.log" 2>&1 &
pid=$!
echo "greetd started (pid $pid), run directory $w"

status=0
python3 "$here/drive.py" "$w" "$pid" || status=$?
echo "--- greetd.log"
cat "$w/greetd.log"
if [ -f "$w/session-env" ]; then
    echo "--- the session's environment"
    cat "$w/session-env"
fi
[ $status -eq 0 ] && echo "REAL GREETD TEST: PASS" || echo "REAL GREETD TEST: FAIL ($status)"
exit $status
