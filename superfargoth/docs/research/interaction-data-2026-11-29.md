# Interactions as data: research (IN48-R, 2026-11-29)

Question (owner 2026-11-29): add or change which objects offer which uses (slots, verbs, priorities, clips, IK points,
NPC adverts) from mod files, without recompiling, hot-reloaded in dev, with today's code-built defs as defaults a file
overrides or extends. New behaviours (a new `SlotKind`) stay code. This doc feeds IN48-S
(`superfargoth/docs/specs/interaction-data.md`).

Source marks: **R** = read in full this pass (our code, Bevy 0.20 source in the cargo registry); **U** = only a search
summary of the page could be read this pass (no page fetch was available to this loop), so the claim is the summary's
and should be re-read before a spec leans on a detail.

## 1. What we have today (R)

- **Defs are built in Rust, per placement.** `InteractableDef` (`superfargoth/crates/sf_interaction/src/def.rs:71`):
  `id: RecordId`, `slots: Vec<SlotDef>`, slotless `verbs`, `material`, `destructible`, `carry`, `adverts: Vec<(TagId,
  f32)>`; every type in it derives serde (`def.rs:28-272`). The shell keeps one def per placement
  (`InteractionDefs(BTreeMap<PlacementId, Arc<InteractableDef>>)`, `sf_interaction_bevy/src/activate.rs:57`), filled by
  the game's hooks (door, furniture, light, breakable). Morrowind builds them in `mw_interaction/src/{defs,light,bash,
  breakable}.rs`; census furniture defs are a **bake product** keyed by base `RecordId` (`mw_bake/src/interact.rs:1-20`:
  measured from each model's triangles, `def_for` with the `FurnitureParams` defaults).
- **Tags are hashes.** `TagId(u32)` = FNV-1a of the name (`def.rs:28-36`), serialised as the number: a file written
  against today's serde shape would carry `3456789012`, not `"sit"`.
- **Record files exist and are generic.** `sf_records` loads serde kinds from RON or TOML record files
  (`apply_record_file`, `sf_records/src/file.rs:65`): `define`, `patch`, `delete` per record, a syntax error rejects the
  file, every other failing op is reported with line and column and skipped, a patch applies all its field ops or none
  (`file.rs:1-7`). Patches are field-path ops on a generic value tree: `Set`, `Merge` (deep), `Remove` (map entry, list
  element, or field back to its serde default), `Append` (lists) (`patch.rs:12-24`); `Option`s and enum payloads are
  transparent in paths (`patch.rs:1-6`). A kind opts in with `RecordDb::register_serde::<T>(name)` (`lib.rs:154`).
  Conflicts are field-level: disjoint field patches from two mods merge and are reported as merges (mods.md "Native
  record files", TES3Merge/bashed-patch behaviour built in).
- **Load order and mods exist.** `resolve_load_order` + `load_profile` (`sf_mods/src/order.rs:37`, `load.rs:179`)
  mount the VFS and apply each mod's record files in order; `ModReport` lists record errors with file and line
  (mods.md "Validation and conflict reports").
- **Hot reload exists for record files.** Dev builds watch every directory layer; a changed record file re-runs the
  record step into `LiveRecords` and sends `RecordsChanged { files }` (`mw_boot_bevy/src/hot_reload.rs:1-45`);
  consumers opt in, placed objects keep their data until their cell reloads (mods.md "Hot reload", routing table).
- **Precedents in the workspace.** Groundcover (`mw_world/src/groundcover.rs:19`) and the seat rules
  (`sf_action/src/lib.rs:92`) are RON compiled in with `include_str!`: data-shaped but neither moddable nor reloaded.
  Workstation jobs are already specced as "TOML record files loaded through `sf_records` / `sf_mods`, hot-reloaded in
  dev" (interaction.md "Workstation (IN42)"), so IN48's loader is the one IN42 needs.

## 2. Bevy 0.20 native (R)

- `AssetLoader` (`bevy_asset-0.20.0/src/loader.rs:32-52`): typed loader per extension, async `load` from a `Reader`;
  hot reload needs the `file_watcher` feature (`bevy_asset-0.20.0/src/lib.rs:57-63`). Fits single files loaded by
  handle; it has no notion of several mods patching one record in load order, field-level conflicts or a merge report.
- BSN (`bevy_scene-0.20.0/src/lib.rs:1-30`) does composition and field-level overrides of *entity scenes*, but "the
  `.bsn` file format is not yet released" (`lib.rs:362`): only the `bsn!` macro exists in 0.20, so it cannot be a mod
  file format yet. Defs are not entities either (one def serves many placements).
- Our VFS already serves Bevy's asset server and swaps snapshots on change (`hot_reload.rs`), so assets that *are*
  Bevy assets (clips, meshes a def names) reload through Bevy; the def data itself is records.

## 3. Industry

- **UE5 Smart Objects (U).** A Smart Object Definition is a data asset holding the immutable data many instances share;
  the component on an actor points to it. It lists slots; a slot may carry its own behaviour definitions, else the
  definition's defaults apply, slot-level first. Filtering is by gameplay tags: user-required tags, activity tags,
  an object tag filter (a tag query), and a policy for merging slot tags with the object's. Agents find objects by user
  tags, activity tags and behaviour class in an area. Sources: [Smart Objects overview](https://dev.epicgames.com/documentation/en-us/unreal-engine/smart-objects-in-unreal-engine---overview),
  [`USmartObjectDefinition` API](https://dev.epicgames.com/documentation/unreal-engine/API/Plugins/SmartObjectsModule/USmartObjectDefinition),
  [`SmartObjectSlotDefinition` (Python API 5.1)](https://docs.unrealengine.com/5.1/en-US/PythonAPI/class/SmartObjectSlotDefinition.html).
  *Maps to us:* definition asset = `InteractableDef` as a record; slot behaviour = `SlotKind` (code); user tags =
  `SlotDef::users` (`TagFilter`); activity tags = verbs; object tag filter = `VerbDef::requires`.
- **Bethesda Creation Kit (U).** A furniture (FURN) record carries marker entries: each has a marker keyword (only
  actors with that keyword may use it), allowed entry directions, and an interaction point position; animations are
  picked by `AnimFurn*` keywords on the record. Sources: [UESP CK Furniture](https://ck.uesp.net/wiki/Furniture),
  [UESP FURN format](https://en.uesp.net/wiki/Skyrim_Mod:Mod_File_Format/FURN), [Nexus thread on entry points](https://forums.nexusmods.com/topic/10242203-remaking-the-furniture-entry-points).
  *Maps to us:* marker = `SlotDef` (`local` frame, `entrances`, `users`), `AnimFurn` keyword = `clips: ClipFamily`.
  The data lives on the base record, so a mod edits the base record: matching by base record id.
- **OpenMW (U).** The Lua `Activation` interface adds handlers per object (`addHandlerForObject`) or per record type
  (`addHandlerForType`, a type from `openmw.types`); a handler returning false skips the rest, type handlers included,
  so per-object beats per-type. Sources: [Interface Activation](https://openmw.readthedocs.io/en/master/reference/lua-scripting/interface_activation.html),
  [`activationhandlers.lua` 0.49](https://sources.debian.org/src/openmw/0.49.0-1/files/data/scripts/omw/activationhandlers.lua).
  *Maps to us:* two matching keys, exact object (we: base record id) over record type (we: record class), the specific
  one first. Behaviour by script is our `SlotKind` code + MWScript, out of IN48.
- **The Sims (U).** Objects advertise which needs (motives) using them satisfies; Sims pick by score; the object holds
  the intelligence, the Sim is a simple chooser. Sources: [Forbus & Wright, "Programming Objects in The Sims"](https://qrg.northwestern.edu/papers/Files/Programming_Objects_in_The_Sims.pdf),
  [Forbus lecture notes](https://users.cs.northwestern.edu/~forbus/c95-gd/lectures/The_Sims_Under_the_Hood_files/outline.htm).
  *Maps to us:* `InteractableDef::adverts` (need tag, value) is already this shape; data files make adverts tunable per
  object without code, the AI lane reads them.
- **Mod patching (U).** Bethesda's "rule of one": when several plugins hold one record, the last loaded wins whole
  ([LOOT: Introduction to load orders](https://loot.github.io/docs/help/Introduction-To-Load-Orders),
  [LOOT sorting](https://loot.readthedocs.io/en/latest/app/sorting.html)); tools merge after the fact: the Bashed
  Patch merges selected plugins' changes in load order, later mods winning per change ([UESP Oblivion load order
  management](https://en.uesp.net/wiki/Oblivion_Mod:Load_Order_Management)). Our `sf_records` patches are field-level
  from the start (section 1), which is what those tools reconstruct.
- Not found with a source this pass (dropped, not claimed): Cyberpunk 2077 / RDR2 interaction data formats; Skyrim's
  keyword distributor mods (searched, no usable result).

## 4. Decision table (recommendations for IN48-S)

| Question | Recommended | Why / source |
|---|---|---|
| Format | `sf_records` native record files (RON; TOML for simple ones), one serde kind `sf.interact.def`, plus a binding kind (below) | Already built: define/patch/delete, line+column errors, load order, field-level conflicts, hot reload (section 1). Bevy `AssetLoader` has no multi-mod patching; `.bsn` files are not released in 0.20 (section 2). |
| File-facing shape | A data form with names (`verb: "sit"`, tags as strings, `clips: "seat.chair"`), converted to `InteractableDef` at index time with `TagId::of` | `TagId` serialises as its hash (`def.rs:28`): unreadable and unpatchable by name. Keep the runtime type as is. |
| Matching an object | Bindings from a matcher to a def id, most specific wins: exact base record id > model path > record id prefix > record class; ties: later in load order | OpenMW: per object beats per type; CK: data on the base record; our classifiers already match by id prefix and token (`breakable.rs` `class_of`, `furniture::classify(id, model)`). |
| Precedence | Code default (generated or built) < the game pack's data files < mod files in load order | Owner's goal; mirrors VFS "last mounted wins" and record load order. |
| Overriding a generated def | Patches of `sf.interact.def` keyed by the base record apply on top of the code/bake def at index time with the same field-path ops (`sf_records::patch::apply_ops`, `patch.rs:283`; not re-exported at the crate root today) | Bake defs are products, not records: records load before the bake (mods.md "Pipeline" steps 4-5), so a plain record patch would find no record. Spec must pick: export `apply_ops`, or put bake defs into the db as a builtin source after the bake. |
| Patch ops | `set`, `merge`, `remove`, `append` by field path: add a verb (`append verbs`), drop one (`remove verbs.2`, or by verb name: needs a keyed form, see next), move a slot (`set slots.0.local`) | `patch.rs:12-24`. |
| Lists by index | Verbs and slots addressed by name in the file form (verbs as a map keyed by verb name; slots by an optional `name`) | Index paths break when an earlier mod inserts; maps merge disjointly (`Merge` is a deep map merge). |
| Validation | Unknown verb (not in the verb registry), unknown tag, unknown `SlotKind`, unknown clip family -> a `ModReport` record warning with file:line, the def or binding skipped; never a panic | mods.md "Validation" table already has the Records row; `FileError` carries line/column (`file.rs:37`). |
| New behaviour | A `SlotKind` the code doesn't know is an error (skipped), not a plug-in point | Owner scope: new behaviours stay code. |
| Reload | On `RecordsChanged` naming an interaction file: re-resolve bindings, re-index live placements' defs (a placement mid-use keeps its claim until release) | Matches the mods.md routing ("consumers that opt in rebuild"); the furniture index already re-indexes on activation. |
| Saves | Saves reference placements and verbs, never a def's content; a def removed by a mod change degrades (no verb offered, claim dropped) | Spec rule; defs are not in saves today (`InteractionDefs` is rebuilt from hooks). |
| Net | Host and client must resolve the same defs: include the record files in the profile fingerprint the bake already computes | mods.md "Pipeline" step 5 fingerprint. |
| AI adverts | `adverts` stay a field of the def (need tag, value); the AI lane reads them, the format names the fields only | The Sims (U); `def.rs:86`. |

## 5. Open points for the spec (not owner questions)

- Where the binding resolves: in the game adapter's hooks (`mw_interaction_bevy`) before `InteractionDefs::insert`, or a
  framework resolver the hooks call. The framework must not name Morrowind's record classes: the matcher's "class" is
  an opaque tag the adapter supplies.
- Census furniture defs are measured per model: a mod that replaces a mesh re-bakes (bake plan parameters), a data patch
  on top stays valid only if it patches fields, not slot indices: another reason for named slots.
