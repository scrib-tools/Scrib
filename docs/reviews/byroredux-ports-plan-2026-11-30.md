# ByroRedux ports: parked plan (2026-11-30)

**Status: parked by the owner (2026-11-30)**, before any row ran: "we'll do that later. I'm not even sure it's such a
gain of time honestly." Restart only on the owner's go. Survey and reasons per row: `byroredux-2026-11-30.html` (this
folder). Source: github.com/matiaszanolli/ByroRedux, MIT, commit `f7da2b3d6bdee6e9ba92615e474e1bbd3f8fbec2`; a local
clone at that commit is in `C:/Users/leogloglo/ref/ByroRedux` (re-clone + checkout if missing). Texture streaming is
not in this plan: it was ported separately (`.sessions/texstream.md`, ROADMAP 1.20).

**To restart as a loop** (`tools/loop/README.md`): `bash bevyrrowind/tools/worktree.sh new byro-ports`; in it,
`.ralphrc` from the template (`PROJECT_NAME="scrib-byro-ports"`), `.ralph/AGENT.md` copied from another loop,
`.ralph/PROMPT.md` = `tools/loop/PROMPT.template.md` from "## Each pass" on, preceded by the lane header below;
`.ralph/fix_plan.md` = the rows below; empty `.ralph/QUESTIONS.md`; `.sessions/loop-byro-ports.md`. Or run the rows with
one agent, a few at a time: each row is self-contained.

## Lane header (the PROMPT.md preamble used on 2026-11-30)

**What this lane is.** The owner decided (2026-11-30) to copy the systems that are already well built in ByroRedux
(github.com/matiaszanolli/ByroRedux, MIT, commit f7da2b3d6bdee6e9ba92615e474e1bbd3f8fbec2) instead of rebuilding them:
"really COPY the code, not reinvent the wheel". Source clone, read-only reference data (never build or run anything in
it): `C:/Users/leogloglo/ref/ByroRedux`. Do not open its `docs/legacy/`. The survey behind each row:
`D:\Gamedev\Bevyrrowind\docs\reviews\byroredux-2026-11-30.html` (read the row's line, not the whole report).

**Owner rules for this lane (2026-11-30):**
- Scrib is a generic action-RPG engine; Morrowind is only a showcase. No decision is shaped, sized or capped by
  Morrowind's data, scale or mechanics. Their game (Oblivion→Starfield) is never a reason to drop something either.
- Copy when their system works close enough to the industry standard to take as is or with small changes. Keep their
  structure, names where sensible, and their tests (translated). What changes: their own ECS (`crates/core/src/ecs`)
  becomes Bevy (thin `*_bevy` layer, logic in the Bevy-free crate), Bethesda record types become our generic data
  (RON records via `sf_records`, adapter hooks for game data), their game settings (GMSTs, constants) become tunables
  (`superfargoth/docs/specs/tunables.md`, source = "ByroRedux <file>" or `Guess`).
- If on reading a row's source turns out below the standard, a stub, or ours already does it as well, don't port it:
  write why under the row, mark it `SKIPPED (reason)`, and list it in QUESTIONS.md for the owner. Never drop a row
  silently or on cost alone.
- Provenance: module docs of ported code cite the source file + commit; one `superfargoth/THIRD_PARTY_NOTICES.md` entry
  for ByroRedux (MIT, "ByroRedux contributors"), added by the first port row, extended by later ones.

Per row, before code: read their files named in the row, then our spec section and ledger for that system (`docs/SYSTEMS.md`
row → spec, `docs/ledger/<system>.md`, wiki page). Write the spec's "Reuse check" line (source = ByroRedux file@commit,
owner go 2026-11-30) and the design as ported (a short section, or update the existing one). Then port, test, commit.

**Scope (owner 2026-11-29: no scope creep).** This loop delivers exactly the rows in `.ralph/fix_plan.md` (BP-1..BP-14)
plus the fixes, reachability tests and owner checks they need. Anything else goes under "Proposed next" in
`.ralph/QUESTIONS.md`. Not in scope even though they are in ByroRedux: VATS, perks, stealth detection maths (owner: not
now), crippled limbs (owner: much later, with Delirium), texture streaming (its own agent).
Rows span several systems by design: each row's docs go to the system it names (its spec, ledger, wiki page, CHANGELOG
line); "not this lane" parking (below) applies only to work outside the rows.


## Rows

