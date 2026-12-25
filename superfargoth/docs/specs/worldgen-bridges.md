# Bridges of a generated world (WG-BR1)

A road of a generated world stops at a river: the ribbon skips the stretch (`sf_worldgen::roads` `Span`) and nothing carries
it. This makes the deck: from the road's crossing, the shown ground and the water's level, as plain pieces a game can walk on.

## Owner

- 2026-12-25, 09:40: "we need to go as fast as possible ... cram as many features ... Same for world generation etc." The
  order's row 2 (`docs/briefs/lanes/world.md` on `claude/orders`) asks for "Roads and places in it".
- 2026-12-25, evening, on the page `docs/reviews/sheet-bridges-2026-12-25.html`: **way C**, by road and river: planks for a path, stone for a
  big road over a wide river; railings only where a fall would hurt.
- Decided by the agents, owner to confirm: "a path" is a road of up to 2 m, "a big road" one of 3.5 m or more, a "wide" river 8 m of water or more, everything between is timber; a fall
  hurts from 3 m on. All are numbers in the file. By width, not by
  class: a small world calls its cart roads `track` too, and no bridge of it would have been stone.

## Industry comparison (sources opened 2026-12-25; epicgames.com, 80.lv and wikipedia.org were not reachable)

| Source | What it does | Taken, or why not |
|---|---|---|
| Magna Urbis, `scrib-worldgen/vendor/magna-urbis/rust/crates/core/src/settlements/roads/deck.rs`:14-24 | says where a crossing is and of which kind, turns it to 45 degrees or more against the river, keeps half a cell of dry ground at each end; draws nothing | the crossing is its answer, never moved here |
| [OSM2World `BridgeModule.java`](https://github.com/tordanik/OSM2World/blob/ac4473ce0c107c4ab42385bff8fb23fc0169445c/core/src/main/java/org/osm2world/world/modules/BridgeModule.java) :78, :139-141, :200, :245 | the road's own outline as deck, 0.2 m thick; piers 0.7 of the width, evenly spaced, at most 50 m apart, under the deck | even spacing, piers from the deck down; ours reach the real bed (theirs stop at a fixed depth, by their own comment a gap) |
| [Luanti mod pathv7 `init.lua`](https://github.com/paramat/pathv7/blob/977f5b831c0af654420b4cdad95f27851f4a83ce/init.lua) :324-355 | a path over water becomes planks with beams below; columns go down until they meet stone | the same: planks, beams, posts to the ground |
| [Godot Road Generator `road_container.gd`](https://github.com/TheDuckCow/godot-road-generator/blob/7cbefde04e57a84499c5d8ba636c9cb4fd7d22c0/addons/road-generator/nodes/road_container.gd) :83-87 | an underside of a given thickness under any stretch of road | thickness is data |

No source on a shipped game's bridges could be opened in this run: said here, not filled from memory.

## Reuse check

- Bevy and crates: nothing makes bridges. OSM2World (MIT) is Java and one box per pier: method only, no code taken.
- Ours: `Centreline` (`roads.rs`), `WaterMask`/`GuideWater` (`water.rs`), stand-in models that stream, collide and cast shadows
  (`standin.rs`, class `WORLD_HOUSES`). So a bridge is a list of placements, no new way of drawing.

## Design

1. **File** `bridges.toml` in the world folder, copied from the file the world's recipe names (`bridges = "..."`), like
   `materials.toml`. Rows `[[kind]]`, the first that fits a crossing is taken: road classes, the road's width, the water's. A row says thickness, board
   length, posts, railing, colours. One more kind of bridge needs: a row.
2. **Where the deck runs.** The water on the crossing's line (rivers by width, lakes, the sea) plus `abutment_m` each side; the ribbon gets
   that shorter stretch, so the track runs up to the deck.
3. **Height.** Ends on the shown ground. Between them a straight line plus a parabola, as low as clears the middle of the water by `clear_m`, its edges
   just so, and the ground everywhere; never steeper than `grade_max`. What cannot be both is counted and named, not hidden.
4. **Pieces**: boards (tilted boxes), post pairs from the deck into the bed, railing on both sides where the fall is `rail_from_m` or
   more. Boxes stay inside a unit look, scaled by the placement.
5. **Two decks in each other** (streets that cross on the brook): one is built when the ends of the other are within `share_m` of its ends on
   both banks; the greater road's, then the wider, then the shorter. The other street stops at the banks. Further apart: both are built, and lie in each other.
6. **Stone.** A row with an `arch` table stands on arches instead of posts: as many as the water needs at `span_m` each at most, with a pier
   between two. An arch is a ring of leaning boxes along half an ellipse, its feet under the water's level, its top under the deck; masonry fills what is
   between ring and deck, set back a little so the ring shows, and the banks up to the first arch. The deck's `clear_m` then counts from the ring. The
   railing is a solid wall. No new mesh: boxes, as everything here.
7. **Later**: a game's own models per piece, fords.

## Tests

A made-up river across a flat and a sloped road: the deck clears the water, meets both banks, has no step a walker cannot take, posts end in the
bed; the ribbon ends where the deck begins; a crossing without water gets no deck; of two decks in each other one is built. Stone: under each arch the
water is open, piers and banks reach the bed, no hole between ring and deck, a wide river gets more arches; a path and a brook never get stone. On the baked worlds: how many decks, how many too steep.
