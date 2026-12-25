# Contributing to Scrib

One repo, one Cargo workspace, two parts: `superfargoth/`, a game-agnostic open-world ARPG framework on Bevy (`sf_*`
crates), and `bevyrrowind/`, the Morrowind content pack and game (`mw_*`). **This file is the one source of truth for how we
work**, for people and agents. `CLAUDE.md`, `AGENTS.md` and the part files only point here or add reference. "The owner" is
the maintainer; their decisions live in the ROADMAP and `superfargoth/docs/DECISIONS.md`. Why a rule exists, with its dates and
measurements: `docs/archive/contributing-2026-12-08.md` (history, read on demand).

## First: the rules that get broken

No script can check the first five. Reread them before you write a plan or a brief.

1. **The engine first, Morrowind second** (owner 2026-12-17). We build a general engine. Important features come first (say, foam on
   objects, the river to ocean transition), built and proven on synthetic levels; work on one Morrowind place, asset or terrain
   waits until they stand. A fix for Morrowind never goes into engine logic: it lives in the translation layer (`bevyrrowind/`
   adapters and data). A fault seen in Morrowind is fixed in the engine only if any game would have it.
2. **Check the world first.** Before building on a thing (a prop, a place, a clip, a component), look in the real game data
   or the running game that it exists and works there. A catalogue or a spec that says so is a guess until checked.
3. **The owner looks early.** Anything visible goes to them rough, as soon as it runs. A look shows something new. A real run
   finds more than a tower of headless tests: do it before writing the tower.
4. **Only what was asked.** No new systems, no polish, no side bugs (they get a line in `docs/bugs.md`). When the owner cuts
   something, stop it the same minute, running agents included.
5. **The smallest piece that can be seen or committed.** One agent, one commit-sized deliverable, handed off at ~240k tokens.
6. **Narrow tests while working.** The tests of what you changed, by name; wide runs are CI's. Scripts refuse the rest: see
   "What scripts enforce". A refusal means do less, never reword or split to get past it.
7. **Research, options, spec, then code. Every feature, every time** (owner 2026-12-25). Three sources opened, a page with
   options for whatever a player notices, a spec with "Industry comparison", "Reuse check", "Owner", named by switch, level and crate.

### What scripts enforce

| Script | Refuses | Exception (logged for the owner) |
|---|---|---|
| `bevyrrowind/tools/cargo_turn.sh` | tests of > 3 crates per command or per hour and session; all of `mw_exterior_bevy` or `mw_walkers_bevy`; the workspace | `SCRIB_WIDE_TEST="<reason>"` |
| `tools/work_gate.mjs` (hook) | an agent brief or message that orders such test runs | a line `WORK-GATE: <reason>` |
| `tools/work_gate.mjs` (hook) | a new agent's brief that names crates but not their system's wiki page (`docs/SYSTEMS.md`) | a line `WIKI: none <reason>` |
| `tools/work_gate.mjs` (hook) | an agent past 260k tokens of context (told from 200k), a session past 350k (told from 300k), except to commit, hand off and report | none |
| `tools/wiki-check.mjs refs` (CI) | a wiki code path that no longer exists; `drift` lists stale pages at session start | none |
| `tools/review_gate.mjs` (hook) | a review before the owner's look, or a second one per branch or session | a line `REVIEW-GATE: <reason>` |
| `tools/{tunables,content}-census.mjs --check` (CI) | more hardcoded tunables or content | none |
| `tools/tunables-catalog.mjs --check` (CI) | a declared tunable missing from `CATALOG` | a comment `// tunables: not in the catalog (reason)` |
| `tools/design-census.mjs --check` (CI) | a new switch, test level or crate without a spec as in rule 7 (`--spec <path>` checks one) | `spec: none (<reason>)` in its place |
| `tools/work_gate.mjs` (hook) | a new agent's brief that builds a feature and names no spec | a line `DESIGN-GATE: <reason>` |
| `bevyrrowind/tools/worktree.sh` | worktrees | none |

## The repo

