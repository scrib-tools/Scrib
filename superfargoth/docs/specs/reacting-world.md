# The world reacts: states on things, ground and bodies (`sf_effects::world`, `sf_reactions_bevy`)

Status 2026-12-25: option A chosen by the owner and built, off in the game (`magic.world.enabled`), on in scene `level-world-reacts`; nobody has looked yet. The research
below was done **after** the building, and changed it in one place (water). Joined to used objects by [fire-and-things.md](fire-and-things.md).

## Industry comparison

Code opened 2026-12-25, at the linked commits. All of these are released games or the base game of an engine.

| Source | How it does it | Ours |
|---|---|---|
| Brogue CE, [Time.c](https://github.com/tmewett/BrogueCE/blob/6a28a1e045ffc50e74ed68bbecb75144208bbb42/src/brogue/Time.c) (`exposeTileToFire`, `exposeCreatureToFire`), [Globals.c](https://github.com/tmewett/BrogueCE/blob/6a28a1e045ffc50e74ed68bbecb75144208bbb42/src/brogue/Globals.c) (`tileCatalog`) | One table row per kind of ground: chance to catch fire (grass 15, dead grass 40), what it turns into, flags such as "puts fire out". What burnt is used up. Whoever burns lights the flammable ground they step on; on ground that puts fire out nobody catches fire | **Same:** rows of data, used up (`state.burnt`), water wins. **Differs:** we have no chance, the time is fixed; a burning body lights nothing (option B) |
| Veloren, [comp/buff.rs](https://github.com/veloren/veloren/blob/7534cf6630c8a670aa5b5e21090ec59cd4479d25/common/src/comp/buff.rs) (`BuffKind::effects`), [buff system](https://github.com/veloren/veloren/blob/7534cf6630c8a670aa5b5e21090ec59cd4479d25/common/systems/src/buff.rs) | Burning, frozen, chilled and wet exclude each other: wet makes immune to burning and lowers the grip, frozen slows. Any water puts a body out. Burning spreads by touch, by chance and each time shorter, not to allies where friendly fire is off; the first culprit is left out on purpose, because people then hated the victim | **Same:** wet, burning and chilled as states, slow and slippery. **Was missing: real water; built now.** **Differs:** wet is not slippery, only ice is |
| Cataclysm: DDA, [map_field.cpp](https://github.com/CleverRaven/Cataclysm-DDA/blob/f41132807c8400c8029dc2da98f024f18e141aa6/src/map_field.cpp) (`fd_fire`), [field_type.json](https://github.com/CleverRaven/Cataclysm-DDA/blob/f41132807c8400c8029dc2da98f024f18e141aa6/data/json/field_type.json) | Three sizes of fire, each its own light and look; fuel makes it last; wind keeps it from spreading against itself | **Gap:** one size, no wind (slice 5 of fire-and-things) |
| Luanti's base game, [fire/init.lua](https://github.com/luanti-org/minetest_game/blob/2617ea9081882955f16a98bb0298fab656e351eb/mods/fire/init.lua) | Groups `flammable` and `igniter`; every 7 s a chance of 1 in 12; fire is off by default when several people play | **Same:** groups are our tags. **Noted:** spreading fire has its own switch there; ours has one switch for everything |
| Space Station 14, [FlammableComponent.cs](https://github.com/space-wizards/space-station-14/blob/c3b41a2d336b82b05f04c18605e943fd04dc599e/Content.Shared/Atmos/Components/FlammableComponent.cs) | A thing says by itself whether it passes fire on (default no); strength adds up to a ceiling; a person can drop and roll, 2 s without control, to put themselves out | **Same:** passing on is a field (`gives_off`), bodies do not. **Gap:** no strength, no way to put yourself out but water |
| NetHack 3.7, [zap.c](https://github.com/NetHack/NetHack/blob/b63ec1faa7ed7589c5d3f2dc19c154ab6e13f800/src/zap.c) (`zap_over_floor`) | Fire turns water into steam and dries it up; frost makes ice of it that can be walked on and that melts | **Same** for puddles and patches. **Gap:** lakes and rivers do not freeze |

Not opened, their hosts are blocked here: Zelda's talk of 2017, the Far Cry 2 fire interview, the rules of Divinity and Baldur's Gate 3. No claim rests on them.

**What the comparison changed:** a body in the world's water, however deep, is met by `place.water`: it goes out and cannot be lit there.
Before, only a level's puddle did that. **What it confirmed:** states and reactions as data, "wet" before "burning", burnt for good.
**Kept different on purpose:** no chance. The same strike does the same thing for every player in co-op, and a player can plan with it.

## Reuse check

- **Bevy:** nothing of the kind. **Crates:** one search on crates.io (2026-12-25, "bevy reaction element") showed nothing for it; not a full survey.
- **Projects:** those above were read for their rules. No code was taken: they work on grids of tiles or on fixed lists in code.
- **Ours, used:** tags, sources and conditions of `sf_effects`; `MoverParams`; particles of `sf_fx`; who is in the water: `sf_swim_bevy::InWater`.

## Owner

Page: `docs/reviews/sheet-world-reacts-2026-12-25.html`. **Answer, 2026-12-25 15:19: "A first, we'll do B later. Fire can burn us and
our friends. We should have burning grass early though. Freezing water (lakes) is for later".** So friends burn too, always, not as
a setting that starts off as the page suggested.
Before, 2026-12-23 (sheet of magic, noted in `items.md`): "Magic changes the world (wet, burning, frozen, pushed; people react). A **later
stage** with its own research pass, shared with water and weather"; "In co-op, spells combine through that world state. Friendly fire is an option."

## Design (as built)

- **Records** `sf.effects.state` and `sf.effects.reaction` (`sf_effects::world`, fields documented there), registered by `register_kinds`.
  All reactions that match are judged against what the carrier had before; then all they take ends, then all they give starts.
- **Rest state:** an own tag that is a state's tag runs while nothing else does; a wider state given to it is the rest state
  (a puddle given `state.wet` is a puddle again).
- **Host** `sf_reactions_bevy`: `Reacts`, `Stimulus`, `StartOver`, `Rain`, `Bathed`, `WorldRulesRes`; tunables `magic.world.*`; off until `magic.world.enabled`.
- **Tags the code sends:** `weather.rain` to what stands under the open sky, `place.water` to who is in `Bathed`. What they do is a reaction.
- **Slippery ground:** `MoverParams::grip`: velocity half-lives / grip, no rate-capped steering; the body still turns at its own pace.
- **Slowing** is the state's own field, `pace` (`MoverParams::pace`: a share of the asked velocity), not an effect's: no stat has to exist for it.

## Burning grass (IN40; built 2026-12-25 but for the blades; awaiting the owner's look)

**Industry comparison** (opened 2026-12-25, commits as in the table above). Brogue CE `Globals.c` `tileCatalog`: grass is a layer of its own over
the ground with a chance to catch fire (grass 15, dead grass 40, hay 50) and is used up by the fire (`TM_VANISHES_UPON_PROMOTION`). Luanti `fire/init.lua`: a flame
removes the flammable node beside it, plants are in the group `flammable`. Cataclysm: DDA `map_field.cpp`: wind keeps fire from
spreading against itself, unless it is weak or the place is sheltered. **Ours:** used up as in all three; grows back (a time in the record); no chance, as above; wind later.

**Reuse check:** patches, states and reactions of this page carry it; `sf_groundcover` knows what grows where. Read in the code, not run:

**As built:** cells `sf_reactions_bevy/src/turf.rs` (`Turf`, `TurfCell`; tunables `magic.world.turf_cell_m`, `turf_cells_max`); plants `sf_groundcover_bevy`
`Cleared` (`residency.rs`); game `mw_exterior_bevy/src/reacts.rs` (`grow`, `wild`, `lawn`, `scorch`). Corrected on the way: a level's land has no layer map and is not
the exterior worldspace, so no plants grow on a level; there a flat object tagged `place.turf` is ground that grows its other tags. Scorched ground lasts 90 s (a guess).

- **Ground that burns** (`sf_reactions_bevy`): a host's hook answers for a point: height of the ground and tags of what grows there (`material.grass`).
  Today what a state gives off makes no patch (`step`: `bare` needs `from.is_none()`). New: where tags arrive and would do something else to ground *with* those tags than
  without, the cells in reach become patches on a fixed lattice, one per cell and worldspace, own list beside `Awake::patches`. A water bolt then puts burning cells out through the reactions that exist.
- **Ceiling:** tunables for the cell's side and the most cells. Full: nothing new catches and no cell is dropped, so a fire on a meadow ends by itself. To start with (guesses): 1.5 m, 150 cells
  (a circle of about 10 m), burning 3 s, passing on after 1.5 s.
- **Records:** `burning_grass` (tag `state.burning`, gives off `spread.fire`, leaves `scorched_grass`), `scorched_grass` (tag `state.burnt`, ends: the patch goes, the grass is back). Bodies in reach catch
  fire by the reaction that exists, whoever's side they are on.
- **Plants with a model** (`sf_groundcover_bevy/src/residency.rs`): a tile keeps its instances on the CPU, so `write_block` can write zeros for those inside a
  scorched cell and the real slots when it ends; only touched tiles are written again, none is scattered anew (that would blink).
- **Blades** (`blades.rs`): a field has a density image of 0.5 m cells. **Open:** whether `bevy_grass` takes a changed image without starting the field again (`edit.rs`, "density_map changes"). Generated worlds grow blades only.
- **What grows here for the game:** `Scatterer::density_at` over `GroundcoverSource::ground`, summed over the species.
- **Scene:** the lawn in `level-world-reacts` (flames, no plants); plants that go: outdoors in the game with the switch on. Each burning cell is one emitter: count them against `fx.max_instances`.
- **Not in it:** scorched ground has no look of its own; wind; saves; towns.

## Next

1. Blades of grass that go where it is scorched (**Open** above); a scorched look for the ground.
2. Later, by the owner's word: B (burning people run for water and light what they touch, wind drives fire), lakes that freeze.
3. Lightning in water, states in saves, a look for ice and burnt surfaces.
