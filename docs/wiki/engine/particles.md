# Particles: effects from text files

## What it does

A file in a `records/fx/` folder is a particle effect; gameplay asks for it by its id, the GPU simulates and draws it. Presentation
only: nothing in the game reads it back. On (`fx.enabled`), and with it the bursts of blows (`fx.hits.enabled`: bodies, guards, walls, breakables). Spells, falls into water and
used objects ask too, each **off** by a switch of its own.

## How it works

- **File.** Record kind `sf.fx.effect`, checked by `EffectDef::check` (`superfargoth/crates/sf_fx/src/def.rs:274`). Commented examples:
  `bevyrrowind/base/records/fx/`. A mod's record folder works the same.
- **Library.** `GameFxPlugin` (`bevyrrowind/crates/mw_fx_bevy/src/lib.rs:18`) fills `FxLibrary` from the loaded records and again on
  `RecordsChanged` (dev builds). A refused effect keeps its last good version; a reload with record errors changes nothing. What runs
  takes the new numbers.
- **Asking.** Write `FxRequest::Play(PlayFx)` or `FxRequest::Stop(FxKey)` (`superfargoth/crates/sf_fx/src/request.rs:12`). One queue: a frame's
  requests are answered in the order sent. A crate that asks depends on `sf_fx` with the feature `bevy`, not on `sf_fx_bevy`, and
  calls `add_message::<FxRequest>()` itself (harmless twice). Written before `FxSystems::Run` (`PostUpdate`) it plays in the same frame.
- **Pool.** `take` (`superfargoth/crates/sf_fx_bevy/src/pool.rs:365`) starts one instance per emitter, `show` moves, lights and feeds it. Over
  `fx.max_instances` or `fx.max_particles` the smallest and farthest go. Both rest while nothing is asked for and nothing runs (`with_nothing_alive_nothing_runs`).
