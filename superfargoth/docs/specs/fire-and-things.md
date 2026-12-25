# Fire and things: usable objects in the world that reacts

Status 2026-12-25: slices 1 to 3 written (`sf_burning_things_bevy`), off in the game; scene `level-fire-things`. Joins two built systems: the world that reacts
([magic.md](magic.md) "The world reacts", `sf_reactions_bevy`) and used objects ([interaction.md](interaction.md),
`sf_interaction_bevy`). Replaces the fire step of [interaction-world-rules.md](interaction-world-rules.md) (IN17c, IN39):
its budgets and wind stay the target, its second set of burning states does not.

## Today (code read 2026-12-25)

- `sf_reactions_bevy`: states and reactions are records (`sf.effects.state`, `sf.effects.reaction`); fire spreads over carriers
  (`Reacts`), water, frost and rain put it out. In the game only a test level's objects with `tags` and living bodies are
  carriers. Nothing breaks, no lamp goes out, no verb asks for a state, a hand sets nothing alight, no culprit is known.
- `sf_interaction_bevy`: lamps (`Lights`), breakables (`PropDamage`, `Destroyed`), verbs asking for tags
  (`InteractionStateTags`), outcomes as records. Its own `fire.rs` and `rules.rs` run on nothing: no host fills
  `InteractionRules` or `FireCandidates`.

## Industry comparison

| Source opened 2026-12-25 | How it does it | Ours |
|---|---|---|
| Source engine, [props.cpp](https://github.com/ValveSoftware/source-sdk-2013/blob/master/src/game/server/props.cpp) (`CBreakableProp::Ignite`, `OnTakeDamage`) | A prop burns only if its data says flammable; burn damage lights it for 10 to 15 s; burning, it ignores the fire of others | The same: a reaction with `has: material.wood`, `lacks: state.burning` |
| Source engine, [EntityFlame.cpp](https://github.com/ValveSoftware/source-sdk-2013/blob/master/src/game/server/EntityFlame.cpp) (`FlameThink`) | A flame hurts what it sits on and, separately, what is near it | `gives_off` is the second half and is built; the first half, `harms`, is missing |
| Source engine, [fire.cpp](https://github.com/ValveSoftware/source-sdk-2013/blob/master/src/game/server/fire.cpp) (`AddHeat`, `Extinguish`) | Fires share heat; putting one out stores "absorb", so it does not catch again at once | `state.wet` does this job |
| Barotrauma, [FireSource.cs](https://github.com/FakeFishGames/Barotrauma/blob/master/Barotrauma/BarotraumaShared/SharedSource/Map/FireSource.cs) (`DamageItems`) | Fire runs an item's own `OnFire` effects, written in its data; a flag makes an item fireproof | What burning does to a thing is a field of the state's record; no code per kind |
| Luanti, [fire/init.lua](https://github.com/luanti-org/minetest_game/blob/master/mods/fire/init.lua) | Groups `flammable` and `igniter`; a burnt node goes, or its `on_burn` runs | Tags in the same way |

Not opened, their hosts are blocked here: Zelda's GDC 2017 talk and the Far Cry 2 interview. No claim rests on them.

## Reuse check

- Bevy and crates: not searched for this slice; both halves are ours and built, only the join is missing.
- Used: `Stimulus`, `Reacts`, `WorldRules`; `PropDamage`, `Destroyed`, `Lights`, `InteractionStateTags`, `HostEffects`.
- `RuleCause` and `InteractionRules` already route damage and light, but keep states of their own: not used.

## Owner

Their answers of 2026-11-25 (`docs/roadmaps/interaction.md` sections 2 and 7) fix the design, so there is no page:
"budgeted fire spread, fast grass regrowth, snuff/relight"; spreading fire does not set town buildings alight ("furniture,
crates, banners and grass in towns burn; the wild burns freely"). Their order of 2026-12-25 (`hands.md`): "`world-reacts` holds
fire, water and frost as states: use it, do not build a second one. One more kind of object must need a file, never Rust."
(The fields below: decided by the agents, owner to confirm.)

## Design

A new thin crate, `sf_burning_things_bevy`, depends on both systems, so neither depends on the other.

1. **`Thing(PlacementId)`**, a component beside `Reacts`: this carrier is that used object.
2. **A state's tag is a tag of the object** while it runs (`InteractionStateTags`), so a verb can ask `requires: (none: ["state.burning"])`.
   Never write `lit` this way: `Lights` owns it.
3. **`harms`**, a new field of `sf.effects.state`: `Some((amount: 2.0, every_s: 1.0, kind: "fire"))` becomes `PropDamage`. The
   def's `destructible` decides when it breaks. An object without one only burns out, as today.
4. **`lamp`**, a new field of `sf.effects.state`: tags. What is one of them has that state for as long as its lamp is lit. The one that
   changed leads, the other follows (`SetLight`, `Told`), so there is no echo; after "start over" and when switched on, the lamp leads.
   Switched off, a lamp is only a lamp. (It was planned as `Some(true)`: then nothing says which state a lamp lit by hand gets.)
5. **`spills`**, a new field of `sf.effects.state`: `Some((tags: ["element.fire"], reach_m: 1.0))`: when the object is `Destroyed` while
   the state runs, that is a `Stimulus` where it stood. This is the lit lamp thrown at a crate.
6. **`meets`**, a new field of `sf.interact.outcome`, carried in `HostEffects`: tags that arrive at the used object. A verb "Light" on a
   fire pit, "Douse" on a bucket.

7. **What nobody gave a tag** (slice 3): a record `sf.effects.thing` gives tags to every object of the interaction index whose def has
   that `material`, or that is a lamp (`lamp: true`). `stand.rs` makes its carrier while the switch is on, on whatever moves the object
   (`Body::on`, the host's `Bodies`), else where the index has it. An object with tags of its own is left alone. A game's lamps show their own
   flame, so their state has no `fx`; rain does not put them out, or each shower would darken the towns.

Everything runs only while `magic.world.enabled` is on, which is off in the game.

## Slices

| # | What | Done when |
|---|---|---|
| 1 | Points 1 to 3, `meets`, level `fire-things` | headless, made-up names: a crate lit by a verb burns, breaks and lights the next; a verb is refused while it burns |
| 2 | Lamps: points 4 and 5 | water puts a lamp out and `LightChanged` is told; by hand on and off changes the state once; a lit lamp that breaks lights a crate, an unlit one does not |
| 3 | Morrowind's own things as carriers, by the material of their def (point 7) and lamps by theirs | made-up objects of the index burn by their material and follow a move; the shipped records burn wood, straw and cloth, not clay |
| 4 | Culprit on `Reacts`: whoever lit it answers for what burns down | the first culprit is kept along the spread |
| 5 | Wind and a budget per region; saves; ground that burns and regrows (IN40) | the spec's numbers in `interaction-world-rules.md` |