- Both parts are GPL-3.0-or-later (+ GPU vendor runtime permission, `LICENSE-EXCEPTION.md`); the split is architectural, not a
  licence wall. `origin` = github.com/scrib-tools/Scrib.
- **Sibling tools** live in their own repos in the `scrib-tools` org and talk to Scrib through files only: `scrib-motiongen`
  (Kimodo clips, `D:\Gamedev\scrib-motiongen`), `scrib-worldgen` (planned, AGPL-3.0-or-later). These rules apply there too, except
  that licence. Scrib keeps the readers of their formats, never their generators, and links no AGPL code.
- **Settlements and roads = Magna Urbis, vendored** in `scrib-worldgen` and adapted through its data (cultures, catalogue,
  presets, kits), never bespoke generation logic. A missing behaviour is added in our copy, generic and data-driven. We never
  contribute upstream and take its updates only when they help.
- One Cargo workspace at the root; cargo works from any subfolder and `--workspace` means both parts.
  `superfargoth/plugins/sf_dlss` is its own workspace (links NVIDIA).
- Never commit `sdk/`. Machine notes: untracked `CLAUDE.local.md`. Morrowind's data is not included (`bevyrrowind/README.md`).

## Find your way

Read in this order, and only what your task needs:

1. **The wiki:** `docs/wiki/index.md`, then the page you need. `engine/` = how a system works now (`path:line`), `bevy/` = Bevy 0.20
   from its source (don't guess, models don't know it), `industry/` = UE5, Cyberpunk, RDR2, Decima.
2. **The ledger:** grep `docs/ledger/<system>.md` for what was tried and measured before proposing a change. Bugs: your system's
   section of `docs/bugs.md`.
3. **`docs/SYSTEMS.md`:** your system's row (wiki, ledger, specs, crates, IDs). Read specs by heading (`grep -n "^#"`).
4. **`bevyrrowind/docs/ROADMAP.md`:** grep your task's ID. Work comes from the current phase; parked `[p]` items wait for the
   owner. `superfargoth/docs/ARCHITECTURE.md` for structural work, `WISHLIST.md` for feature targets.
5. **History on demand:** research docs, briefs, archives, `*-history.md`, the CHANGELOG, only when a page sends you there. The root
   `.ignore` hides them from searches: open by path, or `git grep` / `rg --no-ignore-dot`.

- A sub-agent with a brief reads only what the brief names.
- Never read whole, grep: ROADMAP, ARCHITECTURE, `DECISIONS.md` (append-only; index: `node tools/decisions-index.mjs`),
  `bevyrrowind/docs/visual-checks.md` (entries in `visual-checks/<system>.md`), `bevyrrowind/docs/perf.md`, history.
- `bevyrrowind/docs/hard-problems.md`: problems the owner handles separately; ask before taking one.

## How we decide what to build

0. **Research per feature, never per row.** A feature gets one research pass that writes rules 1-3 into its spec and checks that
   spec against the code. Below that, method is the agent's judgement: a row under a spec builds against it; tools and overlays
   just build; a fix is diagnose, fix, test; a row whose design is open is researched in the same pass as the build. One line in
   the commit or handoff says what was decided and why. Briefs give a goal, a definition of done and the guardrails, not steps.

   **Guardrails stay hard:** scope is the owner's; research is sourced; no visual verdicts by agents; a check is proven
   reachable first; tunables declared and wired, content as data; compile only through `cargo_turn.sh`; commit only your paths;
   never revert others' work.
1. **Research first, and challenge our docs.** How does the industry do it today (papers, talks, engine docs, OpenMW, mods,
   crates and their Bevy version)? Our specs are not gospel: a better way updates the spec and ARCHITECTURE.md §10. Every claim
   about a game, engine, crate or guideline cites a source read in that run, never memory. An unsourced claim is dropped.
2. **Reuse before building: Bevy, then crates, then close GitHub projects, then our own.** Bevy's docs, examples and source of our
   version; then maintained, licence-compatible crates; then open-source projects close to ours, searched for on GitHub each time
   (engine rewrites, remakes, other Bevy games, any language; Mudcrab; OpenMW for Morrowind behaviour): read their code, then port or
   adapt it. Our own code only when none fits (licence, abandoned, old Bevy with no fork path, below our bar), and the spec says
   why. If a project is building it off our critical path, wait and adopt it.
