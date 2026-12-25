# Unattended loop (Ralph)

When to use one: CONTRIBUTING "How to run a piece of work". Short version: a long lane with many small rows, run for
hours while the owner is away. For one system with a handful of slices, an agent or the session itself is cheaper.

Tool: [frankbria/ralph-claude-code](https://github.com/frankbria/ralph-claude-code) (MIT), a shell loop that runs
`claude -p` on a prompt and a plan file until the plan says STOP. It is a script, not an LLM coordinator.

## Set up (once per machine)

1. `git clone https://github.com/frankbria/ralph-claude-code ~/tools/ralph-claude-code` (tested at 8dde8a9).
2. `cd ~/tools/ralph-claude-code && git apply <repo>/tools/loop/ralph-local.patch && bash install.sh` (needs `jq`).
   The patch: Windows `xargs` limit in the response analyzer, permission denials no longer halt, and sessions
   carry on until `RALPH_HANDOFF_TOKENS` (240k) of context, then start fresh.
3. Never re-run `install.sh` while a loop runs (it overwrites the script bash is executing): copy
   `ralph_loop.sh` to `~/.ralph/ralph_loop.sh.new` and `mv` it over.

## Start a loop

1. `git checkout -b wt/<name>` in the main checkout (owner 2026-12-08: no worktrees; nobody else builds or edits code while the loop runs).
2. At the root: `.ralphrc` from `tools/loop/ralphrc.template`; `.ralph/PROMPT.md` from
   `tools/loop/PROMPT.template.md` (fill the lane, sources, crates); `.ralph/fix_plan.md` = a `PLAN` item first (the
   loop writes its own rows), or rows already specced (one deliverable + its exact test each, `- [ ] <ID> ...`);
   empty `.ralph/QUESTIONS.md`; `.ralph/AGENT.md` (build and test notes: copy one from `.sessions/_archive/slots-2026-12-08/`; ralph's
   start-up integrity check refuses to run without it, 2026-11-30). `.ralph/` is not committed.
3. Register `.sessions/loop-<name>.md` in the main checkout (Scope, Status).
4. Launch in its own window so it outlives your session:
   `powershell -Command "Start-Process 'C:\Program Files\Git\bin\bash.exe' -ArgumentList '-l','/d/Gamedev/Bevyrrowind/tools/loop/run.sh','/d/Gamedev/scrib-wt/<name>'"`.

## Run it

- Progress: `.ralph/status.json`, `git log`, `.ralph/fix_plan.md`; owner questions and checks: `.ralph/QUESTIONS.md`.
- Owner answers go into fix_plan.md (unpark the row, quote the answer) and QUESTIONS.md; the next pass reads them.
- Usage limit: the loop stops with `api_limit`; restart with the launch line once the limit resets. An unfinished row
  stays uncommitted in the tree: note it under the row ("RESUME: ...") before restarting.
- Restart after changing `.ralphrc` or the patch: only between passes (status leaves `executing`), then close the window
  and launch again.
- Cost: `jq -s '[.[].total_cost_usd]|add' .ralph/logs/claude_output_*.log` (API prices); per session and the best
  handoff size: `python tools/loop/context_cost.py`.
- Merge: from the main checkout, `git merge wt/<name>` (CHANGELOG conflicts: keep both blocks), then the manifest checks
  (CONTRIBUTING "Building") and push. Merge main back into `wt/<name>` so the loop builds on current code.
- Done: the loop ends on its STOP item. Merge, archive `.sessions/loop-<name>.md`.

## The overnight relay

`night.sh` (owner 2026-12-22): for a night of mixed work without a lane or a branch. It starts one fresh `claude -p` session after
another in the main checkout, each with the same `.sessions/night/PROMPT.md`; `PLAN.md` and `HANDOFF.md` beside it carry the state.
Every fourth session, or when one leaves a file `AUDIT`, a read-only step-back audit runs instead. It restarts after a crash or a
usage limit and stops a session that is silent for 75 minutes. Stop it: `touch .sessions/night/STOP` (the running session finishes).
Log: `.sessions/night/relay.log`.
Until a date: `NIGHT_END="2026-12-24 22:00"`. Beside it, a second relay that only reads and writes briefs for the first:
`NIGHT_DIR=.sessions/scout NIGHT_READ_ONLY=1`. On battery under 40 % no new session starts. Before a game window or a bench a session
asks `tools/loop/window_ok.sh [bench]`: owner not busy; for a bench also mains power, no build, nobody at the keyboard.

## Why ~240k

Measured 2026-11-29 over 215 loop sessions (`context_cost.py`): a fresh session spends ~21 requests and ~$1.40 (half
a pass) reading before its first edit; each request then re-sends the whole context at $0.20 per million tokens.
Handing off at ~240k costs least per unit of work: +4 % at 200k or 300k, +13 % at 175k, +39 % at 150k, +18 % at 400k.
Model: `docs/reviews/context-handoff-2026-11-26.html`.

Measured again 2026-12-26 on 23 sessions of the main folder (not loops): $2.16 before the first edit, best at ~363k, +4 % at 300k,
+18 % at 250k. Main sessions therefore hand off at ~300k; loops and agents were not measured again and keep their limits.
