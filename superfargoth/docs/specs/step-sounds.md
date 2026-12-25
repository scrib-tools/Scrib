# Step sounds: feet by ground and footwear, landings, swimming strokes

Status 2026-12-25 (lane `sound`): slices 1 and 1b built, on in Morrowind (its own override); the owner heard the sounds on a page, not in the game. Part of [audio.md](audio.md)
"Footsteps". Switch `audio.step.enabled`, off by default in the framework; scene `level-step-sounds`.

## Goal
A step sounds by what is under the foot and what is on it; a landing and a stroke in the water are heard. Which sound: a record. One more
ground, footwear or event needs a line in a file.

## Industry comparison
Code opened on 2026-12-25.
| Who | What it does |
|---|---|
| [Source SDK](https://github.com/ValveSoftware/source-sdk-2013/blob/20709ee115380dea9bdab5da70243262d25ae1dd/src/game/shared/baseplayer_shared.cpp) `UpdateStepSound` | Left and right sound per surface; walking 0.2 to 0.4 loud, running 0.5 to 0.7; ducking x 0.65; "water" at the feet and "wade" at the waist replace the ground |
| [ALS-Refactored](https://github.com/Sixze/ALS-Refactored/blob/25201895ab2e/Source/ALS/Private/Notifies/AlsAnimNotify_FootstepEffects.cpp) | The clip's notify asks the surface under the foot, a data asset maps it to sound, print and dust; a surface without an entry takes any one |
| [Overgrowth](https://github.com/WolfireGames/overgrowth/blob/245fe4828631/Data/Scripts/aschar.as) `HandleAnimationMaterialEvent` | The clip's event name (run, walk, crouch, wall step, `land`, `land_soft`, `bodyfall`) goes to the material, which has a sound for each |
| [OpenMW](https://github.com/OpenMW/openmw/blob/6b464b5f3620/apps/openmw/mwclass/npc.cpp) `getSoundIdFromSndGen` | By the boots' armour class alone; feet in water and swimming have their own; a landing is `DefaultLand` or `DefaultLandWater` (`character.cpp`). No ground |

Ours: the clip's event (all but Source), the ground (all but OpenMW), the footwear (OpenMW), louder the faster (Source).

## Reuse check
Bevy has no footsteps; no crate found that maps them. In the engine already: the ground hit with its surface (`Locomotion::grounded`), the names
(`Surfaces`), clip events, cues with ranges of pitch and volume (`sf.audio.cue`), `PlaySoundScaled`. Ideas only from the sources above.

## Owner
Page: `docs/reviews/sheet-step-sounds-2026-12-25.html`, answered 2026-12-25, 15:19: C, both (boots and ground), and
"Sneaking should be silent for us as well". The lane's order (2026-12-25): "every action has a sound that fits its material and
place"; steps as a record are its first row. 25 December 2026, 19:20, after listening to the page of sounds: "all the sounds seem very good. I think we can generally use both for diversity no?".

## Design
Record `sf.audio.step`, any id: `events` (what the clip's step says, or `land`), `grounds` (a list of words) and `wears` (a word),
both optional, `from_mps` (only a body at least this fast; a landing: falling this fast), `layer` (default `foot`), `sounds` (cues; one
is picked at random by the cue itself, so usually one; `[]` = silent).
- In each layer the row that fits best plays: ground and footwear, then ground, then footwear, then neither; among equals the
  highest `from_mps` the body reaches, then the first id. Layers sound together: a
  game may let the ground knock and the armour ring.
- The ground is the surface of what the body stands on; the land itself (`TerrainHeights`) is `ground`, whatever its texture; feet in water stand on `water`; a swimmer's strokes are events of their own.
- Loudness: from `audio.step.quiet_volume` at `audio.step.quiet_mps` to 1 at `audio.step.loud_mps`, by the body's speed; a landing by its fall speed, none under
  `audio.step.land_min_mps`, full at `audio.step.land_full_mps`. Heard to `audio.step.range_m`.
- A sneaking body: times `audio.step.sneak_volume`, 0 by default.
- Off: only rows of `left` / `right` without a ground, at full volume, as before.

## Slices
1. Records, lookup, landings, strokes, loudness, the scene. The systems stay in `mw_audio_bevy`.
1b. Pace, the land's word, silent sneaking, and the sounds chosen on the laptop (`step_sounds.ron`, `sounds.ron`).
2. The systems move into `sf_audio_bevy` (feature `steps`); a made-up walker in the sample is heard.
3. Terrain's layers have a surface word each (`HeightSurface::surface` answers `ground` for all today: a paved road is soft), snow and ash cover, wet ground.
4. A falling body (`Sound:` keys of the clips, limp bodies are silent).
