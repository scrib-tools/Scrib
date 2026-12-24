# 3d: the first bake makes walking tiles only where a new game starts

Read at 70dc6f86a (another agent is editing `nav.rs`). Nothing was run. [C] computed, [L] ledger or spec, [G] guess.
NAV=`mw_bake/src/nav.rs`, BB=`mw_boot_bevy/src/bake.rs`, RES=`sf_nav_bevy/src/residency.rs`, REV/FADE=`sf_world_bevy/src/{reveal,fade}.rs`, PH=`mw_exterior_bevy/src/phase.rs`, MAIN=`apps/bevyrrowind/src/main.rs`.

## Two corrections to the brief
1. **Do not keep the streaming burst on for the tiles.** PH:206 calls the start area ready only when `!in_burst()`. The gate's own cap counts from "cells ready" (REV:300, :338). With tiles holding the burst, cells are never ready and the cap never starts: a hang. Give the builder its own "someone waits" flag.
2. **`places.ron` is not start places.** It holds what people do in taverns and shops. The start is Rust today: `START_CELL`, `START_DOOR` (MAIN:1427-1430), resolved in `play_options` (MAIN:1456-1484). The bake cannot see it.

## 1. Which area, and the switch
**New record `mw.start_place`**, type in `mw_world` (the bake and the app both use it), file `bevyrrowind/base/records/start.ron`, registered beside the agents' kind (`mw_mods/src/lib.rs`:122 and :554).
- `at: DoorOut(cell: "Seyda Neen, Census and Excise Office", door: "CharGen Exit Door")`: the arrival behind that door, any door out if it is missing (today's rule);
- `at: Cell(name, pos, yaw)`: an exact place, indoors or outdoors.
- `new_game: true` on the one the game uses. More records, more prepared areas; a mod patches or adds one.
- `mw_world::start::places(&db)` resolves them through `worldspaces::door_ends` (:143). `play_options` uses it too and the two constants go.

**Which tiles:** outdoors, tiles within `ai.nav.bake.start_m` of the place, by the ring's own distance (`sf_nav::ring::tile_distance`, ring.rs:189). A start indoors: all tiles of that interior. Rooms behind doors are left to play: the fade waits for them.

**Tunables**, declared in `sf_nav_bake` (new `area.rs`), listed as `LINK_BAKE_TUNABLES` is (`mw_walkers_bevy/src/nav.rs`, catalog `perf/tunables.rs`:152):
| Name | Value | Meaning |
|---|---|---|
| `ai.nav.bake.all` | true | every tile, as today |
| `ai.nav.bake.start_m` | 256 m, as `ai.nav.ring.load_m` | radius outdoors |
| `ai.nav.bake.keep` | true | keep valid tiles of an earlier bake (section 5) |

**Recommendation: a switch first.** `all = true` until the owner has seen it, then a one-line change of the default. ("Off until validated"; 3c is not in main yet.) Change the declared default, not the base mod's `tunables.ron`: `run_overrides` (`perf/tunables.rs`:296) takes only the user file, files and `--set`.

**The "nothing changed" stamp** (batch 7, `mw_bake/src/finish.rs`:34-38) hashes every tunable in the store, so all three count once they are in the catalog. An edited `start.ron` should count through the profile fingerprint: not checked for the base folder, so test it.

Where to cut: NAV:1173 `bake.class_products(...)`. Add `NavBake::class_products_in(worldspaces, class, &TileArea)`; `TileArea::All` gives today's list.

## 2. Who reads tiles or assumes they exist
| Reader | Verdict |
|---|---|
| `nav.links` (from placements), water and its solids (cells, collision), failure counts, `nav.stats`, `level:` scenes (own tiles), `has_tiles` after 3c | fine |
| `nav.routes` and their costs (`nav/routes.rs`) | fine: from the path grids, no tile read |
| `finish` and `last_finish` (batch 7) | fine: checks only what the manifest lists; `nav-live` is not watched |
| `NavReport` line (NAV:979, :1004) | misleading: "N tiles" becomes the few. Print "N of M prepared, K kept" |
| **The manifest** (`Baker::manifest`) | **breaks**: holds only this session's products, so an old full bake would lose its tiles. Section 5 |
| Path queries (`sf_nav/src/service.rs`:519) | degrades: a path ends at the covered edge, asked again when a tile arrives (3b) |
| `nav.path`, play scripts | degrades: partial until the tile is there. Scripts wait for "waiting 0, building 0" in `nav.stats` |
| Bodiless actors' `snap` (`logical.rs`:371) | degrades: None = the actor waits, by contract |
| Followers through a door (`follow_doors.rs`:477) | degrades: no free spot found without a tile under the landing. The wait in section 4 covers it if the tiles come before the party is placed: test that order |
| Followers walking (`follow.rs`:227), errands, lamp rounds, seats, reactions, chase, flight | degrade: no nearest point, so refused or tried later. (retries not read for all) |
| Doors, travel, jail, saves, console teleport | fine: all send `StartTravel`, so the fade waits |
| Tests on real Balmora (`spot_reach_tests.rs`:80, `seat_at_table_tests.rs`:72) | **quietly broken**: a missing tile returns None and the test skips. Make them say "needs a full bake" |

## 3. What must be a root
All present, whole world, without a tile asking:
- `mw.nav.cell`: every cell under each extent, empty ones too (`cell_keys` NAV:486, NAV:1169); `mw.nav.space` per worldspace and `mw.nav.agents` (just above and below it).
- `collision.cook`: every referenced model with an importer (`collision_keys(&paths)`, BB, before nav).
- `terrain.tile` level 0: `bake_exterior`, before nav;
- These are the four pinned steps (`nav/live.rs`, `tile_builder`).

No new root. Add one guard test: bake a made-up world with no tiles, then build **every** tile from the finished bake: none may fail with `NotInBake`. If later work moves collision or terrain to after the start of play, tiles there fail until they leave the ring.

## 4. The wait
**Seam that exists:** `RevealHolds` (REV:178): a named source keeps both covers up, the loading screen (PH:182) and the door/save fade (FADE:416). As the GI volume does (`gi_volume.rs`:37). No change in `phase.rs` or `fade.rs`.

**New `sf_nav_bevy/src/arrival.rs`**, added by `NavRingPlugin`, runs after `NavSystems::Residency`, only while `RevealGate::is_holding()`:
- Place: the target of `FadePhase::Hold { to, .. }`; else `PlayerPlace`.
- Pending while any key of `ring().layout().tiles_within(&place, m)` has a state that is None or `Building`. `Unbaked`, `Empty` and `Failed` count as settled, so holes outside a small room do not hold.
- `m = min(ai.nav.arrival.wait_m, ai.nav.ring.load_m)`: a tile beyond the ring is never asked for and would always wait for the cap.
- `holds.set("nav", pending)`, cleared when no cover is up. The gate's 3 clear frames (`SETTLE_FRAMES`) cover the first frame's gap.

| Tunable | Default |
|---|---|
| `ai.nav.arrival.wait_m` | 64 m [G]; about 45 tiles outdoors |
| `ai.nav.arrival.max_wait_s` | 5 s [G], counted from `RevealGate::cpu_ready()`; 0 = never wait |

**At the cap:** release, one warning with the number of missing tiles, the world shows, building goes on nearest first, people there stand until theirs arrives. Behind it stay the gate's 10 s after the cells (REV:88) and the fade's 10 s in all (FADE:159).

**Fast pace:** RES:385 becomes `loading = scheduler.in_burst() || arrival.waiting`: 4 threads, no rests, no swap limit. Adding stays in the normal 0.5 ms a frame, about 11 tiles [C from 0.043 ms each, L].

**Time [C, at 23 ms a tile]:** 45 tiles on 4 threads = 0.3 s, plus opening the builder once (one small file per worldspace: not measured). The rest of the 256 m ring (609 tiles [L]) then takes about 28 s on one half-busy thread, near ones first.

- **A save far from the start, an interior:** same path (fades). A whole interior: median 18 ms, worst 0.8 s [L]. A second visit reads `nav-live`.
- **No loading screen** (running): nothing waits, as in 3c. All teleports found use the fade.
- **Full bake:** the wait covers only reading the near tiles, tens of ms or less [G].

## 5. Re-bake over an earlier full bake
Today it would lose them (section 2). Fix inside `bake_nav`: `NavSetup` gets `earlier: Manifest` (BB already loads it for `check_folder`: one hook line). After the start tiles: take the earlier `nav.tiles` keys that `NavBake::has_tile` still knows and that were not asked for; keep those whose `baker.cached(key)` answers (inputs unchanged, nothing is built), in parallel, and pass them to `baker.bake`: all hits, so they land in the manifest. A tile whose wall moved is dropped and is built in play. Never copy keys blindly: an old tile would hide a mod's change.
`keep=false` leaves them out of the manifest only; a later `all=true` finds them in the store. So the owner can look without a new full bake.

## 6. Slices, one commit each
A any time. B and C after 3c is green; B after batch 7 is merged (BB changed there).
**A. The start is data.** Record, `start.ron`, `places()`, `play_options` uses it.
Tests (made-up cells): door out; door renamed; exact place indoors; a mod patches the start; an unknown cell is a clear error, no crash.
**B. The bake makes the start area only, and keeps old tiles.** `TileArea`, three tunables, `keep`, report line, the two Balmora tests' message.
Tests, made-up world with two far places and a room: only near tiles made; start indoors = the whole room; `all` = today's list; every left-out tile builds later and equals the full bake's bytes; full then limited keeps all; a moved wall drops only its tiles; no start record = no tiles and no failure; changed `start_m` changes the stamp (after batch 7).
**C. The cover waits.** `arrival.rs`, two tunables, fast pace.
Tests, stub builder: opens when near tiles are in, far ones do not hold; opens at the cap when the builder never answers (loading and fade); holes and failures do not hold; fast pace while waiting, normal after; radius above the ring's; 0 = no wait.
**D. After the look:** default `all = false`; wiki, `nav.md`, CHANGELOG, ledger.

**The look:** `bevyrrowind bake --set ai.nav.bake.all=false --set ai.nav.bake.keep=false`, clear `nav-live`, New Game, walk out of Seyda Neen, enter a house, then load a save in Balmora. Do people walk when the screen opens? Does anyone stand noticeably long? Does running feel as before?

## What a player sees
The first preparation is shorter by almost the whole tile step (185 s in the order's log; the start's 609 tiles are about 1 s on 16 threads [C]). The first visit to a new place may load up to about a second longer. There, people some way off may stand a while before they move.

## Risks
1. 23 ms a tile is derived, not measured alone; on a weak 4-core machine a town's ring may take over a minute.
2. Four builders can slow other loading work. Tiles count under "pipelines" in the `reveal:` line: log their wait separately.
3. `nav-live` has no size cap; a whole exterior is about 305 MiB [L]. A line in `docs/bugs.md`.
