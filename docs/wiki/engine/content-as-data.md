# Content as data: what is a text file, and which one

## What it does

Code says what a character *can* do; text files say what it *does*. The test (CONTRIBUTING "Content is a text file,
never Rust"): can you change it, **and add one more**, by saving a file while a dev build runs?

| In Rust | In a file |
|---|---|
| verbs (walk, sit, take, put back, use), solvers (IK, inertialization, paths) | which verb, on what, in what order, until when |
| kinds of condition, the runner that steps through a list | the conditions and the list |
| what a test player can do and see (`sf_playtest`) | a playthrough (`playtests/<name>.ron`), a skill (`playtests/skill/<name>.ron`) |
| file formats, record types | every record: clips, kinds of object, marks, blend times, who, where, how often |

## Which file

Records live in `bevyrrowind/base/records/` unless another path is given.

| To add or change | Record kind | File |
|---|---|---|
| A routine (a chain of object uses) | `sf.interact.activity` | `activities.ron` |
| An everyday gesture, what it asks for nearby | `sf.interact.mannerism`, `.landmark` | `mannerisms.ron` |
| How an object is held and used, kinds of object | `sf.interact.use`, `.prop_class`, `.carry_class`, `.bind`; `sf.anim.hand_pose`, `.hand_frame` | `object_use.ron` |
| Places to sit, lie, lean; verbs; clip families and fallbacks; bases (what a body is in: parts, sleeps, hips on the seat) and which census furniture shape gets which family (`measured`) | `sf.interact.def`, `.verb`, `.clip_family`, `.clip_fallback` | `interaction.ron` |
| Who is where at what hour | `sf.ai.schedule`, `mw.ai.schedule_rule` | `schedules.ron` |
| What there is to do in a kind of place, and which places are of that kind | `sf.ai.place`, `.offer_group`; `mw.ai.place_rule` | `places.ron` |
| Who takes cover when they shoot, and how gladly | `sf.ai.cover_of`; `sf.ai.cover` | `cover.ron` |
| How people react, and who has which temper | `sf.ai.concern_kind`, `.concern_rule`; `sf.ai.temperament_of` | `reactions.ron`, `temperaments.ron` |
| The bodies that walk, a navmesh each (size, step, slope, water, grain); bake after a change | `sf.nav.agent` | `nav_agents.ron` |
| Who may mantle, vault, drop or jump at a navmesh link, and how far | `sf.ai.moves_of` | `moves.ron` |
| Framework defaults of reactions and drives | `sf.ai.concern_feed`, `.temperament`; `.drive`, `.consideration` | `superfargoth/base/framework/records/` |
| The clip behind a slot | none (a table) | `bevyrrowind/base/animation/sources.ron` |
| The clip a clip starts from or ends on | `starts_from`, `ends_on` of its slot; how much gap the bake closes: the `pose_match` block | the same file |
| A posed move | none (a file each) | `bevyrrowind/base/animation/poses/` |
| States, when each applies, blends between them, body corrections (lean, look, feet) | none (a file each) | `bevyrrowind/base/animation/graphs/*.animgraph.ron` (words: `animation.md` "Short notation") |
| Dialogue replies, checks, chat; lamp rounds | none (a file each) | `bevyrrowind/base/{dialogue,ai}/` |
| The sword moveset (attacks, windows, costs), the sparring dummy's schedule | none (a file each) | `bevyrrowind/base/combat/movesets/sword_1h.ron`, `base/combat/sparring.ron` |
| Which moveset and which draw and sheathe clips a held weapon type plays | none (a table; one more class = one more row) | `bevyrrowind/base/combat/weapon_classes.ron` |
| The framework's move rules (locomotion, mantles, sitting) | none (a file each) | `superfargoth/base/framework/rules/{base,traversal,seat}.ron` |
| A test level, its scene kit, the scene list | none (a file each) | `bevyrrowind/base/levels/<name>.ron`, `<name>.kit.ron`, `bevyrrowind/base/scenes.ron` (listed from the folder) |
| A big level out of repeated pieces; a benchmark of the sample | none (`repeat:` in the level; a file) | any level file; `superfargoth/crates/sf_sample/base/assets/benchmarks/<name>.ron` |
| The bake's lamp emitter overrides and texture pack profiles | none (a file each; a mod's `bake/lamp_emitters.ron` replaces the builtin, `scrib/lamp_emitters.ron` adds to it) | `bevyrrowind/base/bake/{lamp_emitters,texture_profiles}.ron` |
| What stands on which options page, in what order and group; what players do not see | `ui.option_page` | `bevyrrowind/base/records/option_pages.ron` (the framework's: `superfargoth/base/framework/records/option_pages.ron`) |
| The Display page's rows and the window sizes it offers | `ui.setting`, `ui.window_sizes` | `superfargoth/base/framework/ui/display.ron` (a mod replaces the file) |
| A font for signs the theme's font lacks | none (a font file each) | `superfargoth/base/framework/ui/fonts/fallback/`, or a mod's `framework/ui/fonts/fallback/` |
| One more UI theme the player can pick | `ui.theme` | `bevyrrowind/base/records/ui_themes.ron`, its sheet in `base/ui/themes/<id>/theme.css` |
| The UI theme's rules, the game's English strings | none (a file each) | `bevyrrowind/base/ui/morrowind/theme.css`, `base/l10n/en/bevyrrowind.ftl` |
| Groundcover species and rules; worldgen species, geology, rock textures, kinds of anchor and road tables | none (a file each) | `bevyrrowind/base/data/{groundcover.ron,worldgen-kit.toml,worldgen-site.toml}`, `base/worldgen/{scatter_species,geology,rock_textures}.toml` |
| A generated world's own plants and rocks: habitats, leading trees (`rank`), rock groups by size (`tier`), kinds by shore and slope; bake the world after a change | none (a file per world) | `superfargoth/base/framework/worldgen/worlds/<world>.species.toml` |
| What a generated world's ground is made of: materials with a colour, and where each lies (climate, rock, slope, water, roads, fields); bake the world after a change | none (a file per world) | `superfargoth/base/framework/worldgen/worlds/<world>.materials.toml` |
| Which of the game's land textures stand for those materials (read at load, no bake) | none (a table) | `bevyrrowind/base/worldgen/ground_materials.toml` |
| Which of the game's models stand for a generated world's plants and rocks (read at load, no bake) | none (a table per world) | `bevyrrowind/base/worldgen/scatter_models.toml` |
| The framework's combat difficulty rows, ragdoll reaction curves, rock classes, climate classes and rock regimes | none (a file each) | `superfargoth/base/framework/{combat,ragdoll,rockgen,worldgen}/` |
| Who buys stolen goods, and at what part of the price (counts while `crime.fence.enabled` is on) | `sf.crime.fence` | `fences.ron` |
| How a spell's bolt flies (size, speed, drop, life), for all or for one magic effect | `sf.combat.projectile` | `projectiles.ron` |
| What a quest asks for, by stage (read once the tracked quest has its host) | `sf.quest.steps` | `quest_steps.ron` |
| A magic effect, a word, a spell made of words (read by the engine, no game registers the kinds yet) | `sf.effects.effect`, `sf.effects.word`, `sf.effects.spell` | `superfargoth/docs/specs/magic.md` M1 |
| What burns, gets wet, freezes: a state that lasts, and what sets it off or ends it | `sf.effects.state`, `sf.effects.reaction` | `world_reacts.ron` |
| Which materials and lamps react at all, for objects nobody gave tags | `sf.effects.thing` | `world_reacts.ron` |
| A group of the magic window (which spells, which items cast by hand, title, column) | `sf.effects.book_section` | `magic_window.ron` |
| A game screen's layer and whether the world waits (every screen; a mod patches or adds one; read by `mw_boot_bevy/src/ui_screens.rs`, a saved change counts from the next opening) | `ui.screen` | `bevyrrowind/base/records/screens.ron` |
| An entry of a menu, and where it stands (so far the pause menu; what an entry does is a `PauseChoice`) | `ui.menu_entry` | `bevyrrowind/base/records/screens.ron`; the sample's `records/ui.ron` |
| A particle effect | `sf.fx.effect` | `fx/<name>.ron`, one file each ([particles](particles.md)) |
| A kind of cloth | `sf.cloth.kind` | `cloth/<name>.ron`, one file each ([cloth](cloth.md)) |
| A kind of hot air that bends the picture (a plume, a layer) | `sf.heat.source` | `heat.ron` ([heat haze](heat-haze.md)); where in a test level: its word `heat` |
| Which particle effects a spell plays (cast, trail, burst, hit), for all or for one magic effect | `sf.fx.spell` | `spell_fx.ron` |
| Which items are soul gems | `mw.soul_gems` | `soul_gems.ron` |
| Who drowns and who sinks in the engine's sample | `sample.swimmer` | `superfargoth/crates/sf_sample/base/assets/records/swimming.ron` |
| Which splash a fall into water plays, by its energy | `sf.fx.water` | `water_fx.ron` |
| What a fight sounds like: a weapon's swing and what it adds to a hit; a sound under a name of its own, with its range of pitch and volume | `sf.combat.weapon_sound`; `sf.audio.cue` | `blow_sounds.ron` (what the struck material adds: `sound` in `hit_feel.ron`) |
| What a swing throws up on a wall, a tree or a rock, by the surface's name | `sf.fx.surface` | `surface_fx.ron` |
| What a landed hit shows (and may override in its feel), by weapon weight, tier and struck material | `sf.combat.hit_feel` | `hit_feel.ron` |
| Which music plays when (a mood: its folders and tracks, when, priority) | `sf.audio.music` | `music.ron` |
| What a surface sounds like when something of it hits something, or slides | `sf.audio.impact` | `impact_sounds.ron` |
| What an item is made of, by its class or its id | `mw.item.surface` | `item_surfaces.ron` |
| The shape of a print in snow and ash; who leaves which (worn boots, race, creature, model) | `sf.surface.print`; `mw.foot.print` | `foot_prints/*.ron`; `foot_rules.ron` |
| What moss looks like (a picture, or one drawn from noise); how mossy a region is | `surface.layer`; `moss` of `weather.climate` | `bevyrrowind/base/weather/surface-looks.ron`; `weather/level-climates.ron` |
| What a model is made of, by a word in its textures' names; live for loaded models | `sf.surface.texture` | `texture_surfaces.ron` |
| Which objects break, into what, how much they hold; one object more (`mw.break.object`) or one kept whole | `mw.break.class`, `.object`, `.whole` | `breakables.ron` |
| What a thing is for making (traits), where things are thrown together, what comes out, what it can do, a recipe page (`sf_crafting`; the sample's: `sf_sample/base/assets/records/making.ron`, with its tables, `sample.table`) | `sf.craft.traits`, `.way`, `.outcome`, `.power`, `.page` | `superfargoth/docs/specs/crafting.md` "Record formats" |
| What a human body is measured by, a slider that shapes it (what it changes, what it holds), a ready-made person; fit again after a change of the first two | `sf.human.measure`, `.point`, `.slider`; `.preset` | `superfargoth/base/framework/records/human.ron` ([spec](../../../superfargoth/docs/specs/human-measures.md)) |
| Which of those sliders and parts the creation screen's step of shaping a person offers, and which parts a second person changes (asked only with `character.human.enabled` on); the words of a person, slider or part | step `kind: shape` of `sf.chargen.flow`; Fluent `chargen-person-<id>`, `chargen-slider-<id>` (dashes for underscores; without one the id is shown) | `bevyrrowind/base/records/chargen.ron`, `bevyrrowind/base/l10n/en/bevyrrowind.ftl` ([spec](../../../superfargoth/docs/specs/human-creator.md)) |
| Which expressions of the ready-made human can move while it is shown; colour and roughness of each of its surfaces | none (a file; a mod's wins, live) | `superfargoth/base/framework/human/human.ron` ([adjustable human](parametric-human.md)); who stands in a test level: its word `humans`; its sliders: rows of the level's kit |
| How skin, eyes and hair answer to light, by name; one more look | none (a file; a mod's wins, live) | `superfargoth/base/framework/human/looks.ron` ([skin, eyes and hair](skin-eyes-hair.md)); pieces in a test level: its word `body_parts` |
| What the ready-made human can put on (a garment cut from the body), and how every garment is fitted to a body | none (a file; a mod's wins, live) | `superfargoth/base/framework/human/wardrobe.ron`; which joints make which part of the body: `parts.ron` beside it |
| A feel number of a system | `sf.tunable` over a declared tunable | the base game: `tunables.ron`; a mod: a line `name = value  # why` in its `tunables/<anything>.toml` (no manifest entry; spec `tunables.md`); your own values: `<user data>/mods/my-tunables/tunables/my/<system>.toml`, written by a dev run with every tunable commented out (baked values only in a mod, then bake). All live when saved in a dev build |

How an object moves when used (lever, button, bell): `motions` of its `sf.interact.def` (`base/records/touch.ron`).

## How it works

- **Records.** A file holds `define`, `patch` and `delete` entries; a mod's file uses the same words, so the base game
  has no private path. Any `.ron` file in a record folder is applied, in order of name (`mw_mods/src/lib.rs`
  `RECORD_FOLDERS`; kinds: `register_kinds`). Tests read a shipped file with `mw_base::GAME.text(path)`, never `include_str!`.
- **A missing word in a format** (a condition, a step) is added once, generic, with a test that uses it under a made-up
  name. Never a host, a state machine or a name test for one routine.
- **Live edits, dev builds only.** A watcher publishes changed files; record files re-run the record step
  (`mw_boot_bevy/src/hot_reload.rs:1`), and tunables follow (`mw_exterior_bevy/src/quality_presets.rs`
  `reload_mod_records`: a value from a later mod wins over a graphics preset's at every level, else the preset stands and the log says so). Clip sources and graphs re-bake on a worker and swap
  (`mw_exterior_bevy/src/anim_hot.rs`); an animation that was playing restarts.

## Switches and counters

`node tools/content-census.mjs` counts content still in Rust, per crate; `--list <text>` shows it, `--check` (CI
`policy` job) fails when a crate's count of a rule rises over `tools/content-baseline.json`.

| Rule | Counts |
|---|---|
| `embed` | a content file compiled in with `include_str!` |
| `names` | a fixed list of names in a gameplay crate |
| `nametest` | code that spells a name the data files define |
| `blend` | a blend time at a transition |
| `field` | a feel-named field set to a literal in a gameplay crate |
| `ron` | RON with numbers inside a Rust string |

Code vocabulary or a file format opts out: `// content: code (reason)` on the line or the one above.

## Known limits

- A new state needs a file, but what the game *tells* a graph (a new parameter) is code: `mw_graphs/src/names.rs`.
- The turn clips and the get-ups are listed in the graph and in `names.rs`; a test compares them.
- Since 2026-12-13 no content file is compiled in (`content-census --list embed` is 0 apart from the Luau runtime
  library, which is code). The tables of the last slice (worldgen, groundcover, difficulty, reactions, rock and climate
  classes, texture profiles, the theme rules, the strings) are read from the base folders at run time by the crate that
  needs them (a lazily read `static` and a `*_PATH` constant), not through the VFS: edit one and nothing compiles, but a mod
  cannot replace it. The lamp overrides are the exception: the bake reads them as a VFS file, so a mod's layer wins.

## Specs

`superfargoth/docs/specs/`: `interaction-activities.md`, `interaction-object-use.md`, `tunables.md`, `mods.md`;
`animation.md` (graphs). Pipeline underneath: [Content pipeline](content-pipeline.md).