- **Standing** (`superfargoth/crates/sf_fx_bevy/src/standing.rs`): the component `StandingFx` burns at its entity for as long as that is
  there and shown; its streams (`Rate`) only. The source is a record (`FxSource::Record`, while `fx.enabled` is on) or an effect the caller
  made (`Made`, the caller's own switch). The same emitters within `fx.share_m` sit on up to 16 seats of one instance (0: each its own).
  Out of view an instance stands still, past `max_distance_m` or the budget it is given back; whoever comes into view is born
  burning, moved on in closed form (`shaders/init.wgsl`). Entities are read only when they change. Counter: `StandingStats`.
- **Models' own emitters** (torch flames, smoke, steam) run on the CPU (`bevyrrowind/crates/mw_assets/src/particles.rs`), or with
  `mw.particles.gpu` (off; live, both ways) as `StandingFx` under their particle node: `convert`
  (`bevyrrowind/crates/mw_assets/src/gpu_particles.rs`) says one as an effect, shared by all copies of the model. What it cannot say
  (`Refusal`: emission windows, births along nodes, a moving emitter, a pull to a point, an animated material, over 8 colour keys) and what
  an actor's animation steers stays on the CPU either way; the reason is a `debug!` line. Seen up to `mw.particles.gpu_distance_m` (200), an actor's up to its `ParticleRange`.
- **New effects in their place** (`mw.particles.stand_ins`, off; needs `mw.particles.gpu`, not `fx.enabled`): a record `sf.fx.stand_in`
  (`superfargoth/crates/sf_fx/src/stand_in.rs`; `bevyrrowind/base/records/fx_stand_ins.ron`) knows an emitter by its picture and by how high it reaches
  (`height_m` in `gpu_particles.rs`) and names a record's effect, played as high as the emitter was (`StandingFx::size`), or `none`. It also takes emitters the format
  has no word for, but none born along nodes or moving in the model. Shipped: only the made-up models of `level-fire`. Which pictures the real models have:
  `cargo test -p mw_assets --test emitters_install every_emitter_of_the_models -- --ignored --nocapture` with an install.
- **Flames with depth** (`volume`, off: `fx.flame.volume`; `Volume` and `EffectDef::with_depth` in `superfargoth/crates/sf_fx/src/def.rs`, `superfargoth/crates/sf_fx_bevy/src/shaders/fragment_volume.wgsl`): what stands is drawn as one flame that stays, looked through step by step. An effect asked for once draws its sheet. Spec: particles.md "Flames with depth".
- **A drop's splash** (`coronet`; `Coronet` in `superfargoth/crates/sf_fx/src/def.rs`, `superfargoth/crates/sf_fx_bevy/src/shaders/fragment_coronet.wgsl`): a crown of water on a round foot, along the way the particle leaves,
  worked out for each pixel on one card. Size and clearness live: `fx.coronet.size`, `fx.coronet.opacity`. Used by `rain_splash.ron`. Spec: particles.md "A drop's splash".
- **Lamps on what lands** (`Lamps` in `superfargoth/crates/sf_fx_bevy/src/effects.rs`, `Lights::round` in `pool.rs`): each particle of a `Lit` `Landing` emitter takes the light of the eight lamps
  strongest at the eye by its own distance; every other emitter is lit as one. No shadows. The falling drops likewise (`PrecipLamps` in `superfargoth/crates/sf_precip_bevy/src/lib.rs`,
  `weather.precip.lamps`, off); both use `superfargoth/crates/sf_render_order_bevy/src/lamp_light.wesl`.
- **A sheet of frames** (`flipbook`; `Flipbook` in `superfargoth/crates/sf_fx/src/def.rs`, `superfargoth/crates/sf_fx_bevy/src/shaders/fragment_book.wgsl`): light, cover and the way to the next frame as
  numbers, so 30 frames a second look like more; with `lit` a second page says how much light gets through from each side, and `Lights::key` (`pool.rs`) from where it comes.
  Its smaller copies for far flames are made as it arrives (`superfargoth/crates/sf_fx_bevy/src/levels.rs`).
  Torch, campfire, candle and smoke have one, made by `superfargoth/tools/fluid_sheet/fluid_sheet.py`. One more needs: a JSON file there, its picture, a line in an effect file.
- **Where rain lands** (`shape: Landing(..)`): births read the rain's shelter map, its picture and matrix in `Landing`
  (`superfargoth/crates/sf_render_order_bevy/src/landing.rs`, written by `superfargoth/crates/sf_precip_bevy/src/occlusion.rs`): the ground, water, edges, below edges
  (`superfargoth/crates/sf_fx_bevy/src/shaders/landing_init.wgsl`). None until the map held still for two frames. What moves is not in the map: skinned meshes, a
  body's rigid parts, loose items, debris (`bevyrrowind/crates/mw_exterior_bevy/src/shelter_casters.rs`). Not for `StandingFx`.
  Who plays them: `superfargoth/crates/sf_weather_bevy/src/landing.rs`, what the falling kinds name in `PrecipKind.effects` (effect, from, full), around the eye,
  once per effect with the kinds' intensities added up. Asked after `PrecipSystems` (silent under water and where nothing falls), again when the eye, its topmost
  parent, the weather records or `fx.enabled` change; a steady rain asks for nothing. Switches: `weather.precip.landing` (off) and `fx.enabled` (on). Scene `level-rain-lands`. Rain's five
  files are `bevyrrowind/base/records/fx/rain_*.ron`, named in `bevyrrowind/base/weather/extra-presets.ron`. Limits: what the budget cuts stays away until asked
  again; no flat rings on water; drip splashes do not wait for their drop.
- **Soft edges** (`soft_m` in a file, metres; 0 = cut hard): the card fades before what is solid or water. hanabi binds no depth, so
  `SceneDepth` (`superfargoth/crates/sf_render_order_bevy/src/scene_depth.rs`) copies the view's into a 960×540 picture that comes in as a texture slot; only
  in frames in which something soft runs (`pool::soft` writes `seen_by`). Any translucent may bind it.
- **Richer cards** (`erode`, `core`, `cover`; any of them: `Variant::rich`, one premultiplied shader for all three, `shaders/fragment_rich.wgsl`).
  `erode: (cell_m, rise_m_s, bend, feather)`: noise that runs to the card's top pushes its picture aside (by the square of the height, nothing at
  the sides) and bites into it. How much is left is the opacity: with `erode` it no longer says how see-through a card is. `core: (r, g, b)`
  where it is thick, lit, glowing and tinted as `color`. `cover` 0 adds, 1 covers, in place of `blend`. 44 bytes more a particle.
- **Upright cards** (`facing: Upright`, `shaders/facing_upright.wgsl`): stand on their place along the world's up, `tall` widths high, turned to the
  eye round themselves alone. `lean` (seconds): the tip goes wind × `lean` aside, the card gets no longer. The wind is the one `wind` uses
  (`Weather::wind`, one for all seats of an instance); with `lean` above 0 an instance's properties are written whenever it changes.
- **Leaves, shards** (any of these: `Variant::loose`, attributes of their own, files without them carry nothing). `facing: Tumble`: the card turns any
  way, not to the eye; `start_deg` tips it over from lying flat, `spin_deg_s` tips it on about a level axis of its own (`shaders/loose_update.wgsl`). `sway: (aside_m, every_s, tilt_deg)`: it
  swings aside on its way and tips back at the ends. `lies_s: (from, to)`: it comes to rest on the ground that who asks tells (`PlayFx::ground`, a plane;
  none told: it falls through) and lies there so long; size and colour stay as they were, `fade_s` ends it. `PlayFx::spread`: the half size of a `Sphere` or
  `Box` told by who asks, the cards keep theirs. A `StandingFx` knows no ground and no spread.
