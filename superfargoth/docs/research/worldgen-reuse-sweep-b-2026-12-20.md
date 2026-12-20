# Worldgen reuse sweep B (2026-12-20)

Scope: is Magna Urbis (MU) the best base for settlements and roads, and what recent (2024-2026, any star count) projects cover our gaps: wilderness POIs, per-culture names, roads between settlements, ruins. Everything below was read this run (clones in the session scratchpad `sweep-b/`); "U" = unverified.

## Magna Urbis baseline

- Repo `dunkean/magna-urbis`: AGPL-3.0 (`LICENSE`), pushed 2026-12-19, **94 stars** (GitHub API, this run; the "9 stars" figure is stale), Rust workspace (`rust/crates/`: core, geom, graph, houses, terrain, neural, wasm, ...). Browser + desktop app.
- README "What it generates": relief, rivers/lakes, climate, rank-size settlement hierarchy, one regional road network, farms, hamlets, chapels, inns, ferries and "remote places on summits, islets or cliff ledges", 115 cultures, town quarters/parcels/buildings, labels as their own layer, Azgaar FMG import. (README.md of the clone.)
- MU already owns a POI-like module: `rust/crates/core/src/settlements/remote.rs:1-16` (remote places: temple on a summit, tomb in a gorge, "lost ruins deep in a forest", templates in `activities.json` with a `remote` block, situations as predicates on the planning grid, kept "far from the settlements and from each other"). So "wilderness POIs" is not empty in MU; what is missing is generic camps/mines/shrines by biome and reachability as our own data.
- Output is 2D plan + building volumes, not prefab-kit pieces; kits and fixed-seed growth are our adaptation layer (unchanged by this sweep).

## Table

