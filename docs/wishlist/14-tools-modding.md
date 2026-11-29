# 14 Tools, editor, content pipeline, hot reload, modding, scripting, profiling and debug tools

Date 2026-11-27. Our status: **V** = seen in code this pass (paths under `superfargoth/crates` as `sf/`,
`bevyrrowind/crates` as `mw/`), **D** = docs only. Sources marked **U** were read as search summaries only or not at
all (no page fetches this pass), so treat their details as unverified.

## Top of the art

- **Decima (Guerrilla):** redesigned asset database and content loading to scale to millions of files, with source
  control, build and packaging work around it ([GDC 2023, "Scaling Tools for Millions of
  Assets"](https://www.guerrilla-games.com/read/scaling-tools-for-millions-of-assets-for-horizon-forbidden-west), U);
  node-based visual programming for designers (GDC 2025 talks,
  [Guerrilla tag page](https://guerrilla-games.com/tags/decima), U); open-world QA built on automation and telemetry
  ([GDC 2018, Horizon Zero Dawn QA case
  study](https://www.guerrilla-games.com/read/horizon-zero-dawn-an-open-world-qa-case-study), U).
- **UE5:** World Partition plus One File Per Actor, so several people edit one region of one world without locking
  the level file ([OFPA docs](https://dev.epicgames.com/documentation/unreal-engine/one-file-per-actor-in-unreal-engine),
  U); Unreal Insights traces from a running build, with CPU/GPU timing, memory, networking and cooking views
  ([Insights docs](https://dev.epicgames.com/documentation/unreal-engine/unreal-insights-in-unreal-engine), U).
  Play-in-editor, Live Coding, visual scripting, automation tests: known features, U.
- **CD Projekt:** The Witcher 3 REDkit, the studio-grade editor shipped free to players (2024-05-21, Steam Workshop
  support) ([press release](https://www.gamedeveloper.com/press-release/the-witcher-3-redkit-is-available-now-for-all-pc-players-),
  U). Cyberpunk: REDmod (official command-line tools for scripts, TweakDB, sounds, animations) beside the community
  WolvenKit ([official page](https://www.cyberpunk.net/en/modding-support),
  [docs PDF](https://cdn-l-cyberpunk.cdprojektred.com/REDmod-docs.pdf), U).
- **Warhorse:** KCD1 shipped a CryEngine Sandbox editor with their extensions, a database dump and a quest/dialogue
  tool ([Nexus page](https://www.nexusmods.com/kingdomcomedeliverance/mods/864), U); official KCD2 modding tools and
  Steam Workshop announced ([PC Gamer](https://www.pcgamer.com/games/rpg/warhorse-announces-official-modding-support-for-kingdom-come-deliverance-2-turning-bohemia-into-a-canvas-for-all-manner-of-pervert-ambitions/), U).
- **Bethesda:** a stripped-down internal editor (Creation Kit) plus an in-game mod catalogue that reaches consoles
  ([coverage](https://www.destructoid.com/starfield-creation-kit-is-finally/), U). This is the bar for a
  Morrowind-class audience: they expect a Construction Set.
- **Factorio:** in-game mod portal that pulls dependencies, and joining a server syncs its mods
  ([wiki](https://wiki.factorio.com/Installing_Mods), U). The reference for mods plus co-op.
- **OpenMW:** OpenMW-CS is still described as in development; Lua has `reloadlua`, a debug setting and a profiler
  ([CS manual](https://openmw.readthedocs.io/en/latest/manuals/openmw-cs/index.html),
  [Lua overview](https://openmw.readthedocs.io/en/latest/reference/lua-scripting/overview.html), U).
- **Ubisoft, The Division:** client bots played missions, followed testers and walked the streets collecting
  performance data ([GDC 2019](https://gdconf.com/news/see-how-ubisoft-tested-division-automated-players-gdc-2019), U).
- **Bevy 0.20:** no scene editor yet; Feathers widgets and the settled BSN syntax are groundwork
  ([release post](https://bevy.org/news/bevy-0-20/), U). Waiting for it is a bet with no date.
- **Rockstar RAGE, BlackSpace:** no tool claims made. RAGE tools were not searched this pass, and a Crimson Desert
  / BlackSpace modding search returned nothing. U.

## Feature table

| Feature | Best in class | Ours | Where | Ev | Gap | Size | Depends |
|---|---|---|---|---|---|---|---|
| Layered VFS, manifests, dependency load order, profiles | MO2/OpenMW, Factorio | built | `sf/sf_vfs/src/lib.rs:37`, `sf/sf_mods/src/order.rs:37`; `mods` CLI | V | no archive mods (loose folders only) | S | - |
| Record database, field-level patches, conflict report | xEdit, TES3Merge | built | `sf/sf_records` `file.rs:65`, `report.rs:62` | V | ESP field merge open (D) | M | mw_records |
| Importers (NIF, glTF) into the bake | UE Interchange | built | `mw/mw_bake/src/lib.rs:83` | V | glTF mod asset not proven end to end in game; no author docs | M | - |
| Content-addressed incremental bake | UE DDC, Decima | built | `sf/sf_bake/src/lib.rs:335` | V | local store only; no shared/remote cache | M | - |
| First-run setup, in-game bake progress | any shipped PC game | specced | `bevyrrowind/docs/specs/setup.md` (draft) | D | players need a CLI today | M | menus |
| Asset hot reload (textures, sounds) | UE, Decima | partial | `mw/mw_boot_bevy/src/hot_reload.rs` (`dev` only) | V | no "mod author mode" in release | S | - |
| Record hot reload | CK/REDkit live data | partial | same, `reload_records` | V | placed objects keep old data until cell reload; consumers must opt in | M | streaming |
| Script hot reload keeping state | OpenMW `reloadlua`, UE Live Coding | partial | same, `reload_changed` | V | `dev` only | S | - |
| Re-bake changed models during play; CSS reload | UE, Decima | specced | `hot_reload.rs` logs "not wired" | V | mesh/clip edit means quit, bake, relaunch | M | bake, UI |
| Sandboxed mod scripting (Luau), per-mod limits, `.d.luau` | Factorio, OpenMW Lua | partial | `sf/sf_script` (`type_definitions`, `ContextStats`), `mw/mw_scripts_bevy` | V | parked after L3: no records, input, anim, physics APIs; `[p]` | L | owner go |
| Rule hooks (mods override formulas) | CP2077 TweakDB/redscript | specced | `specs/rule-hooks.md` | D | none | M | Luau |
| Script debugger, per-mod profiler view | OpenMW profiler, REDkit | missing | none found | D | stats exist, nothing shows them; no breakpoints | M | console |
| Mod API docs, templates, example mods | Factorio API docs | missing | no modding guide found | V | modders would read specs | M | stable API |
| In-game mod manager and settings pages | Factorio, Creations | specced | `ui.md` screen; `mods.md` non-goal | D | CLI only | M | menus |
| Mod packaging, portal/download, co-op mod sync | Factorio, mod.io, Workshop | missing | `mods.md` open question 1 | D | all | L | net |
| World editor (place, move, terrain, lights, save as patch) | REDkit, UE, CK | missing | no editor crate or spec; `sf_devui` named, not built | V | the largest tools gap | XL | records, picking |
| Greybox test levels as data | every studio | built | `sf/sf_level/src/lib.rs:326`, `levels/*.ron` | V | hand-written RON; no live reload seen | S | - |
| Worldgen tooling (recipes, preview, painting) | Houdini (FC5), Decima | partial | `sf_worldgen`, `mw_viewers_bevy` worldgen view | V | editor UI and painting "later" (`worldgen.md`) | L | editor |
| Quest/dialogue authoring (Yarn import, string tables) | REDkit quest graph, KCD tool | specced | `specs/dialogue-authoring.md`; no `sf_dialogue_yarn` crate | V | none built; no validator or graph view | L | quests |
| Animation graph / VFX / material authoring UI | UE editors | missing | RON files; graph inspector "next" (`animation.md`) | D | all | XL | editor |
| Asset viewers (model, character, clip browser) | engine asset editors | built | `mw/mw_viewers_bevy` | V | dev CLI, one asset kind per mode | S | - |
| Console with typed vars, completion, MWScript fallback | UE, Source, CK | built | `sf/sf_console(_bevy)`, `mw_devtools_bevy/src/console.rs` | V | no exec files, saved vars, cheat policy (D) | S | - |
| Live tunables, presets, feature switches, A/B | UE cvars, scalability | built | `sf_tunables`, `mw_devtools_bevy` (`scene_ab.rs`, `features_panel*.rs`) | V | file is not watched; no tuning panel with sliders | M | devui |
| Entity inspector | UE Details, `bevy-inspector-egui` | partial | console selection (`console.rs:133`) | V | read-only; no egui crate for 0.20 (`tunables.md`, D) | M | reflection |
| Debug draw (AI perception, combat, nav) | UE Gameplay Debugger | partial | `sf_ai_bevy/src/perception_gizmos.rs`, `sf_combat_bevy` | V | per system; no one picker or category menu | M | devui |
| Render-target viewer | UE `vis` | built | `sf_diag_bevy/src/texview.rs:44` | V | no depth+stencil, MSAA, array layers (D) | S | - |
| Perf panel (frame, thread, GPU passes) | `stat unitgraph` | built | `mw_devtools_bevy/src/perf_panel*.rs` | V | no VRAM or streaming rows (D) | S | - |
| CPU/GPU timeline capture | Insights, PIX, Tracy | built | `tracy`, `trace` features (app `Cargo.toml`) | V | external tools; not exercised this pass | S | - |
| Scripted benchmarks, baselines, A/B suite | UE Gauntlet + CSV | built | `sf_diag/src/report.rs:360`, `apps/.../perf/cli.rs` | V | laptop only, run by hand; no history charts; fixed thresholds | M | runner |
| Remote inspection for agents (BRP) | rare; UE remote control | built | `mw_devtools_bevy/src/remote.rs` | V | few of our types are reflected (D) | S | - |
| CI: tests, clippy, licences, tunables census | standard | built | `.github/workflows/ci.yml` | V | no packaged build artifact job, no GPU or game-data run | M | - |
| Automated play (bots, soak, route walks) | Division bots, HZD QA | partial | bench path scenarios; headless course tests (`test-levels.md`, D) | D | no long soak, no quest-playing bot | L | input commands |
| Input record/replay for repro | Quake demos, studio repro | missing | no match in crates | V | bugs are described by hand | M | fixed tick |
| Crash reporter, log file, bug bundle | every shipped game | missing | no panic hook or file logger found; `shipped_errors` only softens ECS errors | V | a player crash leaves nothing behind | S | - |
| Telemetry and heatmaps (opt-in) | HZD, most AAA | missing | none | V | no where-it-stutters map | M | crash/log |
| Multi-user world editing | UE OFPA, Decima | missing | text records merge in git | D | follows the editor | L | editor |

## Christmas list

1. **The Construction Set, inside the game:** fly mode, click anything, move/rotate/snap, place from a searchable
   record browser, paint terrain and scatter, edit lights and weather, press play without leaving. Output is an
   ordinary mod (RON patches), so every edit is diffable and conflict-reported.
2. **Co-op editing** over the same command path as gameplay (two modders, one town).
3. **Live everything:** save a model, texture, script, dialogue file or stylesheet and see it within a second, in
   place, without a cell reload.
4. **Quest studio:** graph of stages, dialogue with filters, "why is this line not offered?" explainer, simulate a
   quest headless from any state.
5. **Rewind debugger:** ring buffer of inputs and AI decisions; scrub back 30 s after a bug, attach it to a report.
6. **One-key bug bundle:** screenshot, save, load order, log, trace, camera pose; opens the same spot on another
   machine.
7. **Nightly world walker:** bots cross every cell, log holes, stuck NPCs, missing assets and hitches, and publish a
   heatmap.
8. **Mod portal** with dependency pull, signed packs, join-a-friend mod sync.
9. **Luau IDE support:** published `.d.luau`, LSP setup, breakpoints, per-mod frame-time bars, hot reload in release
   behind "mod author mode".
10. **Blender add-on:** export glTF with our collision, LOD, material and socket conventions, live-linked.
11. **Agent-native tools:** every editor action also a typed BRP tool, so scripts and agents build and test content.

## What's left (priority order)

1. **Crash and log floor (S):** log file in the user data folder, panic hook writing log tail, load order and
   version, a "bug bundle" console command. Needed before anyone else plays.
2. **Setup screen and bake from the menu (M):** already specced; without it only developers can run the game.
3. **Input command recording and replay (M):** cheap while the fixed-tick command path is young, and it serves bugs,
   benchmarks, soak bots and co-op at once. Then a nightly route walker on a machine with game data.
4. **Close the live loop (M):** re-bake during play, release "mod author mode", cell respawn on record change.
5. **Modder contract (M):** publish manifest, record and patch docs plus two example mods; prove one glTF mod in
   game. Luau API growth stays `[p]` until the owner reopens it; the debugger follows it.
6. **Editor slice 0 (XL, owner decision, spec first):** select, move, place, save as a patch mod, on top of console
   selection and records. Run the reuse check (Bevy editor work, Feathers, egui) before choosing UI.
7. **Dialogue/quest importer and validator (L),** then graph views.
8. **In-game mod manager, packaging, portal, co-op sync (L),** with net.
9. **Specialist editors (XL):** animation graph, VFX, materials; only after the world editor proves its base.
