# Wading: what a leg does to the water it goes through

Status 2026-12-25 (lane `touch`): slice 1 built, off, seen by nobody; researched after it was built, compared below; the owner has answered, slice 2 (spray, foam in a river) is built. Switches `fx.wading.enabled`, `water.reactive.foam_current`; scenes `level-wade`, `level-wade-river`.
How it works now: [particles.md](../../../docs/wiki/engine/particles.md) "Splashes". The surface itself (rings, wakes, wet clothes): [water.md](water.md).

## Industry comparison
Code opened on 2026-12-25. Pages of makers (Unreal's on Still Wakes the Deep, Iron Danger's) are blocked in the cloud, so not used.
| Who | What it does |
|---|---|
| [Overgrowth](https://github.com/WolfireGames/overgrowth/blob/245fe4828631/Data/Scripts/aschar.as) `WaterIntersect`, `HandleAnimationMaterialEvent` | Spray only above 4 m/s *and* in the air, rolling or limp: 0.3 m round the body, up and outward, a second one 0.2 s later that falls inward. A walker has the step's sound alone (up to 0.4 m deep) and is slowed |
| [Half-Life 2](https://github.com/ValveSoftware/source-sdk-2013/blob/20709ee115380dea9bdab5da70243262d25ae1dd/src/game/server/physics_fx.cpp) `PhysicsSplash` | Things, not legs: size from the *square* of the speed into the water times the area; weak hits only ring the surface, the weakest do nothing |
| [Crest](https://github.com/wave-harmonic/crest/blob/master/crest/Assets/Crest/Crest/Scripts/Interaction/SphereWaterInteraction.cs) (Unity) | Rings from spheres on the body: speed *less the water's flow*, put-elsewhere bodies ignored, fading with depth. No drops |
| [OpenMW](https://github.com/OpenMW/openmw/blob/6b464b5f3620/apps/openmw/mwrender/ripplesimulation.cpp) `RippleSimulation::update` | Rings where a body cuts the surface, one for every 10 units of way or 1.5 s. No drops |

| Point | Ours | Verdict |
|---|---|---|
| Who makes it | each foot | finer than all four, which take the body; keep |
| Strength | the foot's speed; thrown height goes with its square (v²/2g) | as Half-Life 2; keep |
| Weak contact | nothing under 1.2 m/s | the others ring the surface there: so do we, by the body (`water.reactive`) |
| Moving water | the foot's own speed, by the owner's row WH-1 ("never the wave's") | Crest takes the current off: no drops off a planted leg here either, foam instead (As built, 2) |
| Depth | full down to `to_depth_m`, then none | Crest fades; ours can cut visibly on a slope (Left) |
| Put elsewhere | over 40 m/s: nothing | as Crest; keep |

## Reuse check
Bevy has no wading, and no crate for it was looked for beyond what the engine has: effects (`sf_fx`), the water's height, drawn feet. All four sources are read for behaviour; nothing is ported.
TIDAL 07, the method the old row names, has no licence and was not opened.

## Owner
Row WH-1 (`bevyrrowind/docs/archive/ROADMAP-to-2026-12-21.md`:164): "droplets on entry, push-through and exit, then draining; strength from the limb's own speed, never the wave's".
Page: `docs/reviews/sheet-wading-2026-12-25.html`. Answer, 2026-12-25 (`OWNER-1800.md` 24 on `claude/orders`): "B (rings when slow, water thrown when fast) PLUS the spray of C; a fast river foams
round standing legs: yes."

## Design
Field `wade` of the record `sf.fx.water`: `goes_in`, `pushes`, `comes_out` (speeds and the effect from each on), `drips`, `reach_m`, `max_size`. One more look needs: a file.

## As built, by the answer (2026-12-25; seen by nobody, off in the game)
1. **Spray:** `fx/wade_spray.ron`, played by a foot from 5 m/s on (a runner's; a walker's swinging foot has about 3): a step more in `goes_in` and `pushes.steps`.
2. **River:** who stands in a current did foam before, from 1.2 m/s, but at 2 m/s only at 0.57 a second, half of what a post there makes (`water.foam.contact_rate`),
   and is under the water for a third of a second: hardly to be seen (worked out, not looked at). New: `water.reactive.foam_current` (per second, 0 = as before, 4 = about
   a post's at 2 m/s), by the lesser of the current and the speed against it: standing and going upstream foam, being carried does not (`WaterReactiveSettings::foam_rate`). On in
   `level-wade-river`, a level of its own: a level's `volumes` give no foam (`water-bodies.md`), so the river had to be a solved one, not a strip on `level-wade`.
3. **Rings under a slow foot:** nothing built; the body's ring (`water.reactive`) is on both scenes' panels to be judged first.

## Left
- The owner's look: is 1.2 m/s "fast", is 4 a second enough, is the spray too much for a long run?
- Rings per foot, only if the body's ring is not enough: a foot is smaller than a texel (0.125 m; 0.25 m on Medium).
- `pushes` weaker towards `to_depth_m`.
