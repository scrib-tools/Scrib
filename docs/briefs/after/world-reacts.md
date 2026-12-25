# world-reacts (lane items, branch `claude/after-world-reacts`)

**State:** designed against the code, nothing built yet. CI never ran.
Goal: magic changes the world. Things and patches of ground carry states that last (burning, wet, frozen); which state meets which is a file.
Everything is off in the game (`magic.world.enabled`, false), on in level `world-reacts`. Spec: `superfargoth/docs/specs/magic.md`, row "later". Wiki: `docs/wiki/engine/rpg-and-scripting.md`.

## Design (decided by the agents, owner to confirm)
**Rules, Bevy-free: module `world` in `sf_effects`** (tags are its `Tag`, `Tag::covers`). Two record kinds, read like the others in `data.rs` (a bad one is left out and named):
- `sf.effects.state`: `tag`, `lasts_s` (0: for good), `leaves` (state after it ends), `gives_off: (tags, reach_m, after_s, every_s)`, `pulse: (spell, every_s)` (a source released on a character
  that carries it: harm and slowing are the effect layer's, no second kind), `grip` (1: as ever; less: slippery), `fx` (an `sf.fx.effect`), `patch_m`.
- `sf.effects.reaction`: `on` (tags of what arrives), `has`, `lacks` (tags the carrier has or has not), `takes` (tags of states that end), `gives` (a state). All that match are judged against what
  the carrier had before; takes first, then gives, so their order in the files does not matter.
- A carrier = own tags (`material.wood`, `body.living`, `place.ground`) + running states. An own tag that is a state's tag is its rest state: it is back as soon as nothing else runs (a puddle: `state.wet`).
- Spreading is no rule of its own: burning gives off `element.fire`, a puddle gives off `element.water` to whoever stands in it.
- First set: fire lights `fuel` that is not wet, burning or burnt; fire on wet dries it, on frozen makes it wet; water ends burning and makes wet; frost on wet or on ground makes frozen; frost on a body: chilled;
  rain (`weather.rain`) wets and puts out; burning ends as `burnt`, for good.

**Host: new crate `superfargoth/crates/sf_reactions_bevy`**, names no game, generic over the `GroundProbe` resource like `sf_combat_bevy::projectile`.
- `Reacts` (own tags, radius, height, foot offset, owner of its effects if it is a character); message `Stimulus { tags, at: WorldPos, radius }`; resource `Rain(f32)`; `WorldRules` table resource.
- A stimulus reaches carriers by distance from their outline; ground under it that would take a state gets a patch (a carrier entity with `place.ground`), which goes when it carries nothing. Cap: a tunable.
- Pulses: `EffectOp::Release` on the owner. The states' tags are also in `Effects::tags` while they run, so `needs: ["target.tag.state.wet"]` works.
- Grip: `MoverParams::grip` (default 1), used in `mover.rs` at the three places that take `params.springs`: below 1 a plain 2D velocity spring (`turn: None`), half-lives / grip. The host writes the least grip of the patches a grounded body stands in, and 1 again after.
- Look: `StandingFx` of the state's `fx`, scaled to the carrier. Rain: only carriers a rain rule would change, and only if a ray from above reaches them.
- Nothing runs while no state runs and no stimulus or rain waits (a test counts it). States are not in saves in this slice: a load clears them.

**Level files:** `sf_level::Object` gets `tags: Vec<String>` (default none).

**Game (`bevyrrowind/`):** `cast/bolts.rs` `land` writes a `Stimulus` where a bolt strikes, with the tags of its entries' effects; level objects with tags and the level's bodies get `Reacts`; rain from
`CurrentWeather` precipitation that falls as water. Records `base/records/world_reacts.ron`; spells of words: a fire, a water and a frost bolt.
**Scene `level-world-reacts`:** six wooden crates in a row close enough to spread, one stone block, one puddle, two dummies, open sky; panel: switch, rain, everything as at the start, fill pools.

## Next, after this slice
States in saves; Morrowind's own fire and frost effects tagged by data; objects of the real world tagged by their material; touch spells, torches and lightning as stimuli; people who react to fire.
