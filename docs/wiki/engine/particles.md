# Particles: effects from text files

## What it does

A file in a `records/fx/` folder is a particle effect; gameplay asks for it by its id, the GPU simulates and draws it. Presentation
only: nothing in the game reads it back. Built and wired, **off** (`fx.enabled`). Spells, weapon hits on bodies and falls into water ask for effects; hits on the world do not yet.

## How it works

- **File.** Record kind `sf.fx.effect`, checked by `EffectDef::check` (`superfargoth/crates/sf_fx/src/def.rs:179`). Commented examples:
  `bevyrrowind/base/records/fx/`. A mod's record folder works the same.
- **Library.** `GameFxPlugin` (`bevyrrowind/crates/mw_fx_bevy/src/lib.rs:18`) fills `FxLibrary` from the loaded records and again on
  `RecordsChanged` (dev builds). A refused effect keeps its last good version; a reload with record errors changes nothing. What runs
  takes the new numbers.
- **Asking.** Write `FxRequest::Play(PlayFx)` or `FxRequest::Stop(FxKey)` (`superfargoth/crates/sf_fx/src/request.rs:12`). One queue: a frame's
  requests are answered in the order sent. A crate that asks depends on `sf_fx` with the feature `bevy`, not on `sf_fx_bevy`, and
  calls `add_message::<FxRequest>()` itself (harmless twice). Written before `FxSystems::Run` (`PostUpdate`) it plays in the same frame.
- **Pool.** `take` (`superfargoth/crates/sf_fx_bevy/src/pool.rs:365`) starts one instance per emitter, `show` moves, lights and feeds it. Over
  `fx.max_instances` or `fx.max_particles` the smallest and farthest go.
- **Eye, wind.** The camera is `sf_view_bevy::GameView` under a `WorldspaceRoot`; the wind is `WindField`, which the exterior keeps.

### Spells

`bevyrrowind/crates/mw_rpg_bevy/src/cast/fx.rs` asks, from `sf.fx.spell` records (`base/records/spell_fx.ron`), one per magic effect by its
key; a field left out takes the `default` record's, `"none"` plays nothing (`SpellFx::effect`, `superfargoth/crates/sf_fx/src/spell.rs:57`).
Tint: the magic effect's colour. The first entry of the spell speaks for cast, trail and burst.

| Field | When | Where |
|---|---|---|
| `cast` | the cast goes off or fizzles, not when refused (OpenMW plays it before the roll) | the right hand; without a drawn rig where a bolt leaves, at the body's front |
| `trail` | a bolt gets its look (model or ball) | follows it, ends with it |
| `burst` | a bolt strikes a body or the world; not run out, not cleared | the impact, along the normal, as large as the area in metres (at least 1) |
| `hit` | `EffectEvent::Applied` of a spell, power or item cast (`class`); once per effect, body and tick | the middle of the body |

`cast`, `burst` and `hit` must be effects that end by themselves.

### Weapon hits

`show_hits` (`bevyrrowind/crates/mw_player_bevy/src/hit_feel.rs:161`) asks once per `HitLanded`, at the contact, along attacker to
defender, hit feel on or off. The effect is the `vfx` of the matching `sf.combat.hit_feel` row (`base/records/hit_feel.ron`; by weapon
weight, tier, material); an id that is no effect is warned of at load and asks for nothing.

- **People**: `flesh` (also clothing), `light_armor`, `medium_armor`, `heavy_armor`: one worn slot picked per hit, the
  one the sound uses (`StruckMaterial`, `superfargoth/crates/sf_combat_bevy/src/feel.rs`).
- **Creatures**: the record's blood type, 0 = `flesh`, n = `blood_<n>` (`blood_material`): 1 bone, 2 metal, 3-7 bleed. It changes only
  the effect. A levelled list counts as the creature drawn for it.
- **Guarded**: the type of the defender's held weapon (`long_blade_1h`, `bow`); bare hands: the body's.
- `hit_wood` serves light armour and wooden weapons, `hit_stone` nobody yet.

### Splashes

`WaterFxPlugin` (`bevyrrowind/crates/mw_environment_bevy/src/water_fx.rs`) asks once per fall into water, at the surface, upward, only while `fx.enabled` is on.
Which effect and how large: the record `sf.fx.water` `default` (`base/records/water_fx.ron`), by the energy ½mv² of the fall: the
highest step reached, its size the fourth root of energy over `from_j` (`WaterFx::splash`, `superfargoth/crates/sf_fx/src/water.rs`).

- **Things, corpses**: from `EnteredWater`, the first bone or body fast enough, with the mass of the whole `Floater`; again only
  after `mw.water_fx.again_after_s` (1 s) wholly out of the water. A wave over a thing at rest: nothing (`EnteredWater::fall`).
- **People** (`ActionBody`, awake `Mover`): the tick the feet go under after one in the air, at that tick's falling speed. Mass: 75 kg by
  the capsule's volume against a person's. Wading, swimming, flying, a teleport, walking on water: nothing.

## Bevy features used

`bevy_hanabi` 0.20 (compute and render), shared with the falls' spray ([water bodies](water-bodies.md)).

## Switches and counters

`fx.enabled` (false), `fx.amount`, `fx.distance_scale`, `fx.max_instances`, `fx.max_particles`, `fx.anchor_reach_m`, `fx.sky_fill`
(`superfargoth/crates/sf_fx/src/settings.rs:6`). Counter: `FxStats`, on the panel of
`scene level-particles` (FX-1): a stand for every loaded effect, a new file's too (`bevyrrowind/crates/mw_exterior_bevy/src/level/effects.rs`).

## Known limits

- Asked for while off, too far away or with no eye: dropped, it never starts by itself later. A standing fire must be asked for again.
- `Rate` and `PerMetre` at a `World` place need a key. Played and stopped in one frame: nothing is born, a burst neither.
- Spells: only the player casts so far. In first person `cast`
  plays at the body's hand, not at the drawn arms'. `hit` is as large on a rat as on a giant. A bolt off (`magic.bolt.enabled`): no trail, no burst.
- Hits: a person's own blood type is not read, bare skin always bleeds; a levelled list that shows a person is `flesh`. A swing at a wall or a tree shows nothing: it tests bodies
  only, and no static knows its surface. An NPC that holds its record's own weapon guards as with bare hands.
- Splashes: a puddle splashes like the sea. Somebody who dies in the water and falls over makes none, nor does a knocked-down or a
  Delirium body (no floater). The shore and the falls have their own.
- No soft edge against geometry, no shadow on particles. Look not seen by the owner, cost not measured ([ledger](../../ledger/particles.md)).

## Specs

[particles](../../../superfargoth/docs/specs/particles.md)
