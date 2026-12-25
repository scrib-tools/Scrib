#!/usr/bin/env bash
# Launches a scene that needs the owner's eyes (CONTRIBUTING.md "Tests and visual checks", owner 2026-11-11):
# waits until the machine is free, copies the current dev build into a private folder (so rebuilds can't
# replace or lock it, and no agent closes it), then starts it fullscreen, detached.
#
#   bash bevyrrowind/tools/owner_launch.sh scene level-flat-slopes
#   bash bevyrrowind/tools/owner_launch.sh view "Seyda Neen, Census and Excise Office" --hour 12
#
# Free means all of:
#   - no build from any project (no rustc.exe; no cargo.exe other than `cargo run`/`cargo dev`, as cargo_turn.sh);
#   - no game window already open (bevyrrowind.exe from any folder): one owner window at a time;
#   - the owner isn't in something critical: no fullscreen window in the foreground (game, video, slides),
#     no call or recording app running a session (Zoom meeting, OBS) and none of Teams/Webex/Skype focused.
#   - no other session is launching right now: a machine-wide lock (`$TEMP/bw-owner-launch.lock`, an atomic mkdir)
#     is held from this check until the game window is up, so two sessions in the same minute can't both pass
#     (2026-11-22, BG-69). A lock whose holder died is cleared.
# Prints what it waits for, once per reason. `OWNER_LAUNCH_NO_WAIT=1` checks once and exits 3 if busy.
# The dev build must exist (`cargo build -p bevyrrowind --features dev`); this script never builds.
# Muted by default (owner 2026-11-12): the game gets `--mute` (master bus silent for that run, saved volumes
# untouched) unless the check is about audio or the whole game; pass `--sound` (anywhere; the script consumes it)
# to keep sound, e.g. `owner_launch.sh --sound scene <name>`.
# The owner's sitting (owner 2026-12-03, "you're absolutely blind to whatever is happening here"):
#   1. `owner_launch.sh --brief scene <name> [CHECK-ID ...]` prints the brief from the scene's own files
#      (`tools/owner_brief.mjs`: scenes.ron, the kit, the visual-check entries, the game's key bindings) and launches
#      nothing. Paste it to the owner first: what was built, what to do, the questions.
#   2. `owner_launch.sh scene <name>` launches. It returns as soon as the window is up, whatever the caller does with
#      its output (the game never inherits the caller's pipes), and records the run in `$TEMP/bw-owner-latest`.
#   3. `node bevyrrowind/tools/owner_watch.mjs --follow` in the background: the run's timeline (kit actions, game
#      events, warnings), ending when the owner closes the window; `owner_watch.mjs` alone = the timeline so far.
set -u
# `--sound` is ours, not the game's: drop it and skip the default `--mute`.
sound=0; release=0; profiling=0; brief=0; kept=()
for a in "$@"; do case "$a" in --sound) sound=1 ;; --release) release=1 ;; --profiling) profiling=1 ;; --brief) brief=1 ;; *) kept+=("$a") ;; esac; done
if [ "$brief" = 1 ]; then
    [ "${kept[0]:-}" = scene ] || { echo "owner_launch: --brief takes: scene <name> [CHECK-ID ...]"; exit 2; }
    exec node "$(dirname "$0")/owner_brief.mjs" "${kept[@]:1}"
fi
# Only `scene` and `view` take `--mute` (clip-preview has no audio and rejects it).
case "${kept[0]:-}" in scene|view) [ "$sound" = 1 ] || kept+=("--mute") ;; esac
# A real place looked at by the owner: the letter keys for weather and clock work there as in a test scene (BG-394).
[ "${kept[0]:-}" != view ] || kept+=("--set" "mw.dev.letter_keys=true")
set -- "${kept[@]}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"   # bevyrrowind/, the game's working dir
# The build of the checkout this script runs from (the workspace `target`; here a junction to its own build folder,
# main tree or `worktree.sh` checkout), so a worktree launches its own build, never main's.
TARGET="$ROOT/../target/debug"
# `--release` (ours, consumed like `--sound`): the release build instead, for honest perf numbers (F3 panel checks);
# it must exist (`cargo build --release -p bevyrrowind`).
[ "$release" = 1 ] && TARGET="$ROOT/../target/release"
# `--profiling` (ours): the profiling build (release + debug info, the exe perf suites measure, DLSS if built with it).
[ "$profiling" = 1 ] && TARGET="$ROOT/../target/profiling"

