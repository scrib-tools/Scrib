# Row 4 plan: ROADMAP 1.13, rest of the dev console

**State, 2026-12-24:** slices 1 to 5 are built (`set x to y`, names from files with COE and TWF, fog, god mode, AI off). Left: slice 6,
wireframe in the framework. Sections 1 to 4 describe the code before that.

Written by reading only, 2026-12-24. Removed with this folder when the lane is done.

Paths: `C` = superfargoth/crates/sf_console/src/lib.rs, `CB` = superfargoth/crates/sf_console_bevy/src, `G` = bevyrrowind/crates/mw_devtools_bevy/src/console.rs. "NV" = not verified. Nothing was compiled or run.

## 1. What exists
| Command | Today |
|---|---|
| `set x to y` | Console: no. MWScript: yes (mw_script/src/parser.rs:262), but the console's own `set` (C:389) wins over the script fallback, so `set <script global> to 1` never reaches it. |
| COE | **Built under another name:** `coc -2 -9` / `x,y` goes to the exterior square's centre, on the ground (G:306-337, travel G:341; test G:856, 892). Only the name `coe` is missing. |
| TWF | **Mostly built:** `on/off/flip wireframe` and F7 (mw_devtools_bevy/src/live_ab.rs:418, :748): terrain (`TerrainDebug::wireframe`, sf_terrain_bevy/src/lib.rs:817) and skinned meshes; no statics. The switch lives in the game, not the framework. |
| TGM, TAI | Nothing. |
| TFOW | No switch. `RevealShape::Layer` reveals a layer for good (sf_map/src/reveal.rs:154), which is another thing (section 6). |
| TCL, COC | Rust commands, their Morrowind names as Rust `.alias` (G:99-116). |

`functions.txt:97-98` (mw_script) knows COC/COE as `later`; no row found for TGM, TAI, TFOW, TWF.

**Other branches:** a grep for togglegodmode, god_mode, toggleai, togglefogofwar, centeronexterior, tgm on origin/main, claude/together, night/batch8-more and every claude/lane-* found none of the five. No branch differs from this one in sf_console, sf_console_bevy, console.rs or console.md. Collisions: `claude/together` rewrites part of `mw_player_bevy/src/vitals.rs` (`health_of`, an `Owned` list; about 65 lines) and adds 5 lines to `mw_devtools_bevy/src/perf/tunables.rs`. sf_map_bevy, sf_stats*, sf_ai_bevy, sf_combat and map_ui.rs are unchanged there; those crates on the other lanes: NV.

## 2. The parser
- `split` (sf_console/src/lex.rs:23) makes tokens; quotes are dropped from `Token.text`, but `line[token.start]` still shows whether it was quoted.
- `run` (C:685): first word, then `lookup`/`target` (C:577: command or alias, then variable), then the fallback (C:695-710). `bind` (C:811) checks arguments; `Builtin::Set` (C:861) calls `set_var`. Extra words give `TooManyArgs` (C:847).
- Aliases are Rust only (`CommandSpec::alias`, C:117), kept in `names` (C:345).

**Smallest change**, in `run` just before `bind` (C:725), only for `Builtin::Set` and only if the third token is an unquoted `to` (any case) with something after it:
1. Name is a console variable: drop that token, bind as today. `set x y`, `set x to` (3 tokens, value "to"), `set x "to"` are untouched; `set x to to` sets "to". `set x to a b` stays `TooManyArgs`.
2. Name is no variable and a fallback exists: give it the whole text. Otherwise the "unknown variable, did you mean" error. Without `to`, never the fallback, so typos keep their suggestion.

Completion: `index == 2` at C:1089 also needs index 3 after `to`.
Limit: a script `set` writes only `state.globals` (mw_rpg_bevy/src/dialogue.rs:1384). Whether `set gamehour to 12` moves the clock: NV; do not promise it.

## 3. The five
**Spec rule that decides the shape** (console.md:102-106): console variables never hold gameplay state; a command that changes gameplay goes through the command path. So god mode and AI are *commands* that write a message, and a fixed-tick host system changes a resource. They are not tunables. Fog and wireframe are local display: tunables are right.

