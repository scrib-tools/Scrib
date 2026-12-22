#!/usr/bin/env bash
# Unattended relay: one fresh `claude -p` session after another in the main checkout, one at a time, until the STOP file
# exists or the end time passes. State is in .sessions/night/ (untracked): PROMPT.md, AUDIT_PROMPT.md, PLAN.md, HANDOFF.md.
#   Start-Process 'C:\Program Files\Git\bin\bash.exe' -ArgumentList '-l','/d/Gamedev/Bevyrrowind/tools/loop/night.sh'
# Stop after the running session: touch .sessions/night/STOP. A step-back audit runs every AUDIT_EVERY work sessions, or
# next when a session leaves .sessions/night/AUDIT. tools/loop/README.md "The overnight relay".
# A second relay that only reads: NIGHT_DIR=.sessions/scout NIGHT_READ_ONLY=1. End at a date: NIGHT_END="2026-12-24 22:00".
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/../.." || exit 1
N="${NIGHT_DIR:-.sessions/night}"; mkdir -p "$N/logs"
MODEL="${NIGHT_MODEL:-claude-opus-5-6}"; AUDIT_MODEL="${NIGHT_AUDIT_MODEL:-claude-fable-5-2}"
AUDIT_EVERY="${AUDIT_EVERY:-4}"; STALE_MIN="${STALE_MIN:-75}"; MAX_HOURS="${MAX_HOURS:-14}"
MIN_BATTERY="${NIGHT_MIN_BATTERY:-40}"
# target/ is a junction to this folder: without it, commands that read or write target/ wait for an approval nobody gives.
BUILD_DIR="${NIGHT_BUILD_DIR:-C:/cargo-target/scrib}"
PROJ="$HOME/.claude/projects/D--Gamedev-Bevyrrowind"
unset NO_COLOR CLAUDECODE CLAUDE_CODE_CHILD_SESSION CLAUDE_CODE_SESSION_ID CLAUDE_PID CLAUDE_EFFORT CLAUDE_CODE_MESSAGING_SOCKET \
  CLAUDE_CODE_MESSAGING_TOKEN CLAUDE_CODE_CHILD_NOTES_DIR CLAUDE_CODE_SESSION_ATTENDED CLAUDE_CODE_ENTRYPOINT CLAUDE_CODE_EXECPATH
say() { echo "$(date '+%m-%d %H:%M:%S') $*" | tee -a "$N/relay.log"; }
if [ -f "$N/relay.pid" ] && kill -0 "$(cat "$N/relay.pid")" 2>/dev/null; then echo "a relay already runs"; exit 1; fi
echo $$ > "$N/relay.pid"; trap 'rm -f "$N/relay.pid"' EXIT
if [ -n "${NIGHT_END:-}" ]; then end=$(date -d "$NIGHT_END" +%s) || exit 1; else end=$(( $(date +%s) + MAX_HOURS * 3600 )); fi
n=0; since_audit=0; short=0; waited=0
MCP='{"mcpServers":{"bevy_brp":{"type":"stdio","command":"C:/Users/leogloglo/AppData/Local/Temp/ovid-build-tools/cargo/bin/bevy_brp_mcp.exe","args":[]}}}'
deny=(AskUserQuestion EnterPlanMode EnterWorktree ScheduleWakeup)
if [ -n "${NIGHT_READ_ONLY:-}" ]; then
  MCP='{"mcpServers":{}}'
  deny+=(Edit NotebookEdit "Bash(cargo:*)" "Bash(bash bevyrrowind/tools/cargo_turn.sh:*)" "Bash(git add:*)" "Bash(git commit:*)" \
    "Bash(git push:*)" "Bash(git checkout:*)" "Bash(git stash:*)" "Bash(git reset:*)" "Bash(git restore:*)")
fi
# On battery and under MIN_BATTERY percent: no new session, the laptop would run flat (2026-12-21).
low_battery() {
  powershell -NoProfile -Command "\$b = Get-CimInstance Win32_Battery | Select-Object -First 1; if (\$b -and \$b.BatteryStatus -in 1,4,5 -and \$b.EstimatedChargeRemaining -lt $MIN_BATTERY) { 'low' }" 2>/dev/null | grep -q low
}
say "relay starts, model $MODEL, audit $AUDIT_MODEL every $AUDIT_EVERY, until $(date -d "@$end" '+%m-%d %H:%M')${NIGHT_READ_ONLY:+, read only}"
while [ ! -f "$N/STOP" ] && [ "$(date +%s)" -lt "$end" ]; do
  if low_battery; then
    [ "$waited" = 0 ] && say "on battery under $MIN_BATTERY %: waiting for mains"; waited=1; sleep 120; continue
  fi
  waited=0; n=$((n + 1)); kind=work; model=$MODEL; prompt="$N/PROMPT.md"
  if [ -f "$N/AUDIT" ] || [ "$since_audit" -ge "$AUDIT_EVERY" ]; then kind=audit; model=$AUDIT_MODEL; prompt="$N/AUDIT_PROMPT.md"; fi
  log="$N/logs/$(date +%m%d-%H%M)-$kind.jsonl"; t0=$(date +%s)
  say "session $n ($kind) starts: $log"
  SCRIB_SESSION="$(basename "$N")-$n" claude -p --model "$model" --fallback-model claude-opus-5-6,opus --effort high --permission-mode auto \
    --add-dir "$BUILD_DIR" \
    --disallowedTools "${deny[@]}" --strict-mcp-config --mcp-config "$MCP" \
    --output-format stream-json --verbose < "$prompt" > "$log" 2>&1 &
  pid=$!
  while kill -0 "$pid" 2>/dev/null; do
    sleep 20
    # Quiet for too long, counting this session's own transcript and its agents': it hangs.
    if [ $(( $(date +%s) - t0 )) -gt $((STALE_MIN * 60)) ]; then
      sid=$(grep -om1 '"session_id":"[0-9a-f-]*"' "$log" | cut -d'"' -f4)
      if [ -z "$(find "$log" ${sid:+"$PROJ/$sid" "$PROJ/$sid.jsonl"} -name '*.jsonl' -mmin "-$STALE_MIN" 2>/dev/null | head -1)" ]; then
        say "session $n silent for $STALE_MIN min, stopped"; kill "$pid"; sleep 5; kill -9 "$pid" 2>/dev/null; break
      fi
    fi
  done
  wait "$pid"; code=$?; secs=$(( $(date +%s) - t0 ))
  last=$(grep '"type":"result"' "$log" | tail -1 | jq -r '"\(.subtype) turns=\(.num_turns) $\(.total_cost_usd) \(.result // "" | gsub("\n";" ") | .[0:300])"' 2>/dev/null)
  say "session $n ($kind) ended code=$code after $((secs / 60)) min: ${last:-no result line}"
  if [ "$code" -eq 0 ] && [ "$secs" -ge 180 ]; then
    short=0
    if [ "$kind" = audit ]; then since_audit=0; rm -f "$N/AUDIT"; else since_audit=$((since_audit + 1)); fi
  else
    short=$((short + 1))
    # An audit that cannot start twice (model or quota) must not block the work.
    if [ "$kind" = audit ] && [ "$short" -ge 2 ]; then say "audit skipped"; since_audit=0; rm -f "$N/AUDIT"; fi
    w=$(( short > 4 ? 15 : short * 3 )); say "failed or very short ($short in a row): next try in $w min"; sleep $((w * 60))
  fi
  sleep 5
done
say "relay ends (STOP file or time)"