- [ ] BP-1 Layered music controller. Theirs: `byroredux/src/music/controller.rs`, `music/directive.rs` (1,150 LOC, 27 tests; layers Sting > Script > Battle > Location + hold, ducking, battle intro/outro, stems, `MusicOutput` trait), design `docs/engine/music.md` §1-2. Drop their per-game palette (`translate.rs`). Ours: `sf_audio` `MusicPlayer` (mood playlists, crossfades), wiki `docs/wiki/engine/audio.md` ("`CombatMusic` is never set"), spec `superfargoth/docs/specs/audio.md`. Target: controller in `sf_audio` driving our player through their output trait; layer inputs as events/resources in `sf_audio_bevy` (battle input from any "in combat" signal, stubbed until combat sets it); the showcase maps its music folders to layers in `mw_*` (adapter). Test: their controller tests translated, exact (layer precedence, resume position, battle hold time). Add the THIRD_PARTY_NOTICES ByroRedux entry.
- [ ] BP-2 Save profile record + mod-list diff on load (our open save item S3). Theirs: `byroredux/src/profile_fingerprint.rs` (294), `docs/engine/save-load-roundtrip.md` "The profile a save was made with". Ours: `superfargoth/docs/specs/save.md` S3, wiki `saves.md` Known limits ("No load-side identity check or mod diff"). Target: `sf_save` (record + diff, Bevy-free), `sf_save_bevy` (write on save, diff + log on load, `save.info` style console line). Policy for a changed mod list: log + report only, no refusal (theirs leaves it open; ours too: owner question in QUESTIONS.md with a recommendation). Test: diff exact for removed / added / changed / reordered; frozen save goldens still load (`test -p sf_save_bevy`; new section versioned, not `#[serde(default)]` on an existing type).
- [ ] BP-3 Terrain layer height generator. Theirs: `crates/terrain-height` (1,448 LOC, pure CPU), `docs/engine/exal-terrain-height.md` (tiers: authored height, else normal map integrated + high-passed, else high-passed luminance; BC4 + mips; cache key = source hash + generator version). Ours: `superfargoth/docs/specs/terrain.md` "Detail displacement" + height blend; wiki `terrain-and-water.md` ("layer height … from the albedo's alpha only (a pack's `_nh` height isn't used)"). Target: `sf_terrain` bake step (Bevy-free) + the showcase bake wiring in `mw_bake` (layer sources); the result feeds the existing height blend and detail displacement. Test: their tests translated; a flat normal map gives a flat height; a known ramp normal integrates to the ramp within tolerance; cache hit on unchanged source. Look: register an owner check in a test scene (CONTRIBUTING "Tests and visual checks": a dedicated lab level showing terrain layers, a live key to switch the new heights vs albedo-alpha), status awaiting owner. Needs a re-bake: say so in the check.
- [ ] BP-4 Staged multi-actor scenes. Theirs: `crates/scripting/src/scene.rs` + `scene/playback.rs` (920 + 471 test lines; states Dormant → WaitingForStart → WaitingForPhaseStart → Playing → Finished/Stopped; phases; actions Dialogue, Package, Timer; conditions). Ours: nothing for quest-driven scenes (`superfargoth/docs/specs/dialogue-presentation.md`, `quests.md`, `ai-slots.md` for the actors' slots). Target: new module `sf_rpg::staged` (Bevy-free state machine on our `Facts` conditions and RON scene records) + `sf_rpg`'s Bevy layer that sends actions to dialogue / AI directives. Their playback is not saved: ours saves the playback state (save section, versioned). Test: translated state-machine tests + a save round-trip mid-phase.
- [ ] BP-5 Story manager core (events start quests). Theirs: `crates/scripting/src/story_manager.rs` (1,412 + 2,338 test lines), `docs/engine/story-manager.md`; take the node-tree fold and the policy state (random nodes, "do all before repeating" round-robin, reset windows, shares-event, max concurrent, number to run; event slots R1/R2/L1/L2 filling quest roles). Ours: `quests.md` `AliasFill::Query` seam; wishlist "event-started and generated quests" missing. Target: `sf_rpg::story` (Bevy-free fold + policy, persisted), thin dispatcher system on our events/`Facts`. Test: their policy tests translated (round-robin, reset window, consume vs share, limits), save round-trip of the policy state.
- [ ] BP-6 Achievements + stat counters. Theirs: `crates/scripting/src/challenges.rs`, `misc_stats.rs` (446 + 165). Ours: none (`stats.md`). Target: counters in `sf_stats`, challenges (threshold, progress interval, recurring, start-disabled; progress = rise since enabled) in `sf_rpg`; saved. Test: translated + save round-trip.
- [ ] BP-7 Control-lock layers (cutscenes, scripted sequences, dialogue). Theirs: `crates/scripting/src/input_layers.rs` (210, ref-counted layers, saved) + `player_control.rs` fold. Ours: keymap layers only (`superfargoth/docs/specs/action.md`). Target: `sf_action` (+ `sf_action_bevy` fold into what the player controller reads). Test: translated; nested layers release in any order; saved.
- [ ] BP-8 Fall damage. Theirs: `crates/core/src/character/fall.rs` (188, 4 tests). Ours: "Fall damage (not built)" (`superfargoth/docs/specs/swimming.md`), landings in `action.md`. Target: `sf_character` rule (fall time or height × multiplier above a threshold, skill/stat modifier through the rules seam), tunables; applied on landing through the existing health pool. Test: translated + no damage below the threshold, none when landing in water.
- [ ] BP-9 Encounter zones + difficulty scaling. Theirs: `crates/scripting/src/encounter_level.rs` (156; zone min/max clamp of the player level, then a difficulty multiplier, floor, at least 1). Ours: none. Target: `sf_rpg` (zone data on places/regions, levelled-spawn level query) with difficulty multipliers as tunables. Test: translated, exact.
- [ ] BP-10 Character seam blending. Theirs: `byroredux/src/npc_spawn/seam_blend.rs` + `seam_blend/tone.rs` + `seam_blend/vertex_grid.rs` (~910): open-edge vertices of head/hands matched to body/outfit skin within a radius, normals averaged across the cut, skin tone blended into vertex colours over a fade distance. Ours: nothing (`docs/wiki/engine/characters.md`, spec `superfargoth/docs/specs/character.md` "Assembly at runtime"). Target: Bevy-free logic in `sf_character` run at assembly on cooked parts; constants → tunables (theirs were tuned by eye: `Guess`). Test: translated; two quads with a gap below the radius weld normals, above it don't. Look: owner check in a test scene (one assembled character on a turntable, live key seams on/off), awaiting owner.
- [ ] BP-11 Pre-save integrity gate. Theirs: `crates/save/src/validate.rs` (914; parent/child edges, equipment vs inventory, instance ids; a broken world is refused loudly). Ours: `SaveGate` (transient blockers) + read-back verify (`superfargoth/docs/specs/save.md`). Target: per-owner `validate` hooks in `sf_save_bevy`, the first checks ported for the owners we have (inventory/equipment, hierarchy). Test: a corrupted world is refused with a named reason; a clean one saves.
- [ ] BP-12 MO2 / Vortex load-order import. Theirs: `crates/plugin/src/load_order_import.rs` (721; MO2 `modlist.txt` priorities, `*` foreign, separators; Vortex deployments; cites LOOT libloadorder + MO2 source). Ours: `sf_mods` (spec `superfargoth/docs/specs/mods.md`). Target: generic import in `sf_mods` (Bevy-free), game-specific plugin-list rules behind an adapter hook (the showcase's is `openmw.cfg`/Morrowind.ini, not `plugins.txt`). Test: translated fixtures.
- [ ] BP-13 Doc path + symbol validator. Theirs: `.claude/commands/_audit-validate.sh` (903; resolves every backticked path incl. `:NN` ranges and brace expansion, and snake_case symbols, against tracked files; stale paths fail, symbol drift advisory). Ours: `tools/doccheck.sh links` (relative links only). Target: a `tools/doccheck.sh paths` mode over `docs/wiki/**`, `docs/SYSTEMS.md`, specs (extensions .rs .wesl .md .ron .toml). Test: run it; fix or list (in QUESTIONS.md) what it finds in the wiki, never mass-edit other lanes' specs.
- [ ] BP-14 Bench hygiene scripts. Theirs: `scripts/check-bench-harness-provenance.sh` (163; derives "no commit touched the harness since record X" from git), `scripts/check-bench-determinism.sh` (274; a scene run 3x reaches identical state), plus the content fingerprint gate idea (ROADMAP "Standing methodology"). Ours: `perf ab` / `perf suite` (`docs/wiki/engine/frame-and-views.md`, `docs/reviews/bench-method-2026-11-23.md`). Target: `bevyrrowind/tools/` scripts + a fingerprint line (entities/meshes/textures loaded) in the bench output that the harness checks. Test: headless only (no game launch); document in the wiki page.
- [ ] STOP
