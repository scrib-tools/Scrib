#!/usr/bin/env bash
# May an unattended session open a game window or bench now? Exit 0: yes. Exit 1: prints why not.
#   bash tools/loop/window_ok.sh          a game window: the owner is not busy
#   bash tools/loop/window_ok.sh bench    a bench: also mains power, no build, no other game, and nobody at the
#                                         keyboard for 2 minutes (a bench window that loses the focus is thrown away)
set -u
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
# The same test of a busy owner as owner_launch.sh, read from there so there is one copy.
eval "$(awk '/^owner_busy\(\) \{/{on=1} on{print} on&&/tr -d/{last=1} last&&/^\}/{exit}' "$root/bevyrrowind/tools/owner_launch.sh")"
declare -F owner_busy > /dev/null || { echo "owner_busy not found in owner_launch.sh"; exit 1; }
why="$(owner_busy)"; [ -n "$why" ] && { echo "owner busy: $why"; exit 1; }
[ "${1:-}" = bench ] || exit 0
mains="$(powershell -NoProfile -Command '(Get-CimInstance -Namespace root\wmi -ClassName BatteryStatus | Select-Object -First 1).PowerOnline' | tr -d '\r')"
[ "$mains" = True ] || { echo "on battery: a bench would not be comparable"; exit 1; }
idle="$(powershell -NoProfile -Command 'Add-Type @"
using System; using System.Runtime.InteropServices;
public struct LI { public uint cb; public uint t; }
public static class I { [DllImport("user32.dll")] public static extern bool GetLastInputInfo(ref LI i); }
"@
$i = New-Object LI; $i.cb = 8; [void][I]::GetLastInputInfo([ref]$i); [int](([uint32][Environment]::TickCount - $i.t) / 1000)' 2>/dev/null | tr -d '\r')"
[ "${idle:-0}" -ge "${IDLE_S:-120}" ] || { echo "someone used the keyboard or mouse ${idle:-?} s ago"; exit 1; }
tasks="$(tasklist 2>/dev/null)"
grep -qiE '^(rustc|link|bevyrrowind)\.exe' <<< "$tasks" && { echo "a build or a game is running"; exit 1; }
exit 0