build_busy() {
    tasklist 2>/dev/null | grep -qiE '^rustc\.exe' && return 0
    tasklist 2>/dev/null | grep -qiE '^cargo\.exe' || return 1
    powershell -NoProfile -Command "Get-CimInstance Win32_Process -Filter \"Name='cargo.exe'\" | ForEach-Object { \$_.CommandLine }" 2>/dev/null \
        | tr -d '\r' | sed -E 's/^("[^"]*"|[^ ]*)//' \
        | awk '{ s = ""; for (i = 1; i <= NF; i++) if ($i !~ /^[-+]/) { s = $i; break } print s }' \
        | grep -qvxE 'run|dev'
}
# A game window = a bevyrrowind.exe that isn't a headless subcommand (an agent's `bake`, `info`, ...).
game_open() {
    tasklist 2>/dev/null | grep -qiE '^bevyrrowind\.exe' || return 1
    powershell -NoProfile -Command "Get-CimInstance Win32_Process -Filter \"Name='bevyrrowind.exe'\" | ForEach-Object { \$_.CommandLine }" 2>/dev/null \
        | tr -d '\r' | grep -qvE '[[:space:]](bake|info|mods|census|clip-preview --export)([[:space:]]|$)'
}
# Prints a reason when the owner looks busy, nothing otherwise.
owner_busy() {
    powershell -NoProfile -Command '
Add-Type @"
using System; using System.Runtime.InteropServices;
public struct R { public int L, T, Rt, B; }
public static class W {
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
}
"@
Add-Type -AssemblyName System.Windows.Forms
$h = [W]::GetForegroundWindow(); $r = New-Object R; [void][W]::GetWindowRect($h, [ref]$r)
$p = 0; [void][W]::GetWindowThreadProcessId($h, [ref]$p); $name = (Get-Process -Id $p -ErrorAction SilentlyContinue).ProcessName
$s = [System.Windows.Forms.Screen]::FromHandle($h).Bounds
$shell = @("explorer", "ShellExperienceHost", "SearchHost", "StartMenuExperienceHost", "LockApp")
if ($r.L -le $s.Left -and $r.T -le $s.Top -and $r.Rt -ge $s.Right -and $r.B -ge $s.Bottom -and $shell -notcontains $name) { "fullscreen $name in front"; exit }
if (Get-Process -Name CptHost, obs64, obs32 -ErrorAction SilentlyContinue) { "a meeting or recording is running"; exit }
if (@("Teams", "ms-teams", "Zoom", "CiscoCollabHost", "webexmta", "Skype") -contains $name) { "$name in front" }
' 2>/dev/null | tr -d '\r'
}

# Owner away (owner 2026-11-11): while <repo>/.sessions/OWNER-AWAY exists, nothing launches; park the visual check
# ("awaiting owner" entry in docs/visual-checks) instead. Exit 5.
# `.sessions/` lives only in the main checkout: from a worktree, find it through git's common dir.
main_root="$(cd "$(git -C "$ROOT" rev-parse --path-format=absolute --git-common-dir 2>/dev/null)/.." 2>/dev/null && pwd)" || main_root="$ROOT/.."
away="$main_root/.sessions/OWNER-AWAY"
if [ -f "$away" ]; then
    echo "owner_launch: owner away, not launching. Park the check: $(head -1 "$away")"
    exit 5
fi

