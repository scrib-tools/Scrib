# Content as data: what is a text file, and which one

## What it does

Code says what a character *can* do; text files say what it *does*. The test (CONTRIBUTING "Content is a text file,
never Rust"): can you change it, **and add one more**, by saving a file while a dev build runs?

| In Rust | In a file |
|---|---|
| verbs (walk, sit, take, put back, use), solvers (IK, inertialization, paths) | which verb, on what, in what order, until when |
| kinds of condition, the runner that steps through a list | the conditions and the list |
| file formats, record types | every record: clips, kinds of object, marks, blend times, who, where, how often |

## Which file

Records live in `bevyrrowind/base/records/` unless another path is given.

| To add or change | Record kind | File |
|---|---|---|
| A routine (a chain of object uses) | `sf.interact.activity` | `activities.ron` |
| An everyday gesture, what it asks for nearby | `sf.interact.mannerism`, `.landmark` | `mannerisms.ron` |
| How an object is held and used, kinds of object | `sf.interact.use`, `.prop_class`, `.carry_class`, `.bind`; `sf.anim.hand_pose`, `.hand_frame` | `object_use.ron` |
| Places to sit, lie, lean; verbs; clip families and fallbacks | `sf.interact.def`, `.verb`, `.clip_family`, `.clip_fallback` | `interaction.ron` |
| Who is where at what hour | `sf.ai.schedule`, `mw.ai.schedule_rule` | `schedules.ron` |
| How people react, and who has which temper | `sf.ai.concern_kind`, `.concern_rule`; `sf.ai.temperament_of` | `reactions.ron`, `temperaments.ron` |
| Framework defaults of reactions and drives | `sf.ai.concern_feed`, `.temperament`; `.drive`, `.consideration` | `superfargoth/base/framework/records/` |
| The clip behind a slot | none (a table) | `bevyrrowind/base/animation/sources.ron` |
| A posed move | none (a file each) | `bevyrrowind/base/animation/poses/` |
| Join times between animations | the `joins` table of a graph | `bevyrrowind/base/animation/graphs/*.animgraph.ron`, generated: see below |
| Dialogue replies, checks, chat; lamp rounds | none (a file each) | `bevyrrowind/base/{dialogue,ai}/` |
| A feel number of a system | `sf.tunable` over a declared tunable | `tunables.ron` (spec `tunables.md`) |

## How it works

- **Records.** A file holds `define`, `patch` and `delete` entries; a mod's file uses the same words, so the base game
  has no private path. Any `.ron` file in a record folder is applied, in order of name (`mw_mods/src/lib.rs`
  `RECORD_FOLDERS`; kinds: `register_kinds`). Tests read a shipped file with `mw_base::GAME.text(path)`, never `include_str!`.
- **A missing word in a format** (a condition, a step) is added once, generic, with a test that uses it under a made-up
  name. Never a host, a state machine or a name test for one routine.
- **Live edits, dev builds only.** A watcher publishes changed files; record files re-run the record step
  (`mw_boot_bevy/src/hot_reload.rs:1`). Clip sources and graphs re-bake on a worker and swap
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

- The base files are compiled in: an edit to one is live in a dev build, but the next build recompiles its crate and
  those above it, and a new file needs a line in a Rust list (the fix is
  designed: `bevyrrowind/docs/specs/base-content.md`). A new record goes in an existing file where one fits.
- The game's graphs are written by `mw_graphs/src/build.rs`; a test compares the files with its output
  (`mw_graphs/src/tests.rs:12`). Until that is turned round, edit the builder and bless.
- The sword moveset (`mw_combat/data/movesets/`) and the action rules (`sf_action/src/*_rules.ron`) are text, but
  compiled in and read outside the mod system: no live edit, no patch by a mod.

## Specs

`superfargoth/docs/specs/`: `interaction-activities.md`, `interaction-object-use.md`, `tunables.md`, `mods.md`;
`animation.md` (graphs). Pipeline underneath: [Content pipeline](content-pipeline.md).