- **Under water** (`in_water: true`, lit and plain cards only): it dims with its own depth and the water between it and the eye hides it (`shaders/water_update.wgsl`, in place of the air's
  fog); over the surface it is not drawn. Plays only while the eye is under (`EyeMedium`, `superfargoth/crates/sf_render_order_bevy/src/medium.rs`). Nothing asks for one yet (`water-below-life.md`).
- **Falling leaves** (`fx.leaves.enabled`, off; `fall-leaves.md`): a record `sf.fx.shed` says what one kind of tree sheds, by wind, season and rain (`superfargoth/crates/sf_fx/src/shed.rs`).
  Who knows trees lists their crowns in `SheddingCrowns` when `wanted` changes (`superfargoth/crates/sf_fx/src/crowns.rs`): planted woods do (`superfargoth/crates/sf_bigworld_bevy/src/crowns.rs`, from the near trees' own tiles, while
  `bigworld.mesh.enabled`), by a `ForestSheds` that says what each kind of tree sheds and how high the ground is. A level's `scatter` species names its record in `sheds`.
  `superfargoth/crates/sf_weather_bevy/src/leaves.rs` asks for the nearest. Leaf and needle pictures: `superfargoth/tools/leaf_cards`.
- **Light on `Lit` ones**, one sum per instance on the CPU: sun, moon, sky (`light_of`) and the point lights in reach (`lamp_light`, both
  `superfargoth/crates/sf_render_order_bevy/src/light.rs`). The sky's part is `SkyIrradiance` (same file), which
  `sf_sky_bevy` writes each frame from `SkyState::sky_irradiance`; the water's and the shore's spray read it too. Only without a told sky is it a
  share of the sun (`fx.sky_fill`, `water.underwater.sky_fill`). Nothing is gathered while nothing `Lit` runs.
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
defender, hit feel on or off, while `fx.hits.enabled` is on. The effect is the `vfx` of the matching `sf.combat.hit_feel` row (`base/records/hit_feel.ron`; by weapon
weight, tier, material); an id that is no effect is warned of at load and asks for nothing.

- **People**: `flesh` (also clothing), `light_armor`, `medium_armor`, `heavy_armor`: one worn slot picked per hit, the
  one the sound uses (`StruckMaterial`, `superfargoth/crates/sf_combat_bevy/src/feel.rs`).
- **Creatures**: the record's blood type, 0 = `flesh`, n = `blood_<n>` (`blood_material`): 1 bone, 2 metal, 3-7 bleed. It changes only
  the effect. A levelled list counts as the creature drawn for it.
- **Guarded**: the type of the weapon the defender's body carries, given or its record's own (`defense::weapon_in_hand`; `long_blade_1h`, `bow`); bare hands: the body's.

### Swings at the world

`look` (`superfargoth/crates/sf_combat_bevy/src/swing_world.rs`) casts one ray a tick from the body's axis to the blade's tip while a hit row
is open: the first static or terrain it meets is one `SwingMetWorld` per swing, unless the swing landed on a body. It only reads the fight.
`bevyrrowind/crates/mw_player_bevy/src/surface_fx.rs` plays the surface's `sf.fx.surface` `hit` there, along the normal (`base/records/surface_fx.ron`;
none: `default`'s, a puff of dust) and the cues of its `sf.combat.surface_sound` (`blow_sounds.ron`), on whoever swung. The ray runs while
either is on: `fx.enabled` and `fx.hits.enabled`, or `combat.sound.enabled`. Names and ids: `SurfaceNames` (`superfargoth/crates/sf_controller/src/probe.rs`), in the
resource `Surfaces`; a level's object says `surface: "stone"`. A blow on a breakable (`BlowLanded`) plays the record of its material's name instead
([interaction.md](interaction.md) "What a blow looks and sounds like").

### Splashes

`WaterFxPlugin` (`bevyrrowind/crates/mw_environment_bevy/src/water_fx.rs`) asks once per fall into water, at the surface, upward, only while `fx.enabled` and `fx.water.enabled` are on.
Which effect and how large: the record `sf.fx.water` `default` (`base/records/water_fx.ron`), by the energy ½mv² of the fall: the
highest step reached, its size the fourth root of energy over `from_j` (`WaterFx::splash`, `superfargoth/crates/sf_fx/src/water.rs`).

- **Things, corpses**: from `EnteredWater`, the first bone or body fast enough, with the mass of the whole `Floater`; again only
  after `mw.water_fx.again_after_s` (1 s) wholly out of the water. A wave over a thing at rest: nothing (`EnteredWater::fall`).
