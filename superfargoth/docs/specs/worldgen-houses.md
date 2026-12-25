# Houses of a generated world (WG-HS)

Real houses on the lots that `worldgen-houses` lays out (`buildings.json`), in place of the grey stand-ins of WG-G3. **Nothing is built
yet.** The stand-ins came first, without research; this is the missing step.

## Owner

- 2026-12-25, 09:40: "we need to go as fast as possible ... Same for world generation etc."; the order's row 3 (`docs/briefs/lanes/world.md` on
  `claude/orders`): "Buildings in those places ... Grey houses are fine". That covers the stand-ins, not what follows them.
- Page `docs/reviews/sheet-world-houses-2026-12-25.html` (a stock, made for the lot, or by hand; can one go in), no answer yet.

## Industry comparison (sources opened 2026-12-25; gamedeveloper.com, sidefx.com and ianlondon.github.io were not reachable)

| Source | What it does | Taken, or why not |
|---|---|---|
| Daggerfall Unity [`RMBLayout.cs`](https://github.com/Interkarma/daggerfall-unity/blob/509126a07fef1810df23238afc29442627b01064/Assets/Scripts/Utility/RMBLayout.cs#L827-L880) :842-880 | finished models by number from the map's records; an imported model of a mod replaces one (:870); the rest is merged into one mesh (:878) | a game's or mod's own model wins on a lot; merging is `sf_world`'s work already |
| Daggerfall Unity [`DaggerfallInterior.cs`](https://github.com/Interkarma/daggerfall-unity/blob/509126a07fef1810df23238afc29442627b01064/Assets/Scripts/Internal/DaggerfallInterior.cs#L134-L141) :75, :140 | the inside is its own scene, laid out from the door | not taken: the engine's rooms fit their own walls, so no second place is needed |
| [mg_villages `villages.lua`](https://github.com/Sokomine/mg_villages/blob/11dbd55a534dcce77235d94ba83753caba621fc0/villages.lua#L80-L140) :80-140, `add_default_village_types.lua` :528-547 | weighted draw from a list of finished houses per village type, `pervillage` as a ceiling | way A of the page; the ceiling is Magna Urbis's programme already |
| [OSM2World `ExteriorBuildingWall.java`](https://github.com/tordanik/OSM2World/blob/ac4473ce0c107c4ab42385bff8fb23fc0169445c/core/src/main/java/org/osm2world/world/modules/building/ExteriorBuildingWall.java#L464-L490) :464-490, `BuildingPart.java` :482, `roof/Roof.java` :113-133 | walls and roof from the outline; windows none, painted, then modelled by detail level; rooms only at the two finest | detail by distance: rooms and openings are the first to go |

No source on a newer shipped game could be opened in this run: said here, not filled from memory.

## Reuse check

- **Magna Urbis `crates/houses`** (vendored in `scrib-worldgen`, unused): 267 recipes in 32 packs. Run 2026-12-25 with
  `cargo run --release -p magna-urbis-houses --example houses -- <recipe>`: eight recipes (`EUR-NOR-B01` to `B04`, `B09`, `EUR-MED-B01`, `B03`, `B04`), 0.09 s
  for all, each a scene with walls cut by their doors, rooms, stairs, roof mesh and materials by name; their walls, roofs and doors draw as 48 to 516
  triangles. `placement::place_batch` takes a lot, its access, culture and ground. Its README calls it "a prototype under validation": a refusal is an answer to handle.
- Rules of the repo: no own house generator; AGPL code stays there, only files cross over. What it generates is our data.
- `crates/settle` already fits a game's own models (a kit) onto lots: that is how a game's model wins.
- Scrib has no reader for such a scene; `standin.rs` knows plain shapes only.

## Design (waits for the answer: ways A and B need 1 and 2, way C only 3)

1. **File.** `worldgen-houses` writes the houses' models beside `buildings.json`: parts by material name (walls, roof, floors, doors), metres, the floor at 0, plus
   doors and rooms as named places. `buildings.json` format 2: a house names a model or, as now, a look.
2. **Reader** in `sf_worldgen`, Bevy-free; the game shows it like any other model (stream, collide, shadow). Material name to surface is a text file, so one more needs a row.
3. **Which house on which lot:** a stock (A), `place_batch` per lot (B), a kit (C). Culture to pack is a table in the world's recipe. Refused lots keep a named
   stand-in and are counted.
4. **Later:** detail by distance, windows, furniture, people living in them.

## Tests

A made-up two-room house: its door is a gap a walker passes, its rooms are reached from the street, roof and walls leave no hole; the same seed gives the same bytes;
a lot no house fits is counted. On the baked worlds: houses, refusals, triangles, distinct models.