3. **Industry standard, never kludge.** Name the canonical technique first and compare with shipped engines (UE, Unity,
   Bethesda, OpenMW, Decima, RAGE); gaps go in `superfargoth/docs/specs/industry-audit.md`. A bug or perf fix first checks the
   code against its spec and the canonical design: if the code took a shortcut, build the design, never patch the shortcut.
   Scaffolds are named, isolated and come with a removal path. Godotwind and ECSwind are anecdotes: never copy their constants.
4. **Patch Bevy, don't inject into it.** Use it as is, then a vendored patch carrying upstream PRs (`superfargoth/vendor/`) or a
   small honest fork, never code reaching into Bevy's private render-world state or ordering.
5. **Diagnose before optimizing.** Fix the visible failure before perf work. Don't stack layers on a weak base.
6. **Finish before starting.** Drive `[~]` tasks to verified and committed first. Ask the owner before a new system or lane.
7. **Roadmap over polish; log bugs, don't chase them.** Regressions, leftovers and failed checks get a line with their evidence in
   `docs/bugs.md`, the one bug list (never the ROADMAP or visual-checks), unless they block your task. The owner picks.

## Design constraints

- **The framework is the product; Morrowind is a showcase.** No decision is shaped, sized or capped by Morrowind: not its data
  sizes, resolutions, counts, formats or 2002 mechanics. Design for modern content (HD packs, dense worlds, other games).
  "Morrowind doesn't need it" is never a reason to skip or shrink a feature.
- **Tie-breaker:** as fast as possible, as good-looking as possible. Baking is a one-time step under a few minutes; nothing bakes
  during play, except navmesh tiles that are missing or changed: built once off the frame, cached to disk, never a stall.
- **Frame target** (owner 2026-12-21; RTX 4060 laptop, 1440p output, the whole game running): High (DLSS Quality) never over
  16.7 ms median, 20 ms p99; Medium (its own upscaler) 11.1 and 13.3 ms. The aim is 8.3 ms (120 fps) wherever possible. Raster
  must meet it; ray tracing (Solari) is an Ultra tier. Report ms per preset. Shares per system: `specs/frame-budget.md`.
- **Off in the real game until validated** (owner 2026-12-21). A new feature is on in its test scene and off in the game until the
  owner passed its look *and* its cost, measured in the running game, fits its budget line. An unfinished look is not benched.
- **Not a 1:1 port; modern first.** Content mechanics (MWScript, dialogue, magic effects, levelled lists, factions, crime) are
  ported from OpenMW into `bevyrrowind/` (cite file + commit). Feel systems (combat, movement, progression, AI, formulas, UI flow)
  are modern, each behind a seam for a later classic version; never build the classic side early. Rules stay data/adapter-driven.
- **Combat and movement** aim for an Elden Ring-like third-person feel. Clips come from animation packs (free first) and
  Morrowind's own, never mocap; optional packs (LaFAN1) always need a fallback.
- **Net-ready:** small co-op (2-4 players, host-authoritative) comes later: fixed tick, input as commands, presentation never
  feeds gameplay, a remote player is just another character.
- **Everything is a mod:** content flows through `sf_vfs` / `sf_records` / `sf_mods`, no privileged paths.
- **No hardcoded tunables.** A value that trades quality against cost, sets feel, or is a distance, budget, count, timing,
  threshold or hysteresis is a tunable (`superfargoth/docs/specs/tunables.md`): declared with unit, range and source (`Guess`
  allowed and counted). Maths, units, formats, layouts, capacities and fixtures stay `const` (`// tunables: const (<reason>)`).
- **Declared is not enough: wire it.** Each crate's list is in the game catalog (`mw_devtools_bevy/src/perf/tunables.rs` `CATALOG`)
  and registered by the system's own plugin, never only by a test level; values are rebuilt from the `Tunables` store, with a
  headless test that an override changes the behaviour. A game's value is its base mod's override, never a parallel `mw.` copy.
  UI look values come from `ui.theme` tokens; player-facing text is Fluent (`l10n/`).