**God mode: `god [on|off]`.** Owner: sf_stats / sf_stats_bevy, per `StatOwner`.
- All sheet losses pass `sf_stats::apply_within` (sf_stats/src/ops.rs:264), called by `apply_commands` (sf_stats_bevy/src/lib.rs:217) and `Stats::apply` (:76). Falls, drowning, spells, scripts all go through it (mw_rpg_bevy/src/fall.rs:57, struck.rs:57; mw_environment_bevy/src/breath.rs:216). Seam: the per-op health check at ops.rs:282-288: if the owner is guarded, a fall of health is put back (causes `Load` and `Debug` excepted).
- **That is not enough.** Combat works on its own copy and declares the death itself (vitals.rs:20-26, 276). So a second guard where the hit is applied: `outcome.defender.health` before sf_combat/src/step.rs:1083, beside `scale_by_difficulty` (:911), from a flag on the fighter that `refresh_vitals` (vitals.rs:140) copies from the sheet.
- Off: one bool per op and per hit. Net: host state by owner. Not saved. Health only: free magicka or stamina is not asked.

**AI: `ai.run [on|off]`.** Owner: sf_ai_bevy (`ai.*` commands, src/console.rs:25), resource `AiThinking(bool)`.
- **No single run condition exists.** Sets: alloc.rs:470, sight.rs:296, hearing.rs:199, damage.rs:49, concerns.rs:229, discovery.rs:508, combat.rs:297, fighter.rs:117, glance.rs:98, barks.rs:71, exec.rs:261, ambient.rs:397, schedule.rs:219, logical.rs:652; plus the game's drives (mw_walkers_bevy/src/walkers.rs:1530-1590, reaction.rs:422, greeting.rs:302).
- Seam: one umbrella set `AiThinkSystems` with one `run_if`; the sets above join it with `.in_set`.
- Stopping deciders leaves the last `MoveIntent`, so bodies would walk on: on the change to off, zero `MoveIntent` of every `AiActor` and drop fighters' `NpcEngage` once.
- Do not reuse `Held`/`Dormant` (sf_controller_bevy/src/lib.rs:356-366): death and knockdown own them (mw_walkers_bevy/src/physics.rs:184, 513-537), and turning AI on would wake the dead.
- On (normal): one resource read per tick. Off: cheaper than today. Net: host.

**Fog: tunable `map.cover.enabled` (bool, live, Dev), default true.** Owner: declared with sf_map's `map.*`, bound in `MapPlugin` (sf_map_bevy/src/lib.rs:148). Seam: the cover drawn by `MapScreen` (sf_ui_screens/src/map_screen.rs:303 made, :613-620 updated): hide the node. Nothing in `MapReveal` changes, so the save is untouched and it comes back. Place names stay hidden until discovered (map_ui.rs:338). Net: local. Cost: none while the map is closed.

**Wireframe: tunable `render.wireframe` (bool, live, Dev), default false.** Owner: suggest `sf_diag_bevy` behind a feature, as `texview` (judgement; its Bevy features NV). Seam: move `skinned_wireframe` there; `Switch::Wireframe` then sets the tunable and `TerrainDebug`. Not `WireframeConfig::global`: live_ab.rs:745 records that meshes with morph targets crash Bevy 0.20's wireframe pipeline, and `global` takes every mesh without `NoWireframe` (vendor bevy_pbr/src/wireframe.rs:1264). Off: today two queries run every frame (live_ab.rs:748-762); gate on the change plus "is on".

**COE:** no framework command; exterior squares are the game's convention. `coe` becomes a data alias of `centeroncell`.

## 4. The names file
Record kind `sf.console.alias`, file `bevyrrowind/base/records/console_aliases.ron`:

    define(kind: "sf.console.alias", id: "tgm", value: (runs: "god")),
    define(kind: "sf.console.alias", id: "twf", value: (runs: "toggle render.wireframe")),
    define(kind: "sf.console.alias", id: "coe", value: (runs: "centeroncell")),

