# Trees that look the same near and far: state (branch `claude/after-trees`, after version 1)

**In `claude/after` since 25 December, 11:25 Bangkok**; what ran on the merge: `moves.md`. Next for this lane: `claude/after-parkour` (designed, a draft, nothing built).

**For the owner:** scene `level-forest`, camera `glade` or `wood`, panel with Insert: switch the five tree rows off and on. Do near and far trees look alike, change over without a jump, sway in the wind and get wet together?

The order: `people.md` on `claude/orders`, "AFTER V1". Spec: `superfargoth/docs/specs/big-world-rendering.md`; tried and measured: `docs/ledger/bigworld.md`.
The branch holds `main` 238dcb31e (batch 18) since 25 December, 10:00 Bangkok; the climb lane's near trees (#35) came with it. **CI never ran on it.**

**Row 1: the laptop's version** (`render.foliage.light_through`, e19e8f78b of `night/batch14`) is in; its line in `docs/bugs.md` comes with `main`.

**Built, each a live switch, off in the game, on in `level-forest` (panel: Insert). Nobody has seen any of it; no ms measured.**
Try them: `bash bevyrrowind/tools/owner_launch.sh scene level-forest`, camera `glade` or `wood`.

| Row | Tunable, panel row | Look for |
|---|---|---|
| 2 one light near and far | `bigworld.impostor.mesh_light`, "Lit like the near trees" | towards the sun: do the trees behind the change-over keep the brightness of those before it? Does a card's leaf pattern flicker while you walk? |
| 2 shade of crowns | `bigworld.impostor.crown_shade`, "Crowns shade themselves in the pictures" | hour 7 or 18, towards the sun: are the far trees as dark as the near ones? |
| 3 a soft change | `bigworld.mesh.fade_out`, "Near trees fade out as their pictures come in" | share at 0.5, walk to the wood: does a tree still jump? |
| 4 wind | `bigworld.wind.enabled`, "Wind in the trees" and its sliders | do near trees and pictures sway alike, does one jump where it changes? Do leaves tear off their branches? |
| 5 rain | `bigworld.impostor.wet`, "The tree pictures get wet too", and buttons "Everything soaked / damp / dry" | soaked: switch it off and on: is there a pale ring of dry trees between near and far without it, and none with it? |

Not in them (spec "One light near and far", "Shade of a crown on itself", "A soft change", "Wind"):
- Normal maps and roughness textures are not in the cards; far cards cast nothing; the ground's far forest has its own light.
- A near tree's shadow goes at once. The first frame of a new batch draws none of its trees: a flick of the wind's switch flickers once.
- Wind: normals do not turn; the culling boxes are the calm tree's, so a bent top can vanish at the picture's edge.
- Rain: snow and ash lie on near trees, not on the pictures; the ground under near trees gets as wet as the open.
- Seen, not touched: the statics' far pictures (`capture`) mix the empty texels' normal into their mips; `capture_lit` weights by coverage.

**Checked (no CI):** tests of `sf_bigworld_bevy`, `surface_steps` in `sf_weather_bevy`, `forest_lab` in `mw_exterior_bevy`, clippy of both `sf_` crates; GPU test
`rain_darkens_a_mesh_and_its_card_alike`: soaked, a mesh keeps 0.793 of its light, its picture 0.796. The other seven ignored GPU tests ran before row 5 only.
`cargo hakari` and `cargo deny` never ran; no new outside crate.
**After the merge of batch 18** (33 conflicts, none in a file of the trees, all main's side): tests of `sf_bigworld`, `sf_bigworld_bevy`, `sf_lod`, `forest_lab` green (a count of switches in
`sf_bigworld` was red since row 5, repaired); the three census checks, the wiki references and clippy of `sf_bigworld`, `sf_bigworld_bevy`, `sf_lod_bevy`, `sf_weather_bevy` too. The ignored GPU tests did not run again. Merges without conflict into `main` 238dcb31e and `claude/ui` (25th, 10:10).
Never pressed in a game: the panel's console buttons.

**Next:** all five rows are built. The owner's look at `level-forest`; until then a free row of `NEXT.md`.

**Machine:** `apt-get install libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev mesa-vulkan-drivers`; with the last one the ignored GPU tests run on the processor.
`CARGO_INCREMENTAL=0`, debug info off. The first build takes long.

**Lines to add when merged**
- CHANGELOG: Far tree pictures can take the light as the near trees do (`bigworld.impostor.mesh_light`, off; on in `level-forest`).
- CHANGELOG: Near trees can fade into their pictures (`bigworld.mesh.fade_out`, off; on in `level-forest`).
- CHANGELOG: Far tree pictures can take the shade of their own crowns (`bigworld.impostor.crown_shade`, off; on in `level-forest`).
- CHANGELOG: The wind moves the trees, near ones and their pictures (`bigworld.wind.enabled`, off; on in `level-forest`).
- CHANGELOG: Tree pictures get wet in the rain as near trees do (`bigworld.impostor.wet`, off; on in `level-forest`); console `surface set wet 1 all`.
- `docs/bugs.md`: Far pictures of statics: empty texels pull the normals of small mips (`sf_lod/src/impostor.rs` `mip_chain`), above.
