#!/usr/bin/env bash
# Starts the Ralph loop of one worktree in its own console window, so it outlives the session that set it up:
#   powershell -Command "Start-Process 'C:\Program Files\Git\bin\bash.exe' -ArgumentList '-l','<repo>/tools/loop/run.sh','<worktree>'"
# tools/loop/README.md. Output also goes to <worktree>/.ralph/live.log.
wt="${1:?usage: run.sh <worktree path, e.g. /d/Gamedev/scrib-wt/rivers>}"
cd "$wt" || exit 1
export SCRIB_SESSION="loop-$(basename "$wt")"
ralph 2>&1 | tee -a .ralph/live.log
echo "ralph exited $? at $(date)"; read -r -p "press Enter to close"