| Project | What it does | Lang | Licence | Last activity | Stars | Gap | Verdict |
|---|---|---|---|---|---|---|---|
| [dunkean/magna-urbis](https://github.com/dunkean/magna-urbis) | Region to roof chain, 115 cultures, remote places | Rust | AGPL-3.0 | 2026-12-19 | 94 | settlements, roads, some POIs | baseline |
| [Azgaar/Fantasy-Map-Generator](https://github.com/Azgaar/Fantasy-Map-Generator) | 2D world map; markers (POI) generator with ~40 types; per-culture name bases; route cost model | TS | MIT (`LICENSE:1`) | 2026-12-19 | 6.3k | POIs, names, routes | complement MU (port idea + data) |
| [emoryy/namegen](https://github.com/emoryy/namegen) | Markov/lexifer place-name candidates from real corpora, per-style TOML profiles, rejects real places/words | Python | MIT | 2026-10-07 | 0 | names | complement MU (offline name tool) |
| [TheJanusStream/symbios-tensor](https://github.com/TheJanusStream/symbios-tensor) | Tensor-field roads over a heightmap, blocks, lots, terrain carving, road meshes, keep-out discs | Rust | MIT | 2026-11-08 | 8 | town streets on terrain | complement MU (alt street engine, Rust, same stack) |
| [TheJanusStream/symbios-shape](https://github.com/TheJanusStream/symbios-shape) | CGA shape grammar engine, `I("asset")` instances | Rust | MIT | 2026-11-08 | U | kit output from lots | port idea / candidate dep |
| [Tamimasados/simple-road-network-generator-for-games](https://github.com/Tamimasados/simple-road-network-generator-for-games) | 3 tiers of points, Delaunay + MST, A* with hard max grade, JSON export | JS (1 html) | none stated | 2026-10-07 | 0 | roads between settlements | port idea (no licence file) |
| [PCGEx/PCGExtendedToolkit](https://github.com/PCGEx/PCGExtendedToolkit) | UE PCG graph theory, A*/Dijkstra over clusters; roads are in a paid add-on | C++ | MIT core | 2026-12-18 | 723 | roads, graphs | skip (UE-bound; ideas only) |
| [jmkent/map-generator](https://github.com/jmkent/map-generator) | Terrain-first single village, ford, approach roads | TS | no licence file | 2026-07-19 | 0 | village on terrain | skip (no licence, one village) |
| [TheDuckCow/godot-road-generator](https://github.com/TheDuckCow/godot-road-generator) | Road meshes, intersections, Terrain3D flatten | GDScript | MIT | 2026-12-06 | 1.3k | road meshes | skip (Godot-bound) |
| [Burrichen/Settlement-Generator](https://github.com/Burrichen/Settlement-Generator) | Dice-table tabletop settlements, naming system | Rust | U | 2026-12-14 | 0 | none (no terrain) | skip |
| CityGenAgent arXiv 2602.05362, WorldStream 2610.28827, WorldClaw 2608.05248 | LLM-program city / world generation | n/a | paper only | 2026 | n/a | layout from text | skip: arXiv pages list no code (fetched) |

## Depth

**Azgaar FMG (POIs, names, routes).** Rewritten TS tree under `src/model/`.
- `story/markers-generator.ts:338-360` defines the config contract (`type, min, each, multiplier, list, add`); `:578-585` is the `ruins` entry; ~40 types follow (mines, dungeons, caves, sacred forests, brigands, inns, bridges, lighthouses...). `:748-760` shows the generic loop: candidates from a `list` predicate, quantity from `each`/`min`, optional weights, random extraction. No spacing or reachability test in this loop (`extractAnyElement`, `:781`), and cells are a 2D Voronoi map, not a heightfield. Verdict: copy the data shape (type, candidate predicate, density, weights) into our POI rules file; the predicates are ours.
- `economy/routes-generator.ts:327-341` land path cost = distance x habitability x height modifier x existing-connection discount (0.5) x burg bonus. Same idea as least-cost roads; river and sea routes at `:350-360`. Cell graph, not a heightfield.
- `society/names/names-generator.ts:19-80`: per-base Markov chain, sound rules, people/places/waters corpora, `getWord` free-name check. Name bases are data. Note `LICENSE` is MIT while the GitHub API reports NOASSERTION.

**namegen (names).** `README.md:1-3` (candidates from corpora, an LLM only curates), `profiles/cornish-tin.toml` (engine markov, corpus file, order 3, length bounds), `src/namegen/engines.py:35` markov, `README.md:392-398` licences: code MIT, corpora GeoNames CC-BY 4.0, WordNet and CMUdict. Bakes names offline in the scrib-worldgen tool; cultures are TOML profiles, which matches "content is a text file". Its corpora are English/Cornish/Finnic/Irish/Highland (`corpora/`), so Morrowind-style cultures need new corpora.

**symbios-tensor (roads on terrain, Rust).** `README.md` pipeline: tensor-field tracing, graph rationalisation with max-grade clamp, blocks, lots, carving, Steiner pruning, road meshes. `src/tracer.rs:116-160`: `water_level` and `keep_out` discs (no street enters a plaza or landmark ground), so a fixed hand-made core can be a keep-out, but there is no way to seed it from existing road edges (U: no API found; `existing_node` at `tracer.rs:197` is internal). `Cargo.toml`: MIT, glam 0.33, no Bevy dependency. Gap versus MU: MU has culture plans, walls, bridges, quarters; this is a single street style (contour + gradient). Use as a second street engine for hill towns, not a replacement.

**symbios-shape (kit output).** `README.md`: CGA subset in pure Rust, MIT (`Cargo.toml:7`), `I("finial")` places a named asset instance: a lot-to-prefab path. Same author family as symbios-tensor (lots feed it). Not read beyond README and manifest.

**Tamimasados road generator.** `README.md` features list; `index.html:620-700` `findTerrainPath`: A* where a step above `maxGrade` is illegal, forcing switchbacks. Single file, no licence file, so ideas only: the hard-grade rule and the 3-tier MST plus extra links are worth copying in our road pass.

## What this changes

1. Nothing beats MU for towns. Do not replace it.
2. POIs: write our own biome/slope/distance rules as data, using FMG's `list/min/each/weight` shape; MU `remote.rs` stays the source for dramatic-ground sites. Add a reachability step (our least-cost road pass) which neither project provides.
3. Names: put namegen (MIT) or FMG name bases into scrib-worldgen as the per-culture generator; needs culture corpora.
4. Roads between settlements: MU's regional network stays; adopt the hard max-grade A* rule (Tamimasados idea) if MU's grade handling is weaker (U: not checked against MU `settlements/roads/`).
5. The Symbios stack (tensor, shape, ground) is a MIT Rust alternative worth a spike only if MU's street output cannot take kit lots.

## Open questions

- MU `settlements/roads/` grade handling not compared line by line.
- symbios-shape API for kit pieces and symbios-tensor fixed-seed growth were not tested.
- GDMC (Minecraft settlement competition) entries could hold terrain-adaptive settlement code; the search found no 2024-2026 repo (U).