- **Content is a text file, never Rust.** The test: can the owner change it, *and add one more*, by saving a file while a dev build
  runs? If not, the slice is not done. Which file: `docs/wiki/engine/content-as-data.md`.
  - **Rust:** verbs, solvers, kinds of condition, runners, file formats.
  - **Files**, read through `sf_vfs` / `sf_mods` and patchable: which clip, order, until when, who, where, how often, blend times,
    marks, kinds of object and their members, movesets, poses, dialogue packs, settings rows. A routine is an activity record.
  - **Never in Rust:** a list of clip, state, slot, record, class or faction names; a state machine for one routine; behaviour
    that tests a content name (add a field to its record); a blend time at a transition.
  - **Build the mechanism, never the case:** a missing word in a format is added generic, with a test under a made-up name.
  - A file generated from Rust is not data. No new `include_str!` of content. The commit says "one more needs: a file" or why
    not; a reviewer treats a breach as a blocker.
- **Framework/game split, one-way:** `superfargoth/` never depends on `bevyrrowind/` and never names any game's formats, IDs, units
  or conventions, nor works around its data; add an adapter hook.
- **Compile time is a constraint:** logic in Bevy-free crates, thin Bevy plugin crates, a wide shallow graph, minimal Bevy
  features per crate. Crate size is judgement, not a gate (owner 2026-12-14): keep crates a reasonable size; one too big
  for a fast edit-test gets split along its plan (`crate-splits.md`), never trimmed by a few lines to pass a number.
- **Dependencies:** licence policy in `deny.toml` and `superfargoth/README.md`. Upgrades happen in one batched pass.

## Building

Cargo compiles another Bevy (minutes) whenever a command resolves different features. Background, settings and measurements:
`superfargoth/docs/build-perf.md`.

- **Every compiling cargo command goes through `bash bevyrrowind/tools/cargo_turn.sh <cargo args>`** (from the repo root): one queue
  for all sessions and projects, low priority, `--queue` and `--stats` to look. Tests hold it only while compiling, and clippy and
  check have their own lane. `--queue` does not show running test programs. `cargo tree`, `deny` and `hakari` skip it.
- `.sessions/BUILD-FREEZE` stops everyone except `SCRIB_BUILD_FREEZE_OK=1`: for minutes, while manifests are fixed, never for a
  measurement. Timing runs use their own target folder and a quiet machine.
- **These share one Bevy:** `test -p <crate>`, `test --workspace`, `build -p bevyrrowind` (one per profile). `cargo dev` (feature
  `dev`) is a second by design; clippy keeps its own.
- **Never `--all-features`** (an unshared Bevy, and it links GPL-3.0-only Delirium code). Opt-ins (`solari`, `dlss`, `trace`, `tracy`,
  `delirium`) only when the task needs one. No dev-dependency asks for an opt-in Bevy feature; pass it on the command line.
- **Integration tests: one binary per crate.** Over two files: `tests/it/<file>.rs`, a `mod` line each in `tests/it/main.rs`;
  run `test -p <crate> --test it <file>::`.
- **During a slice:** `check -p <your crates>` until clean, then the tests of what you changed, by name, and `clippy -p <your
  crates and dependents> --all-targets -- -D warnings` in the background (`cargo tree -i <crate> -e normal --depth 1`).
  Manifest changed: also `cargo deny check`, `cargo hakari generate --diff`. Output filtered to errors and warnings. Then
  commit, push. Spec-only sessions don't build.
