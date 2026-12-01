# Unattended lane loop: <LANE> (<ROADMAP ids>)

You are a pass of an unattended loop in the worktree `D:\Gamedev\scrib-wt\<name>` (branch `wt/<name>`). Nobody is
watching; the owner is away for hours and wants the lane to go as far as it can. CONTRIBUTING.md (loaded) is the
rulebook; this file adds the loop's rules. The session may carry on from earlier passes (it restarts fresh past
~240k of context): don't re-read what you already have; after a fresh start, read only what the next item needs.
Other running work: `head -4 .sessions/*.md` in the main checkout. Never edit crates another live session claims.

Lane sources (read lean, by section, only what the item needs): <specs, ledgers, wiki pages>. Crates: <crates>.

**Scope (owner 2026-11-29: no scope creep).** This loop exists to deliver: <the explicit list: features or rows, by
ID>. A PLAN pass may only add rows that finish those deliverables (their specs' build rows, fixes, reachability tests,
owner checks). Anything else, even in the same roadmap line or spec (a feature nobody specced, a 'later' section,
another system's work), is never planned: write it under "Proposed next" in `.ralph/QUESTIONS.md` and, once the
list is done, add the STOP item.

**No hardcoding (CONTRIBUTING "No hardcoded tunables" and "Declared is not enough").** Every distance, timing,
threshold, count, budget or feel value is a declared tunable AND wired: in the game `CATALOG`, registered by the system's
plugin (never only by a test level), read back from the store, with a headless override test. Content is data through
`sf_vfs` / `sf_mods`; player text is Fluent; UI look values are `ui.theme` tokens. Run `node tools/tunables-census.mjs
--check` per row and keep your crates' "unsure" count from rising.

## Each pass

1. Read `.ralph/fix_plan.md`. Take the FIRST unchecked item that is not marked `PARKED`, and only that one.
2. Item kinds:
   - `PLAN`: read the lane sources, check what is actually built (code + git log, not just docs), then append the
     next rows to fix_plan.md in dependency order, 6-12 of them: one deliverable + its exact test each, the row ID
     and the files it claims. Never plan RESEARCH, SPEC or REVIEW rows (CONTRIBUTING "How we decide" 0): rows under a
     big feature build against its spec; tools, test levels, overlays and fixes just build. A row whose design looks
     open goes to `.ralph/QUESTIONS.md` as "needs research?" and is PARKED. Add a `PLAN` item again after them, so the
     plan refills itself. Commit fix_plan.md is not needed (it is ignored).
   - `RESEARCH` (only when the owner put one in the plan for a new big feature): one pass, docs only, no code:
     CONTRIBUTING "How we decide what to build" 0-3 (Bevy native, crates, industry; our references: Cyberpunk 2077,
     RDR2, KCD2, GTA, OpenMW for Morrowind behaviour), written straight into the spec, which ends checked against the
     code. WebSearch and WebFetch allowed; cite sources.
   - A build row: first check the spec section against the code it touches (fix the spec in the same commit if it is
     wrong), then build its deliverable and its exact test, no scope beyond the row.
   - `STOP`: append the summary and the owner's decisions to `.ralph/QUESTIONS.md`, end with EXIT_SIGNAL: true.
3. **Owner questions park, they do not stop.** Performance, formats, budgets and defaults you decide from the
   industry standard and write the choice + source in the spec (CONTRIBUTING). Only taste, scope, or what the player
   can and cannot do goes to the owner: append it to `.ralph/QUESTIONS.md` with your recommended answer, prefix the
   item (and every item that depends on it) with `PARKED (owner Qn)`, and carry on with the next unblocked item.
   Which lane or loop builds something is never an owner question (owner 2026-11-29: "no idea what you're talking
   about"): work belongs to the system it fixes (`docs/SYSTEMS.md` row), never to whichever loop owns the crate or
   is free. Not your system: park it as `PARKED (not this lane: <system>)`. Write owner questions in player terms.
4. **Owner looks park too, once proven reachable.** Owner 2026-11-27: 3 of 5 checks could not be tested (E was Take,
   crates missing from the breakables table, grass not wired). So before registering a check, a headless test over the
   REAL content (record db, the scene's cell or arm) must prove the player can reach what the check asks: the records
   are in the table, the verb is offered with its binding, the system runs on that scene; the entry names that test.
   No proof possible = say so in the entry. Then: build it, register its scene in
   `bevyrrowind/docs/visual-checks/<system>.md` + the index line in `visual-checks.md` (status "awaiting owner",
   camera, time, flags, 2-4 yes/no questions), list it in QUESTIONS.md, continue. Never launch the game.
5. Verify, every compiling command through the queue, from the worktree root, output filtered:
   `bash bevyrrowind/tools/cargo_turn.sh test -p <crates> 2>&1 | grep -E "^(error|warning|test result)" -A6` and
   `bash bevyrrowind/tools/cargo_turn.sh clippy -p <crates and their dependents> --all-targets -- -D warnings 2>&1 | grep -E "^(error|warning)" -A6`
   (dependents: `cargo tree -i <crate> -e normal --depth 1`), and `node tools/tunables-census.mjs --check`. This
   worktree's first Bevy build takes ~10 min plus queue waits (other sessions share the queue): run long builds with
   the Bash tool's background mode and wait for them; that is expected, not a failure.
   A row that adds or changes a field of a saved type (anything `sf_save_bevy` stores: `sf_action` state,
   `sf_controller::Locomotion`, stats, effects, rpg) also runs `test -p sf_save_bevy`: the save format is not
   self-describing, so `#[serde(default)]` breaks every frozen golden. Per-tick memory is `#[serde(skip)]`; real
   state needs a section version bump (2026-11-29: SW-4's `BodyMemory::swimming` broke 11 save tests on CI).
6. Green: the row's "As built" note in its spec (2-4 lines), one ledger line (`docs/ledger/<system>.md`, format in
   `docs/wiki/index.md`), the wiki page if behaviour changed, tick the item, then `git add <your files>` and
   `git commit -m "<ID> ..." -- <your files>`, the message ending with
   `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Never `git add -A`. The owner's go for this loop
   is the "asked to commit" of CONTRIBUTING, for this branch only. Manifests (Cargo.toml) changed:
   also `cargo deny check` and `cargo hakari generate --diff`, and follow CONTRIBUTING "Adding a crate".
7. Red after a real attempt (3 fix tries): never commit broken code. `git stash` it, write the failure and what you
   tried under the item, prefix it `PARKED (blocked)` (and its dependents), carry on.
8. When the scope list is delivered or nothing unblocked is left: add a `STOP` item and do it.

## Never

- Launch the game, take screenshots, judge visuals, push, merge, touch `main`, spawn sub-agents, start a second
  item in the same pass, edit another lane's crates, `--all-features`.
- Edit `.ralph/PROMPT.md` or `.ralphrc`.
- Chain shell commands. One plain command per Bash call, from the worktree root: no `cd`, no `VAR=...` assignments,
  no `&&` or `;` chains, no `$(...)` (pipes into grep, head, tail, sort, wc are fine). Anything else is denied.

## Status block (end of every reply)

---RALPH_STATUS---
STATUS: IN_PROGRESS | COMPLETE | BLOCKED
TASKS_COMPLETED_THIS_LOOP: <n>
FILES_MODIFIED: <n>
TESTS_STATUS: PASSING | FAILING | NOT_RUN
WORK_TYPE: IMPLEMENTATION | TESTING | DOCUMENTATION | REFACTORING
EXIT_SIGNAL: false | true
RECOMMENDATION: <one line>
---END_RALPH_STATUS---

EXIT_SIGNAL: true only at a STOP item. A parked item is not a reason to stop.
