# Interactions as data (`sf.interact.*` records, IN48)

Which objects offer which uses (slots, slotless verbs, priorities, clips, IK points, materials, NPC adverts) comes from
mod files, merged in load order over the defs the code builds, and hot-reloads in dev builds: a new use of an existing
slot kind needs no rebuild (owner 2026-11-29). New behaviours (a new `SlotKind`, a verb's game effect) stay code.
Parent spec: [interaction.md](interaction.md) "Definitions"; research: `superfargoth/docs/research/interaction-data-2026-11-29.md`
(decision table, section 4). Game side: `bevyrrowind/docs/specs/interaction-adapter.md` "Defs from data (IN48)".

## Reuse check (CONTRIBUTING rule 0)

| Step | Finding | Verdict |
|---|---|---|
| Bevy 0.20 | `AssetLoader` (`bevy_asset-0.20.0/src/loader.rs:32`) loads one typed file per handle and hot-reloads with `file_watcher` (`lib.rs:57-63`), with no notion of several mods patching one record in load order. BSN does field-level scene overrides, but "the `.bsn` file format is not yet released" (`bevy_scene-0.20.0/src/lib.rs:362`), and defs are not entities. | Not used for the def data; clips and meshes a def names stay Bevy assets. |
| Our pipeline | `sf_records` record files (RON, TOML): `define` / `patch` / `delete`, field-path `set` / `merge` / `remove` / `append`, line+column errors, a failing op skipped (`file.rs:1-7`, `patch.rs:12-24`); kinds opt in with `register_serde` (`lib.rs:154`); `sf_mods` load order and `ModReport`; dev hot reload re-runs the record step and sends `RecordsChanged` (`mw_boot_bevy/src/hot_reload.rs:35-45`). | **Used**: the format, the merge and the reload are these. |
| Crates | `ron` and `toml` are already in the graph through `sf_records`. | Nothing new. |
| Ours | The file form, the overlay onto code defs, the matching and the validation below. | Built here (nothing above maps names to an `InteractableDef` or matches objects). |

## Industry comparison

| Engine | Their way | Ours |
|---|---|---|
| UE5 Smart Objects (U: search summaries) | A Smart Object Definition data asset shared by instances: slots, behaviour definitions per slot over the definition's defaults, user tags, activity tags, an object tag query. | `sf.interact.def` = the definition; `SlotKind` = the behaviour (code); `users` = user tags; verbs = activities; `requires` = the object tag query. |
| Bethesda CK (U) | FURN marker entries on the base record: marker keyword (who may use it), entry directions, interaction point; `AnimFurn*` keywords pick the animations. Load order: last plugin wins the whole record; merge tools rebuild field-level merges. | Data keyed by the base record; slots with `users`, `entrances`, `local`, `clips`; field-level merge built in (`sf_records`). |
| OpenMW (U) | Lua activation handlers per object or per record type; the per-object handler can stop the type handlers. | Binding precedence: exact record over model, prefix, class. |
| The Sims (U) | Objects advertise the needs their uses satisfy; the Sim picks by score. | `adverts` stay a def field the AI reads. |

## Data model

**Three record kinds** (plus the four object-use kinds, [interaction-object-use.md](interaction-object-use.md), and a
`DefData.prop_class` field naming an object's prop class, OU3), registered by `sf_interaction::data::register_kinds(&mut RecordDb)` (Bevy-free, as
`sf_calendar::register_kinds` and `sf_ai::register_perception_kinds` are; the adapter calls it from its
`ContentAdapter::register_kinds`, so the kind registry knows them before record files apply):

- **`sf.interact.def`** (`DefData`): one def layer, record id = its key. Every field optional; an absent field leaves
  the code default's value. Names, never hashes: tags, verbs, families and clip families are strings (`"sit"`), turned
  into `TagId::of` / `ClipFamily` at resolve time (today's `TagId` serialises as its FNV hash, `def.rs:28`).
  ```ron
  // DefData (file form; illustrative, the row IN48a fixes the Rust names)
  (
    replace: false,                 // true: ignore the code default, this layer is the whole def
    material: Some("stone"),
    verbs: { "read": Some((priority: 1, requires: (all: [], any: [], none: ["burning"]))), "take": None },
    slots: { "sit_0": Some(( kind: Pose(family: "seat"), local: (translation: (0, 0, 0.3), rotation: (0, 0, 0, 1)),
             band: 0.45, verb: "sit", priority: 0, entrances: [(side: Front, approach: (0, 0, 0.8))],
             clips: "seat.stool", users: (none: ["child"]) )),
             "sit_1": None },
    adverts: { "rest": 0.4 },
    carry: None, destructible: None,   // Some(..) replaces; absent keeps the code default's
  )
  ```
  `verbs`, `slots` and `adverts` are **maps keyed by name**, so two mods adding different verbs merge field by field
  (`sf_records` `Merge` is a deep map merge, `patch.rs:197-226`) and nothing addresses a list index another mod may
  shift. They are plain maps with `#[serde(default)]` (absent = empty = nothing overlaid), never `Option<Map>`:
  patches apply to the record's full serialised tree (`kinds.rs:74-76`) and a path into a `None` fails ("is inside
  None", `patch.rs:103-110`), so `set: {"verbs.read": ..}` must find a map even on a layer that never wrote one.
  A map value `None` removes that entry from the code default; `remove: ["verbs.read"]` is different: it drops this
  layer's entry, so the code default's `read` is back. TOML has no null, so removals are written in RON files.
  **No `.` in a key** (verb names, slot keys, needs): `sf_records` field paths split on `.` (`patch.rs:66`) and a merge
  rejects a dotted key (`patch.rs:208`), so such an entry could never be patched; the validator skips it with a
  `DataIssue`. Tags inside filters are list values, not keys, so a dotted state tag (`door.open`) stays legal there.
  `carry` and `destructible` can be replaced, not removed, by a layer (a removal is a `replace: true` layer).
- **`sf.interact.bind`** (`BindData`): `(match: (record: Some("..."), model: None, prefix: None, class: None), def:
  "<def id>")`, record id = the binding's own name. A def whose record id equals an object's base record id applies
  without a binding (the common case: patch one object).

**Slot keys.** A code default's slots get keys `<verb>_<n>`: its slot verb's name and the slot's ordinal among the
def's slots with that verb (a three-place bench: `sit_0` .. `sit_4` for its five slots; a door: `pass_0`; a light:
`snuff_0`). `_`, not `.` (no dots in keys, above), and a TOML bare key. The key is derived each resolve, never stored,
so a re-bake that changes a bench's places shifts keys with it (documented for modders: replace or remove a measured
bench's slots by key, never count on how many it has). A data slot's key is its map key. `overlay` returns the resolved def's slot keys in
slot order beside it (`ResolvedDef { def, slot_keys }`): a data slot's key can't be derived back from the def.

**Verb vocabulary** (`sf.interact.verb`, `VerbData`: `label`, `priority`, `runs: Option<String>`): the names the
validator accepts and the prompt shows. The pack defines its verbs in its base data file; a mod adds a verb with a
label. A verb with no code handler (`runs` names none the adapter knows) is still offered and its use is approved:
the `Activated` reaches the script slot (interaction.md "Activation contract"), so a script reacts to it; nothing else
runs. `runs: Some("use")` makes it run an existing verb's default action. A label is the English prompt word: the
game's HUD localises prompt words by key (Bevyrrowind: `hud-use-<word>`, `mw_player_bevy/src/hud.rs:112-115`), so a
data label goes through the same lookup and shows as written when no translation has it.

## Resolve (one def per base object)

`InteractionData` (resource, `sf_interaction_bevy`) holds the resolved layers and bindings, rebuilt from the record db
(`rebuild(&RecordDb, &Vocabulary)`, Bevy-free logic in `sf_interaction::data`). A game hook asks it when a placement
enters R0, before it sends `IndexChange::Insert`:

`resolve(facts, code_default: Option<&InteractableDef>) -> Resolved` with `facts = ObjectFacts { record: RecordId,
model: Option<String>, class: TagId }` (the adapter's opaque class tag: the framework never names a record class).

1. **Layer**: the `sf.interact.def` whose id is `facts.record`; else the binding of the most specific matching
   `match`: `record` > `model` (exact, lowercase VFS path) > `prefix` (longest record-id prefix wins) > `class`; equal
   specificity: the later source in load order (the binding's `RecordDb::entry::<BindData>(id).last_touched_by()`,
   `store.rs:66`), then the binding id (stable).
2. **Precedence** inside the record db is the load order: the game pack's own data files load as its base mod's
   record files, before every mod, so code default < pack data < mods in order. Mods patch the pack's layer with
   ordinary `patch` ops (`set: {"verbs.read": None}`); `sf_records` merges disjoint fields and reports overlaps.
   IN48 never calls `sf_records::patch::apply_ops` itself: record files reach the db through `apply_record_file`, and
   the overlay onto the code default is this crate's own typed code (step 3), not a value-tree patch.
3. **Overlay** (`overlay(code, layer, vocab) -> Result<InteractableDef, Vec<DataIssue>>`): `replace` or no code
   default = the layer alone (an empty `slots` and `verbs` layer = no def); else the code default, then each present
   field of the layer: `verbs` entries add, replace (same verb) or remove slotless verbs; `slots` entries add (a new
   key), replace (a code key) or remove; `adverts` likewise by need; scalars replace. The result's `id` is
   `facts.record`. Order of `verbs` and `slots`: code order, then new keys in key order (deterministic; focus ranks by
   priority anyway).
4. **Outcome**: `Resolved::Code` (no layer: the hook sends its default untouched, zero cost), `Resolved::Data(Arc<ResolvedDef>)`
   (cached per `(layer id, record)` until the next rebuild), or `Resolved::None` (the layer removes every use: the
   placement is not indexed).

A hook with no code default for a placement (today's furniture hook returns early) still asks, so a data-only def
makes any placement the hook sees interactable.

## Validation

At `rebuild` every layer and binding is checked against the `Vocabulary` the adapter registers (verb names from
`sf.interact.verb`, known state and user tags, pose families, clip families, material tags) and the code's `SlotKind`
variants (serde already rejects an unknown variant or field: a file:line `FileError` at load, `file.rs:35-47`). A
semantic issue (unknown verb, tag, family, clip family; a `.` in a verb, slot or need key; a binding naming a missing
def; a `match` with no key) is a
`DataIssue { kind, record, source, field, message }` (`source` = the name of the mod that last wrote the record:
`RecordDb::entry::<T>(id)?.last_touched_by()` then `RecordDb::source(..).name`, `store.rs:66`, `lib.rs:127`; the db has
no by-record source call): logged once as a warning, collected for the mod report, and that entry (not the whole layer)
is skipped. Never a panic, never a crash at use: a skipped entry is as if absent.

## Reload, saves, net

- **Dev hot reload.** On the game's record reload (`LiveRecords` replaced), the host calls `rebuild` on the new db; when the resolved
  layers differ, `InteractionDataChanged` is sent and each hook re-resolves its resident placements and re-sends
  `Insert` for those whose def changed. The shell's re-insert ends holds **by slot index** only: on indices listed
  `disabled` or past the new slot count (`sf_interaction_bevy/src/lib.rs:931-934`). A layer that removes or inserts a
  slot before others shifts indices, and a sitter would silently move to another slot's claim. So the hook compares
  slot keys: the old keys a prefix of the new ones (fields changed, slots appended) = plain `Insert`; otherwise
  `Remove { reason: SlotDisabled }` then `Insert` (every hold on that placement ends; dev reload only, so a rare,
  honest stand-up beats a wrong claim). Release builds rebuild once at load.
- **Saves** reference placements and verbs, never a def's content; defs are rebuilt at load. A save made with a mod
  whose def is gone loads: the object offers what the current defs offer.
- **Net.** Host and client must resolve the same defs. Interaction record files are record files, so whatever the net
  join compares for record files covers them; nothing interaction-specific. Today the profile fingerprint
  (`sf_mods/src/load.rs:130-170`) keys a mod's on-disk files by (path, size, mtime), and the builtin mod's embedded
  base records (a `MemSource`, no stat) by their bytes through the adapter stamp (`mw_mods/src/lib.rs:522-534`): a
  local change is always caught. The net spec's join check reuses that fingerprint, whose mtimes differ between two
  machines with identical mods; that is the net spec's to fix (`docs/bugs.md` BG-101), not IN48's.

## Cost

`rebuild` walks the layers once (hundreds of records: microseconds to a millisecond, measured by IN48b's test, not
a frame cost: load and reload only). `resolve` per R0 activation: one hash lookup, the binding scan only when the
record has no layer (bindings indexed by record, model and class; prefixes in a sorted vector), an overlay only on a
hit (cached). No per-frame work.

## Modder page (short)

```ron
// my_mod/records/interact.ron: let people read the signposts, drop "take" from one candle.
[
  define(kind: "sf.interact.verb", id: "read_sign", value: (label: "Read", priority: 1, runs: None)),
  define(kind: "sf.interact.def", id: "my_mod/signpost", value: (verbs: { "read_sign": Some((priority: 1)) })),
  define(kind: "sf.interact.bind", id: "my_mod/signposts", value: (match: (prefix: Some("signpost_")), def: "my_mod/signpost")),
  patch(kind: "sf.interact.def", id: "candle_01", set: { "verbs.take": None }),
]
```
In a dev build, save the file: objects in the loaded cells pick it up. A typo in a verb name is a warning naming the
mod and the record; the rest of the file still applies. (`candle_01` works only once the pack's base data
has a layer for it or the patch is a `define`: a `patch` of a record nobody defined is an error, `file.rs`; the
adapter page lists which records the base data defines and gives the pack's own example with real record ids.)

## Build slices

| Row | Deliverable | Claims | Test (exact) |
|---|---|---|---|
| IN48a | core: `sf_interaction::data` (`DefData`, `BindData`, `VerbData`, `ObjectFacts`, `Vocabulary`, `slot_keys`, `overlay`, `Bindings::resolve`, `DataIssue`, `register_kinds`), Bevy-free | `sf_interaction/src/{data.rs,lib.rs,tests_data.rs}` | a chair default + a layer adding `read` and removing `sit_0` -> verbs `[.., read]`, slot `sit_0` gone, others unchanged, `slot_keys` match; `replace` -> the layer alone; an empty replace -> `None`; bench keys `sit_0..sit_4`; binding precedence record > model > longest prefix > class, ties by load order; unknown verb, unknown family and a dotted key -> one `DataIssue` each, entry skipped, the rest applied; `DefData` RON round trip with names; a `patch` `set: {"verbs.read": ..}` on a layer defined without `verbs` applies (plain default map) |
| IN48b | shell: `InteractionData` (`rebuild`, `resolve` cache), `InteractionDataChanged` | `sf_interaction_bevy/src/{data.rs,lib.rs,tests_data.rs}` | a `RecordDb` from two RON record files (base defines, mod patches `verbs.read`) resolves the merged layer; a third file with an unknown verb logs one issue and keeps the rest; rebuild with a changed file sends one `InteractionDataChanged`, an unchanged one none; `#[ignore = "measurement: ..."]` rebuild time over 1,000 layers |
| IN48c | game hooks: furniture, door and light hooks resolve through `InteractionData` (facts: base id, model path, class tag), data-only defs for the furniture hook's classes, re-insert residents on `InteractionDataChanged` (prefix rule above); with the sit switch off a `Resolved::Data` def keeps its non-`Pose` uses (its `Pose` slots go in `disabled`, indices stable; code defs keep today's `bare_of`); the dev `RecordsChanged` calls `rebuild` | `mw_interaction_bevy/src/{data.rs,index.rs,door.rs,light.rs,lib.rs,tests_data.rs}`, `mw_exterior_bevy/src/exterior.rs` (host: load + reload) | headless: a synthetic static with no code def + a layer -> indexed, offers its verb, still offered with sit off; a door layer removing `close` -> `open` only; a changed layer + `InteractionDataChanged` re-inserts the resident once, an unchanged placement not at all; a layer removing `sit_0` under a sitter on `sit_1` ends that hold (Remove + Insert), a field change on `sit_0` keeps it |
| IN48d | the pack's vocabulary: built in code from its ported activation table (every offered verb and its prompt) plus its base data's `sf.interact.verb` records (verbs no row names), mods adding or relabelling verbs; the kinds registered by the pack's content adapter; the prompt shows a data label when one is defined, else the row's prompt, else `?` (the adapter section names the files). Prompt strings become `Cow<'static, str>` (today `&'static str`: `mw_player_bevy/src/lib.rs:843-869` `FocusTarget::verb`, `PromptExtras`, `Activatable`), so row words stay borrowed and only data labels allocate | `mw_interaction/src/{data.rs,lib.rs}`, `mw_interaction_bevy/src/input.rs`, `mw_player_bevy/src/{lib.rs,hud.rs}` (the string type only), `mw_mods/src/lib.rs` (`register_kinds` line, `bevyrrowind/base/records/` entry), `mw_mods/Cargo.toml` (+ `sf_interaction`, Bevy-free; `cargo deny check`, `cargo hakari generate --diff`), `bevyrrowind/base/records/interaction.ron` | every verb const of the pack's code has a label in the vocabulary; the prompt words of the IN47d tests are unchanged; a mod verb's label shows on the prompt; a mod relabel of a row verb shows the new label |
| IN48e | example mod + modder page: the pack's example file (this page's file with real record ids) and the adapter section's record list | the example file, `bevyrrowind/docs/specs/interaction-adapter.md` | the example parses and validates with zero issues over the real record db (skip without data) |
| IN48f | reachability over the pack's real content: a temp mod dir with one record file adds a labelled verb to a real object with no def today (the adapter section names the cell and how the test picks the object); its focus offers it with its label | `mw_interaction_bevy/src/tests_reach.rs` | skips with a message without Morrowind data; the verb is offered, the file removed + rebuild -> not offered, no rebuild of the game |

**Reviewed (IN48-REV, 2026-11-29)** against `sf_records` (`patch.rs`, `kinds.rs`, `store.rs`, `lib.rs`), `sf_mods`
`load.rs`, `sf_interaction_bevy` `step`, `mw_interaction` `defs.rs` / `light.rs`, `mw_interaction_bevy` `index.rs`,
`breakable.rs`, `input.rs`, `mw_player_bevy` and Morrowind.esm. Fixed: slot keys `<verb>_<n>` (dotted keys can't be
patched), maps as plain default fields, `set: None` vs `remove`, provenance through `Entry::last_touched_by`, the
index-shift on reload (prefix rule), data verbs surviving the sit switch, the prompt string type and the `mw_mods`
manifest in IN48d, the net fingerprint (BG-101). Confirmed: door slot verb `pass` (`defs.rs:308`), carryable lights'
`take` is a def verb (`light.rs:96`), `register_kinds` at `mw_mods/src/lib.rs:465`, ids lowercased (`id.rs:14-19`).

**As built (IN48a, 2026-11-29).** `sf_interaction::data` (`data.rs`, 10 tests in `tests_data.rs`). Validation and
names-to-tags run once in `compile(record, &DefData, &Vocabulary) -> (Layer, Vec<DataIssue>)` (bad entries dropped),
so `overlay(code, &Layer, record, vocab) -> Option<ResolvedDef>` is infallible. A slot entry is a whole `SlotData`
(`kind` and `verb` required) that replaces a code slot by key; a verb entry is field-level (`priority`, `requires`
absent = the code verb's, else the vocabulary's priority). `DataIssue { kind: Problem, record_kind, record, source:
Option, field, message }`. `source` is filled by `Bindings::from_db` and `last_source`; the shell fills it for layers.
A binding's `match` takes exactly one key (else `MatchKeys`); ties go to the greater (last-touch source index, binding id).
Data levers hold `positions` only, because links name placements. "No uses left" means no slot, verb, carry or
destructible, so a layer that only makes an object breakable still makes a def. A code slot whose verb is not in the
vocabulary gets the key `#<hash>_<n>`.

**As built (IN48b, 2026-11-29).** `sf_interaction_bevy::data` (3 tests + 1 measurement, `tests_data.rs`). The
plugin registers `InteractionData` (layers, `Bindings`, the vocabulary = the adapter's base + `sf.interact.verb`
records, issues, cache, `generation`) and `InteractionDataChanged`. `rebuild(&db, &base) -> bool` compiles every layer
and fills each issue's `source`. A change in layers, bindings or vocabulary clears the cache and bumps `generation`.
`rebuild_interaction_data(world, ..)` sends one message per change. `resolve(&mut self, facts, code) -> Resolved
{ Code, Data(Arc<ResolvedDef>), None }`, cached per (layer, record), because hooks build one code default per base
record. A rebuild of 1,000 layers takes 2.7 ms (3.6 ms unchanged, debug build, 2026-11-29); it runs on load and reload only. The shell has no logger, so the game hook logs `issues()`. `sf_records` became a normal dependency (it was
`physics`-only).

**As built (IN48c, 2026-12-01).** `mw_interaction_bevy::data` (6 tests, `tests_data.rs`): `facts`, `pick_with`
(no layer: the code default, no facts built), `change` (keep / insert / remove+insert / remove by the prefix rule),
`rebuild` (logs issues once per changed rebuild), `PackVocabulary` (IN48d fills it). Furniture resolves per record;
doors and lights per placement through the shell's new `resolve_fresh` (their doorway and flame differ per
placement, so the per-record cache would be wrong). The breakables table is applied after the layer, so it wins on
material and destructible. Every R0 placement of the furniture classes stays resident (a `Placement` clone, no
allocation), so a layer added by a dev reload reaches loaded cells. Snuff off also strips `relight` from a data
def. The reload call is a host system in `mw_exterior_bevy` on `LiveRecords` change, not in `hot_reload.rs`
(`mw_boot_bevy` does not depend on the interaction crates).

**As built (IN48d, 2026-12-01).** `mw_interaction::data::vocabulary` (4 tests): the offered rows' verbs (first row's
prompt as label, the defs' priorities), tags `lit locked burning wet charred door.open npc`, the eight materials,
families and clip families; the builtin `bevyrrowind/base/records/interaction.ron` adds `search`, `pickpocket`,
`browse`, `pass`; `mw_mods` registers the kinds (adapter and `base_record_db`). Prompt words go through
`mw_interaction_bevy::input::verb_label` (data label when it differs from the row's, owned; else the row's,
borrowed); `FocusTarget::verb` and `PromptExtras::{secondary, rows}` are `Cow<'static, str>`, `Activatable` stays
`&'static str` (rows only). A def'd target nothing named (a static given a class verb by data) now prompts the verb
alone instead of nothing.

**As built (IN48e, 2026-12-01).** `bevyrrowind/crates/mw_mods/data/examples/interact_example.ron` (not loaded):
`read_sign` verb, a def bound by `prefix: "furn_de_signpost_"`, and `light_com_candle_01_64` defined then patched
`verbs.take: None`. `mw_interaction_bevy` `tests_reach.rs` (skips without an install) loads Morrowind.esm + the base
file + the example: zero issues; the four signpost `STAT`s resolve with `read_sign`; the candle's real light def
loses `take` only. The adapter section lists the base data's records.

**As built (IN48f, 2026-12-01).** `mw_interaction_bevy` `tests_reach.rs` (skips without an install): in Arrille's
Tradehouse the first `STAT` that is no census furniture and that the hook leaves unindexed (`in_c_stair_plain_tall_01`)
gets `read_sign` "Read" from a record file written to a temp mod dir; `data::rebuild` over a db re-read from disk
indexes it and the focus prompt shows "Read"; the file deleted + rebuild removes it. Same app, no restart.

**Out of IN48:** new slot kinds or verb effects (code); jobs (IN42 adds its `sf.interact.job` kind through the same
`register_kinds` and `Vocabulary`); a mod manager UI for issues (the mod report lists them).