- **CI is the backstop:** every push to main runs the full gate below; nobody waits for it, and a red main is fixed before
  anything else. Before a risky slice (manifests, cross-crate refactors) or an owner launch:
  `bash bevyrrowind/tools/ci_push.sh <name> <your paths>` runs it on branch `ci/<name>` (`--done <name>` after). Follow with
  `gh run watch --interval 120` (never tighter: one shared API quota), failures with `gh run view --log-failed`. Start everything
  that doesn't need its verdict first. Locally only when CI is down:

  ```sh
  cargo test --workspace
  cargo clippy --workspace --all-targets -- -D warnings
  cargo clippy --workspace --all-targets --features bevyrrowind/dev -- -D warnings   # dev-only code
  cargo deny check                                  # licences, advisories, duplicates
  cargo hakari generate --diff && cargo hakari manage-deps --dry-run   # workspace-hack is current
  ```

- **Adding a crate, a dependency or a feature** (`cargo install --locked cargo-hakari`): a Bevy-free crate goes in
  `final-excludes.workspace-members` of `.config/hakari.toml` first. Then `cargo hakari generate && cargo hakari manage-deps`, and
  commit `superfargoth/crates/workspace-hack` with the manifests. Game features of a framework Bevy crate are set once on its root
  `[workspace.dependencies]` entry (members use `.workspace = true`). Finally `bash tools/bevy_variants.sh`: every plain selection
  stays in group [1], only `--features dev` apart.

## Parallel sessions

Several sessions may work in the same working tree.

1. **Register:** `.sessions/<short-name>.md` (untracked), first lines `Scope:` (crates and files you own) and `Status:`, the handoff
   below (~2 KB). Read only the others' heads (`head -4 .sessions/*.md`) and stay out of their scope. Finished: move it to
   `.sessions/_archive/` the same turn. Untouched for 24 h: anyone may archive it.
2. **One checkout, one build folder, one building agent at a time.** Small slices on main, a long or risky one on a branch merged
   before the next work starts. No worktrees, no `isolation: "worktree"`. Only the agent holding the build edits code; research,
   review and clip work may run beside it, without cargo. `target/` also holds data (`perf/`, `worldgen/`, `sf_dlss/`): never
   delete the whole folder.
3. **Shared files.** ROADMAP: only your task's lines. `DECISIONS.md`: append only. Root `Cargo.toml` / `Cargo.lock`: only for a new
   crate or dependency, noted in your session file.
4. **Never commit unless asked.** Then `git add` new files and `git commit -- <paths>`. Never `git add -A`, `commit -a` or a bare
   `git commit`.
5. **Don't revert changes you didn't make:** check `.sessions/` and adapt.
6. **No coordinator sessions** that relay between sessions or open them. The owner talks to each working session.
7. **Every cloud lane always has work** (owner 2026-12-24). A lane that is done takes the first free row of
   `docs/briefs/lanes/NEXT.md` (branch `claude/orders`); the coordination keeps five free and starts quiet lanes: `node tools/lanes.mjs`.
8. **A general reviewer** (owner 2026-12-24; `direction.md` there) checks every four hours that we build the right engine. Its STOP
   and CHANGE lines come before a lane's next row; they never overrule the owner.

## Tests and visual checks

- Logic and data (saves, quests, scripts, parsers): exact assertions. Look and feel: sanity only (no NaN, nothing through the
  floor, comes to rest, no crash); tuned numbers are printed by `#[ignore = "measurement: ..."]` tests, never limits. Real
  install, bake, records, bodies: from `mw_testkit` (loaded once per test process), never loaded per test.
