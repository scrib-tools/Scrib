# Leaves and needles that come loose

Status 2026-12-25: slices 1 to 4 built; the game's own trees (5) not. Switch: `fx.leaves.enabled` (off). Scene: `level-fall-leaves` (check LEAF-1),
not seen by anybody yet.

## Goal
Leaves and needles come loose from tree crowns, more in a gust, drift down with the shared wind, lie a moment and are gone. Which tree sheds what,
how much and in which season or weather is a file; one more tree needs a file. Only near the eye, a fixed ceiling, none from a tree under a roof.

## Industry comparison
Code opened on 2026-12-25 (public repositories, at these commits). Sucker Punch's blog on the leaves of Ghost of Tsushima, 80.lv, GamesRadar and the papers on
falling leaves were blocked in that run: known only from search summaries, so nothing is claimed from them.

- **[Veloren](https://github.com/veloren/veloren/tree/7534cf6630c8a670aa5b5e21090ec59cd4479d25)** (veloren/veloren @ 7534cf6, a released open-world RPG). `voxygen/src/scene/particle.rs`:3587: every leaf block near the player sheds 0.0125 leaves a second,
  each lives 30 s, at most 512 a second per chunk (:3720). `assets/voxygen/shaders/particle-vert.glsl`:445: 2 m/s down, three slow sines aside,
  blown by the wind, turning about an axis of its own. No ground: it falls through. No gust, no season, no kind of tree.
- **[Falling Leaves](https://github.com/RandomMcSomethin/fallingleaves/tree/7b629fd58248ba64f52a75be9302de836036fe6d)** (RandomMcSomethin/fallingleaves @ 7b629fd, a Minecraft mod), `src/main/java/randommcsomethin/fallingleaves/`:
  - `util/LeafUtil.java`:73-80: births times 1.8 in autumn, 0.1 in winter (`config/FallingLeavesConfig.java`:121, 125), by a setting per kind of tree. Wind does not enter there.
  - `particle/FallingLeafParticle.java`:185: speed eases toward the wind's, each leaf by its own share (0.6 to 1, :59); it spins up over 3 to 7 s (:75); rain makes it
    heavier (:127); it lies still where it lands (:217) and floats on water (:145). 10 s of life, the last 0.8 s fading.
  - `util/LeafUtil.java`:174: only from under the crown, where there is room; :194: the leaf's colour is the tree's own picture's.
- **[Particular](https://github.com/Chailotl/particular/tree/661589151cd94ac6f77dd6abacf49447c00b9adb)** (Chailotl/particular @ 6615891, a Minecraft mod), `src/main/java/com/chailotl/particular/particles/leaves/`: `LeafParticle.java`:61 rocks from side to side
  while it falls; :83 lies flat on the ground, turned at random, and fades over 5 s; :107 a ring on the water. `ConiferLeafParticle.java`:17: needles fall with four times the weight.

| | Veloren | Falling Leaves | Particular | Ours |
|---|---|---|---|---|
| Births follow the gust | no | no | no | **yes** (the owner's word) |
| Taken along by the wind | yes | yes, eased | not in the code read | yes, eased (`drag`, `wind`) |
| Own motion | sines, tumbling | spin | rocking or spin | rocking and tumbling, per file |
| Lies on the ground | no | yes | flat, 5 s | flat, per file |
| Season | no | yes | no | yes |
| Ceiling | per chunk | the game's | the game's | a tunable |

## Reuse check
- **`sf_fx` / `sf_fx_bevy` (bevy_hanabi)**: birth in a box, drag toward the wind, light, fog, fade, budget and `FxRequest::Amount` are there. The leaf code of all three
  projects is a few lines tied to blocks: the ideas are taken, no code (Veloren GPL-3.0, Falling Leaves MIT, Particular LGPL-3.0).
- **Missing in `sf_fx`, all generic:**
  1. A card that turns freely in space: today `Facing` is `Camera`, `Velocity` or `Upright` (`sf_fx/src/def.rs`).
  2. A swing aside while falling, in the file.
  3. Ground: a plane told by who asks, on which a particle comes to rest for some seconds. The rain's map (`Shape::Landing`) exists only while something falls from the sky.
  4. The shape's size told by who asks: `PlayFx::size` also scales the cards, so a large crown would shed large leaves.
- **Not `StandingFx`**: it shares instances and is born burning, but takes no `Amount`, and the gust needs one.
- **Where the trees are:** `CanopyForest` in `sf_bigworld_bevy` for planted woods (position, species, scale of each; the tiles are private to `near.rs`). A level's or a game's single
  trees are the host's to list.
- **Wind:** `WindField::sample` at the crown (`sf_wind_bevy`). **Roof:** for a listed tree the host says it. The rain's shelter map must not decide: the crown itself is in it.

## Owner
2026-12-25, on a list of ideas: "let's do 1-2-3 and moss on stones + archers and mages that take cover" (1 = leaves and needles falling from trees in the wind).
How many, and how long they lie, nobody had asked: `docs/reviews/sheet-fall-leaves-2026-12-25.html`.
Answer, 2026-12-25 15:19: B, lively (always a few in the air, a clear flurry in a gust, they lie about 8 seconds). "Yes season should count. By default,
Morrowind shouldn't have season weather (it should be an option)". So `fx.leaves.seasons` is on in the framework and off in Morrowind's `tunables.ron`.

## Design
**The file.** Record `sf.fx.shed`, one per kind of tree; all numbers are the owner's answer or guesses:
`effect` (a `sf.fx.effect`), `per_s` (leaves a second from a crown of 100 m² seen from above in still air), `gust` ((m/s, times) steps, mixed between), `seasons` (name, times; one not named: 1),
`rain` (times), `tint`. The effect's file says the rest: how it looks, falls, swings, and lies.

**The rule** (`sf_fx/src/shed.rs`, no Bevy): crown, record, wind, season, rain -> births a second. `Sheds` holds the checked records.

**Where crowns are** (`SheddingCrowns`, `sf_fx/src/crowns.rs`): it says around where and how far crowns are wanted (none while leaves are off); whoever knows trees lists
them when that changes. A tree under a roof is not listed.

**Who asks** (`sf_weather_bevy/src/leaves.rs`, beside the rain's `landing.rs`: wind, rain, season and `sf_fx` are there already, so no new crate). The nearest
`fx.leaves.max_crowns` within `fx.leaves.reach_m` get one keyed `Play` each; `Amount` is sent only when it changed by a tenth. A tree that leaves the list is
stopped, its leaves in the air live on. The births are scaled down so that no more than `fx.leaves.max` could live at once. Off: nothing is listed or asked.
`SeasonPin` puts a season in place of the calendar's, for a scene's panel.

**The ground** is a plane under each tree. On uneven land, or blown far, a leaf comes to rest a little over or under it. The next step, if the look asks for it: the terrain's height in the update shader.

**Tunables:** `fx.leaves.enabled`, `.seasons`, `.amount`, `.reach_m`, `.max_crowns`, `.max`. Presentation only: nothing in the game reads it.

## Slices
1. `sf_fx`, `sf_fx_bevy`: the four missing words, each with a drawn test on llvmpipe; files without them make the same shaders as before. Lane `touch` works in these crates: new shader files, small additions.
2. Built: the rule, the record, who asks; `sf_weather_bevy/src/leaves_tests.rs`.
3. Built: scene `level-fall-leaves`: planted trees (`scatter`, `species.sheds` names a kind), a broad one and a conifer, a slope; wind, season and the options on the panel.
4. Built (with 3): `CanopyForest`'s near trees as crowns (`sf_bigworld_bevy/src/crowns.rs`), sized as the stand-in's; `ForestSheds` says what a kind sheds. 5. Morrowind's trees named in a file of `bevyrrowind/base`.

## Not in it
A carpet of leaves that stays, leaves kicked up by feet, bare trees in winter.