# One launcher at a time across sessions and checkouts. mkdir is atomic, so only one caller gets the lock; the
# holder writes its pid. A lock left by a dead launcher (killed shell) is cleared, a live one is waited for.
LOCK="$TEMP/bw-owner-launch.lock"
have_lock=0
# The Windows pid (any shell, any MSYS runtime can check it with tasklist), MSYS $$ as a fallback.
my_pid="$(cat /proc/$$/winpid 2>/dev/null || echo $$)"
pid_alive() { tasklist //FI "PID eq $1" //NH 2>/dev/null | grep -qw "$1"; }
take_lock() {
    if mkdir "$LOCK" 2>/dev/null; then echo "$my_pid" > "$LOCK/pid"; have_lock=1; return 0; fi
    local pid; pid="$(cat "$LOCK/pid" 2>/dev/null)"
    # No pid yet = the holder is between mkdir and the write: treat as live.
    if [ -n "$pid" ] && ! pid_alive "$pid"; then
        rm -rf "$LOCK"
        mkdir "$LOCK" 2>/dev/null && { echo "$my_pid" > "$LOCK/pid"; have_lock=1; return 0; }
    fi
    return 1
}
drop_lock() { [ "$have_lock" = 1 ] && rm -rf "$LOCK"; have_lock=0; }
trap drop_lock EXIT

said=""
note() { [ "$said" = "$1" ] || { echo "owner_launch: waiting: $1"; said="$1"; }; }
while :; do
    if ! take_lock; then why="another session is launching a scene (pid $(cat "$LOCK/pid" 2>/dev/null))"
    elif build_busy; then why="a build is running"
    elif game_open; then why="a game window is already open"
    else why="$(owner_busy)"; fi
    [ -z "$why" ] && break
    drop_lock
    [ "${OWNER_LAUNCH_NO_WAIT:-}" = 1 ] && { echo "owner_launch: busy: $why"; exit 3; }
    note "$why"; sleep 15
done

[ -f "$TARGET/bevyrrowind.exe" ] || { echo "owner_launch: no build at $TARGET"; exit 2; }
# Seconds in the name: two launches in one minute (a relaunch) never share a folder (the exe there may be running).
dir="$TEMP/bw-owner-$(date +%Y-%m-%d-%H%M%S)"
mkdir -p "$dir"
cp "$TARGET/bevyrrowind.exe" "$dir/" || exit 2
dylib="$(grep -ao 'bevy_dylib-[0-9a-f]\{16\}' "$TARGET/bevyrrowind.exe" | head -1)"
[ -n "$dylib" ] && cp "$TARGET/deps/$dylib.dll" "$dir/"
cp "$(rustc --print sysroot)"/bin/std-*.dll "$dir/" 2>/dev/null
[ -d "$TARGET/dlss" ] && cp -r "$TARGET/dlss" "$dir/"
log="$dir/last.log"
# Bake first, with the very exe the owner will run (2026-11-11: a scene showed only capsules because the mesh cache
# on disk was an older .sfmesh format than the build). A no-op when the store is current (~2 s); a stale store is
# rebaked, which the scene needs anyway. A failed bake means no launch. The caller's env passes through.
echo "owner_launch: checking the bake (no-op when current)"
if ! ( cd "$ROOT" && "$dir/bevyrrowind.exe" bake ) > "$dir/bake.log" 2>&1; then
    echo "owner_launch: bake failed, not launching (log $(cygpath -w "$dir/bake.log"))"
    tail -5 "$dir/bake.log"
    exit 4
fi
# The command the owner can rerun, then the launch itself, detached so this script returns.
args=""; for a in "$@"; do args="$args \"$a\""; done
printf '@echo off\r\ncd /d "%s"\r\n"%%~dp0bevyrrowind.exe"%s > "%%~dp0last.log" 2>&1\r\n' "$(cygpath -w "$ROOT")" "$args" > "$dir/run.cmd"
# No handle of ours reaches the game: a caller that pipes this script (`| tail`) would otherwise wait until the owner
# closes the window (2026-12-03: two launch calls looked stuck, were cancelled, and both scenes opened).
cmd //c start "" "$(cygpath -w "$dir/run.cmd")" </dev/null >/dev/null 2>&1
printf '%s\n%s\n' "$(cygpath -w "$dir")" "$*" > "$TEMP/bw-owner-latest"
# Keep the lock until the window's process is visible to the next caller's game_open (at most ~60 s).
for _ in $(seq 1 30); do game_open && break; sleep 2; done
drop_lock
echo "owner_launch: started $* from $(cygpath -w "$dir") (log $(cygpath -w "$log"))"
echo "owner_launch: watch it: node bevyrrowind/tools/owner_watch.mjs --follow (in the background; ends when the window closes)"
if [ "${1:-}" = scene ] && ! node "$(dirname "$0")/owner_brief.mjs" "$2" --all > /dev/null 2>&1; then
    echo "owner_launch: WARNING: scene $2 names a game key as a test key (node bevyrrowind/tools/owner_brief.mjs $2 --all)"
fi