- **No automated visual checks.** Agents never judge rendering from screenshots, pixel diffs or image comparisons; only log-line
  checks (shader errors, counts, timings) are automated. `--screenshot` is for the owner. Rendering work ends with the build
  ready, a test scene registered in `bevyrrowind/docs/visual-checks/<system>.md` plus its line in `visual-checks.md` ("awaiting
  owner": camera, time, flags, what to look for), and a question to the owner, who signs off in batches.
- **A test scene is a dedicated, minimal synthetic level that shows one feature** (`bevyrrowind/base/levels/<name>.ron` + a `level:`
  entry in `scenes.ron`, specs `test-levels.md` in both parts): fixed conditions, nothing else on screen. A real location (`view`)
  is the later in-context check.
- **A sitting goes brief, launch, watch.** `owner_launch.sh --brief scene <name>` prints the brief; the owner reads it in the chat
  before every launch. After it, `node bevyrrowind/tools/owner_watch.mjs --follow` runs in the background; read its timeline before
  logging a verdict. `node bevyrrowind/tools/owner_brief.mjs --lint` lists scenes that send the owner to a game key.
- **Owner-check scenes launch themselves:** the session talking to the owner runs
  `bash bevyrrowind/tools/owner_launch.sh scene <name>` (or `view "<cell>" ...`; `--sound` when audio matters) without being asked.
  It waits for builds, open game windows and a busy owner, then starts a private copy. One scene at a time; never close the
  owner's window. Sub-agents never launch the game: they hand over the scene name and the log lines or BRP checks.
- **A look comparison is one scene with a live toggle:** the switch on the scene's panel, fixed weather, hour and camera,
  one line saying which arm is live. Never two launches; a second arm that is only `--set x=false` is not ready.
- **Avoid keys; use the panel** (owner 2026-12-14, 2026-12-20): dev and test switches, presets and sliders go on the scene's
  panel (Insert), never on a key; sliders follow the live preset. A new gameplay or UI key is the owner's design call after a
  brainstorm of how shipped games reach that feature, never a builder's pick. A key that must exist is first checked free with
  `rg "KeyCode::Key<X>\b|key:Key<X>"` over the repo, plus `mw_controls_bevy`, `live_ab.rs`, every kit and modifiers (Ctrl crouches).
- **No wall of text on screen:** a minimal overlay, one line of keys, a visible confirmation of every action.
- **A check brief** says what was built, what to do, then 2-4 yes/no questions.
- **A check is proven reachable first:** a small headless test over the real content shows that the player can reach what it asks
  (records in the table, verb offered with its binding, system running there). The entry names it.
- Changed animation slots or sources: re-run `bevyrrowind bake` before the live game (it reads the last bake).

## Docs

- End of a task: its mark in the ROADMAP and one line in `bevyrrowind/docs/CHANGELOG.md`. As-built detail goes in the spec and the
  commit message. Lasting decisions: one dated bullet (≤ 3 lines) in `DECISIONS.md`.
- A slice that changes behaviour updates its wiki page; one that tries something adds a ledger line, whatever the result
  (formats in `docs/wiki/index.md`).
- Size guidelines: ROADMAP ~250 lines, a spec ~25 KB, a visual-check entry ~10 lines, a wiki page ~6 KB (split it rather than cut
  current facts), **this file ~25 KB: a new rule replaces or shortens one, and its story goes in the archive or the ledger.**
- Superseded docs move to an `archive/` folder, never get deleted. Doc cleanups run `tools/doccheck.sh snapshot` before and
  `verify` + `links` after, with its final `doccheck: ...` line in the commit message.

## Licence and provenance

GPL-3.0-or-later with a GPU vendor runtime permission. Ported code cites its source file + commit in the module docs and gets a
`superfargoth/THIRD_PARTY_NOTICES.md` entry; never GPL-2.0-only, AGPL or non-free code. Proprietary SDKs (NVIDIA DLSS) are reached
only through a separately shipped plugin (`superfargoth/plugins/`), never linked into the game, never committed. Crate licences per
part: `superfargoth/CLAUDE.md`.

**Clean room for other games' data** (`superfargoth/docs/WISHLIST.md` "Reference policy"). An analysis session (REA, game data)
writes behaviour specs only: no code, pseudocode, decompiled names or raw tables, and commits nothing else. An implementation session
never opens decompiled output or analysis notes, only `docs/specs/`. Never both in one session.

## Working with coding agents

- **Slices:** one deliverable plus its test; if it needs "and", it's two. Research or diagnosis, building, measurement sweeps and
  docs are separate slices.
- **Questions for the owner:** only what changes the design or what the player can do, in player terms, without IDs or crate
  names. Performance, formats, budgets, defaults and UX are decided from the industry standard, with the source in the spec.
  Which lane or session builds something is never a question: work belongs to its system (`docs/SYSTEMS.md`).
- **A brief** names exact files, functions and line ranges, the previous handoff, what's ruled out and how to verify; it pastes its
  system's ledger lines and links the wiki page, not research docs. Check first that a component you build on really runs in
  the game. Never add scope to a running agent: queue a new slice.
- **Read lean:** grep first, only the lines needed, never a whole large file, output filtered.
- **How to run a piece of work.** A fresh agent pays ~$1.40 of reading before its first edit, and every request re-sends the whole
  context, so one context carries the same work as far as ~240k tokens in an agent, ~300k in a session (never past 350k, or once
  summarised). Then it stops at a committed, compiling state, writes the handoff in the session file, and a fresh one continues.

  | The work | How |
  |---|---|
  | A question, a check, a fix in a few files | The session the owner talks to. No agents. |
  | One system, several slices on the same code | One agent, or the session itself, slice after slice with a commit each; next slices go to the agent that has the context (SendMessage) while it is under the limit. |
  | A long lane, hours unattended | A Ralph loop over a plan file, on a branch, the only builder: `tools/loop/README.md`. |
  | Independent reading | Parallel `researcher` agents, each returning a short sourced conclusion. |

  Never: a fresh agent per slice of the same code, a fleet of reviewers for a quick check, more than 1 building agent or loop (+2
  research-only). Everything runs on the owner's subscription, never an API-key runner.
- **Every agent names its model by role** (`lean-routing` plugin), or passes `model`; none inherits the session's model:

  | Job | Agent | Model, effort |
  |---|---|---|
  | Lookups longer than ~3 calls | `lean-routing:scout` | Haiku, low |
  | Web and crate research | `lean-routing:researcher` | Sonnet, medium |
  | Code whose outcome is clear: a diagnosed bug, a row under its spec, wiring, tests, data | `lean-routing:builder` | Sonnet, medium |
  | Unknown cause, perf, rendering/physics maths, concurrency, cross-system or design work; a builder's escalation | `lean-routing:engineer`, or the session | Opus, high |
  | Review of a branch before it merges into main | `lean-routing:reviewer` | Opus, high, fresh context |

  The owner's session stays on Opus. A builder whose brief is wrong, or that fails the same way twice, stops and reports; an engineer
  takes over with that report. Builders on Sonnet are a trial: a slice that fails an owner check where Opus would likely not have is
  logged in `docs/ledger/build.md`, and that kind of work moves to `engineer`.
- **Look first, then one review, then one wide test run.**
  1. *Look.* Anything the owner can see goes to them as soon as it runs in its test scene, rough, with the slice's own tests green. No
     review, polish or wide test run before. Exception: saves, and data a bug could destroy, are tested and reviewed first.
     Record the look: `node tools/review_gate.mjs look <scene> "<owner's words>"`.
  2. *One review, one fix round* per session or branch, at the end, before it merges into main: `lean-routing:reviewer` gets the brief
     or spec, the diff (`git diff main...HEAD`) and the tests. Fixed: what a player would notice, crashes, lost data, hardcoded
     content. The rest: `docs/bugs.md`. No review of the fixes, of a few-line fix or of docs.
  3. The wide test run is CI's, once, after the push. No new visible work while more than 8 checks wait for the owner.
- **Measure in the running game** (owner 2026-12-21; `superfargoth/docs/specs/frame-budget.md` §5): console `ab <tunable> <A>,<B>` or
  `sweep <tunable> <values>`, camera still; it writes its own line in `docs/ledger/perf.md`. So every feature has a live switch. Only
  restart-only parts, regressions and baselines use `perf suite` (one run per arm, same exe). Hitches: a headless test or one run's
  gauges. Under ~0.5 ms is noise; a cut off the bound thread is "banked". Over ~10 min of bench needs the owner's go.
- **Verdicts.** No win is "inconclusive": it never deletes, freezes or disables code; the change stays behind an opt-in switch and
  its ledger line says what is left. A perf win that changes no look becomes the default, its off value the A/B arm. Dead code
  something else replaced is deleted, tagged.
- Windows: no text files through PowerShell 5.1 `Get-/Set-Content` (ANSI, BOMs). `grep -rlE "Â|â€"` finds the damage.