- **People** (`ActionBody`, awake `Mover`): the tick the feet go under after one in the air, at that tick's falling speed. Mass: 75 kg by
  the capsule's volume against a person's. Wading, swimming, flying, a teleport, walking on water: nothing.
- **Under water** (`fx.below.enabled`, off): the record's `below` (`superfargoth/crates/sf_fx/src/below.rs`), played by `superfargoth/crates/sf_water_fx_bevy/src/below.rs` while the
  eye is under: specks round it by murk, breath by the air left, plunge, limbs, falls. Fed by `bevyrrowind/crates/mw_environment_bevy/src/below.rs`.
- **Legs that wade** (`fx.wading.enabled`, off): the record's `wade` (`Wade`, `superfargoth/crates/sf_fx/src/wade.rs`). By each foot's own speed: it
  goes in, throws water ahead while pushed through (from 5 m/s on spray, `wade_spray`), comes out, drips ever slower. A standing foot under a wave: nothing. `WadingPlugin`
  (`superfargoth/crates/sf_water_fx_bevy/src/wading.rs`, no renderer) follows the feet a host lists each frame in `WadingFeet`; `drawn_feet`
  (`superfargoth/crates/sf_controller_bevy/src/lib.rs`) says where an animated body's are; the game lists whoever is within `reach_m` of the eye
  (`bevyrrowind/crates/mw_environment_bevy/src/wading.rs`). Size: speed over `from_mps`, times the body's girth. `scene level-wade` (WA-48).

## Bevy features used

`bevy_hanabi` 0.20 (compute and render; vendored with one patch, `superfargoth/vendor/README.md`), shared with the falls' spray ([water bodies](water-bodies.md)).

## Switches and counters

`fx.enabled` (true, all of them), who may ask: `fx.hits.enabled` (true), `fx.spells.enabled`, `fx.water.enabled`, `fx.wading.enabled`, `fx.below.enabled`, `fx.uses.enabled` (a used
object's `effect`) (false), `fx.amount`, `fx.distance_scale`, `fx.max_instances`, `fx.max_particles`, `fx.anchor_reach_m`, `fx.sky_fill`, `fx.share_m`
(`superfargoth/crates/sf_fx/src/settings.rs:6`). Counter: `FxStats`, on the panel of
`scene level-particles` (FX-1): a stand for every loaded effect, a new file's too, but for what lands with the rain and `Upright` flames (`bevyrrowind/crates/mw_exterior_bevy/src/level/effects.rs`).

`scene level-fire` (FX-2, level `fire-lab`): the new `torch_flame` and `campfire` (`base/records/fx/`) beside made-up model emitters (`base/levels/fire-lab.emitters.ron`) played as a model's own, the switch
`mw.particles.gpu` on the panel. Any level can say `standing: [(effect, at, size, copies, lamp_m, as_model)]`
(`superfargoth/crates/sf_level/src/effects.rs` `StandingEffect`, `bevyrrowind/crates/mw_exterior_bevy/src/level/burning.rs`).

## Known limits

- Asked for while off, too far away or with no eye: dropped, it never starts by itself later; `StandingFx` does.
- Standing: one instance is one depth among glass and water, and one light; a flame that turns does not turn its `clings` particles.
- `Rate` and `PerMetre` at a `World` place need a key. Played and stopped in one frame: nothing is born, a burst neither.
- Rain's map: a door that swings or an arrow in flight stays in it, where it was, until the next redraw (6 m, or something new).
- Spells: only the player casts so far. In first person `cast` plays at the body's hand, not the drawn arms'. `hit` ignores the body's size.
- Hits: a person's own blood type is not read, bare skin always bleeds; a levelled list that shows a person is `flesh`.
- World: Morrowind's statics and terrain are all `default` until the collision bake stores surface names (a new `COLLISION_FORMAT` and a
  re-bake). A chop into the floor puffs too. Loose things show nothing; a fast tip can pass a thin pole.
- Splashes: a puddle splashes like the sea. Who dies in the water makes none, nor does a knocked-down or Delirium body (no floater).
- Lamps: no spot lights, no shadows; one sum for all emitters that share an instance. The CPU path caps the sum at "fully lit", this one does not.
- `mw.particles.gpu`: the models' own emitters stay hard-edged (`soft_m` 0). The cards of one instance are not sorted among themselves, nor are the seats of a shared one; instances are, each by its own distance (our patch of hanabi, BG-643).
- `erode`: up is the card's own, so `start_deg` and `spin_deg_s` turn it too; a translucent card that is eaten cannot be said.
- An upright card is nearly gone from right above.
- Soft edges hold in the game's own view; another camera that drew particles would read that view's depth. No shadow on particles. Look not seen by the owner, cost not measured ([ledger](../../ledger/particles.md)).

## Specs

[particles](../../../superfargoth/docs/specs/particles.md)