- Model: `sf.crime.fence` (sf_crime/src/stolen.rs:261-299 `register_serde` and its issue list; base/records/fences.ron). Every `.ron` in a record folder is applied, mods too (mw_mods/src/lib.rs `RECORD_FOLDERS`, `register_kinds`); `patch`/`delete` let a mod change or remove one.
- Core: `Console::set_aliases(list) -> issues` replaces the whole list. In `run`, a first word that is no command or variable is looked up there **before** the fallback; `runs` replaces the word, the typed rest follows. One level only, so no loops. Offer the names in completion and `help`.
- Reload: record files re-run the record step in dev builds (mw_boot_bevy/src/hot_reload.rs:1); call `set_aliases` again as `reload_mod_records` does (mw_exterior_bevy/src/quality_presets.rs). Exact hook NV.
- Messages, in the fence style, the rest still load: `sf.console.alias tgm: "gdo" is no command or variable; did you mean god? ignored`; `sf.console.alias set: already a command; ignored`; `... runs nothing; ignored`. Validate after all plugins have registered, not in `build`.
- `sf_console_bevy` has no `sf_records` or `serde` dependency today: manifest change, hakari.

## 5. Slices
1. **`set x to y`** (sf_console). Tests: `set test.speed to 2.5`; a string variable given `to`, `"to"` and `to to`; `SET x TO y`; unknown name with `to` reaches a made-up fallback, without `to` gives the suggestion; completion after `to`. Game test: `set my_flag to 1` through `run_console`. Risk: low.
2. **Alias records, plus COE and TWF** (`twf` runs `flip wireframe` for now). Move `tcl`, `togglecollision`, `coc` out of Rust too. Tests: made-up `zap` runs `test.command 1` with typed arguments appended; a mod's file adds one and replaces one; every bad line's message; reload removes a deleted one; the shipped file has no issue against the real console; `coe -2 -9` asks the travel of G:892. Risk: load order; a word that is also a script function now wins over the script.
3. **Fog switch + `tfow`.** Tests: an unexplored made-up layer: cover shown, hidden, shown; `MapReveal` equal before and after; tunable in the game catalog.
4. **God mode + `tgm`.** Tests: sf_stats (`PoolAdjust` -999 leaves health, no `Depleted`; another owner still dies; off again: dies); sf_combat (a killing hit on a guarded fighter: no death event); one game test over `vitals::testing` for hit, fall and script. Merge `claude/together` first. Risks: a hit that shows no damage may still stagger (fine); enemies' AI reads the hit.
5. **AI switch + `tai`.** Tests: a made-up walker with a goal stops within a tick and goes on after; a fighter stops; a dead one stays dead; a tick with AI off runs none of the umbrella's systems. Largest risk: set-order cycles, message backlog, timers and schedules after a long pause (NV). Take the framework sets first, the game's drives second.
6. **Wireframe into the framework** (moves working code; smallest gain, last).

Each: console.md, the wiki page, a test-scene line for the owner.

## 6. OpenMW (read at commit 4e718b50)
- Names: components/compiler/extensions0.cpp:54-55, 88-89, 205-206, 243-244, 301-302 (each long and short form).
- **TGM:** player only. A victim's melee damage becomes 0 (apps/openmw/mwclass/npc.cpp:670); a hit on the player returns early (npc.cpp:734); no drowning damage (mwmechanics/actors.cpp:1028).
- **TAI:** one flag read in the actor update (actors.cpp:1552, 1621, 1656; also 1352, 2415).
- **TFOW:** a drawing flag on the local map (mwgui/mapwindow.cpp:229-240); explored data is not changed.
- **TWF:** flips a render state (mwrender/renderingmanager.cpp:687).
- **COE:** two integers, the square's centre, height 0, rotation 0, then `adjustPosition` (mwscript/cellextensions.cpp:113-139). Ours does the same through `coc`.
