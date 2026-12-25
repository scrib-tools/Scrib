# Making things (`sf_crafting`) and records made in play

<!-- agent-summary -->
> **Agent summary.** One general way of making (owner, 2026-12-24: yes to the crafting sheet, "the Zelda example is probably
> a good direction"). The player throws things together, picks no recipe, and something always comes out. The result follows
> from what each thing is (traits with strengths, in text files), a few rules (powers) and special combinations (outcomes
> that name their items). Food, potions, arrows, coatings and bombs are the same code with other files. A notebook writes
> down what worked. A game with rules of its own (Morrowind's potions) stages by the same `Way` and keeps its formulas.
> Built: the core, `sf_crafting`; Morrowind's potions are staged by it; the screen for any way, with the notebook's pages (CR3); a host of the mixing in `sf_sample`, its notebook in the save (CR4); tasting and pages to find (CR5). A pot one throws things into without the window, with what lies near it (CR6). Not built: using what was made, the fire under a pot. Read next: "How a mix is worked out", "Build plan".

Replaces the spec of 2026-11-10 ([archive](archive/crafting-sessions-2026-11-10.md)), of which only "Created records" was
built. Enchanting, spellmaking and soul gems are no longer here: [magic.md](magic.md).

## What the owner decided (2026-12-24)

1. Mix freely, with a notebook that writes down what worked; recipes found are pages filled in.
2. You learn what a thing does by tasting and mixing.
3. Low skill gives a weaker result, never a lost one.
4. Anywhere with the tool; a good table makes it better.
5. Not only potions: from the start food, potions, arrows, and coatings or bombs. No code per kind, and no long hidden list as
   the only source. A thing in the hand or in the world can be an ingredient and making can happen in the world; the window comes first.

Morrowind keeps its own answers to 2 and 3 (skill reveals, a roll can fail) as data and an adapter: same results as today.

## Industry comparison

Sources opened 2026-12-24. The two calculators were read for behaviour; no code, table or number was taken.

| Game | How a result is worked out | Us |
|---|---|---|
| Breath of the Wild ([savage13/cooking](https://github.com/savage13/cooking) `282833318`, a simulator) | a dish is found by the ingredients' items and tags; the effect and its strength come from the ingredients, not from the dish; a failed mix is "dubious food" that still heals a little | **match** |
| Tears of the Kingdom ([Echocolat/TOTK-Cooking-Calculator](https://github.com/Echocolat/TOTK-Cooking-Calculator) `b89bc5004`, `totk_cook_logic.py`) | an ordered list of dishes, each "this and that", every part one or more items or tags; strengths of one effect are added, times a rate, up to a maximum; every ingredient adds time; spices add on top; two different effects leave the dish with none, and spoil an elixir | **match**, but opposites *weaken* each other here instead of wiping both out, and only powers that name the same clash |
| Tears of the Kingdom, arrows ([jomago04/zelda-tools](https://github.com/jomago04/zelda-tools) `168d0de15`, `fuse.py`) | a separate system: a material multiplies the arrow's damage and its effect tags come on top | **differ**: arrows are made by the same mixing as food; fixing one to an arrow while aiming can use the same records later |
| Skyrim, Elden Ring, Kingdom Come 2 | see the sheet, `docs/reviews/sheet-crafting-2026-12-24.html` on `claude/lane-screens` | a notebook as Skyrim's reveal; pages as Elden Ring's books; no handwork |

## Reuse

Bevy has nothing for it. No crate was searched for in this pass; the 2026-11-10 pass found none that fits. Ours: `sf_records` (files,
patches), `sf_effects::Tag` (dotted names), `sf_rpg` (`Inventory`, `StackId`, `Attrs`), `sf_save_bevy` (`RecordOverlay`).

## Record formats

`superfargoth/crates/sf_crafting/src/data.rs`. A mod defines and patches them like any record; a wrong one is left out and named.

| Kind | Says | Fields |
|---|---|---|
| `sf.craft.traits` | what a thing is; the id is the item's | `{"food": 1, "temper.warm": 3}`: tag to strength, over 0 |
| `sf.craft.way` | where things are thrown together | `label`, `places`, `least`, `twins` (the same thing twice), `accepts`, `quality` (no skill, master), `otherwise`, `taste` (the word for trying a piece there) |
| `sf.craft.outcome` | what can come out | `ways`, `order`, `needs`, `total`, `without`, `item`, `is`, `amount`, `more` |
| `sf.craft.power` | what a made thing can do | `label`, `on`, `from`, `combine`, `base`, `boost`, `clash`, `fixed`, `step`, `most` |
| `sf.craft.page` | a page to find | `way`, `items` |

One more kind of making is a file; one more thing, dish, power or page is one more record (test `a_fifth_kind_is_a_file`).

## How a mix is worked out

`Making::mix(way, items, maker)` is pure and the order of the items does not count.

1. **The outcome.** One fits when its `needs` are all answered (each thing answers one need; a real matching, so a thing that
   could answer two goes where it is wanted), the `total` strengths are reached and nothing of `without` is in. The
   highest `order` wins, then the one that names more items, then the one that asks for more things, then the first by id. None fits: the way's
   `otherwise`, which must ask for nothing. An outcome some way names as `otherwise` never comes out by itself, in any way.
2. **The powers** the outcome can have (`on` against its `is`). Strength: the things' `from` traits together (`Sum`, `Mean`, `Most`), plus
   `base`, times `1 + boost`. Nothing feeds it: it is not there.
3. **Clashes.** Of powers with the same `clash` the strongest stays, less all the others; equal ones leave nothing.
4. **The maker.** Times `quality` between no skill and master, times the table's factor, unless `fixed`. Never a lost result.
5. At most `most`, rounded to `step`, so like results are alike and stack. A strength that rounds to 0 is no power.

What a power means is the game's: it maps the power's id to an effect of `sf_effects`, a hit's damage or a blast.

## The session

`Staged`: places that name stacks, and a count. Staging moves nothing. `add` refuses (`Full`, `Twin`, `Unfit`, `Gone`), `settle` follows
the stacks after any change, `costs` says what to take. It knows no rules, so a game with its own stages by the same `Way` (one
without `otherwise`). The game's host takes requests, answers with events, and moves the items (net rules 2 and 5).

There is no rules trait, and the second user showed that none is needed: Morrowind's potions share the `Way` and the `Staged` session, and
call their own formulas in between (`mw_rpg_bevy::alchemy`, `Brew` holds a `Staged`).

## In the world

`Pot` holds what was thrown in, one piece each, until it is made; the pieces leave the bag at once, so the game saves it. It asks the
same `Way`, `mix` and `Notebook` as the window, always makes one of all that is in, and refuses without loss. In the sample the use key
does what fits: something in the hand that the table takes goes in; else what lies near goes in; else what is in is mixed, into the
bag; else the window opens. Which verb a table offers is its record's, by the state tags `pot.takes`, `pot.near` and `pot.filled`.
(Decided by the agents, owner to confirm. No game site could be opened for a comparison.) What is in cannot be taken out again;
mixing always gives something.

Mixing never takes lying things by surprise: they go in with a press of their own (`gather`), all that fit, the nearest first, and only
the next press mixes. What does not fit, finds no more room, or has powers of its own (they would be lost) stays where it lies. How near is near is the table's `near`, meters from
the foot of its middle; left out, nothing lying goes in. `Pot::gather` takes things in the order given and says which went in; distance and
the world are the game's. Walls are not looked at. (Decided by the agents, owner to confirm.)

## The notebook

`Notebook`, one per player, plain serde data. A taste tells the strongest trait not yet known and costs the piece. A mix writes its page and
tells the traits that had a part. A page found stands there untried and teaches no traits; the item it is read from is the game's
(in the sample a field `page` on the item: chosen in the list of what one has, it is taken in the hand and read, never used up). `expect` says what can be told
beforehand: everything on a page, else only the powers fed by a trait the player knows.
(One trait per taste: decided by the agents, owner to confirm.)

A taste is carried out by `Staged::taste`, all or nothing: it takes one piece, tells the trait, and the places follow (`settle`). With nothing
more to learn it is refused (`Refusal::Known`) and no piece is lost. The screen has a button for it under the shown item that still has something
to tell; an item one knows, and a host that offers none, shows no button.

What may be tried is data, not a list of items: the way's `taste` names the word for it, and everything that goes into that way can be tried
there. So the pot, which takes no barb, never offers to taste one; at the bench one "tries out" a barb or a powder. A way without `taste` (as
Morrowind's) tries nothing. Trying asks no question first and has no effect on the taster. (Decided by the agents, owner to confirm.)

## What a made thing is

- **In a game whose items are plain records:** the outcome's item, with the powers as the stack's `Attrs` (power id to strength). Like ones stack
  and the inventory's save carries them.
- **In a game whose items need a record each** (Morrowind's potions): a record made in play, below.

## Created records (the real framework work)

**As built (2026-12-22, CR2 in its smallest form; decided by the agents, owner to confirm).** Items 2, 4 and 6 below
stand, without `sf_crafting`:

- `sf_records::RecordDb::over(base)`: a layer over the shared `Arc<RecordDb>`. It reads through, keeps its own writes, and
  the base never changes. Not a copy (the content is large), not a lock (`get` returns a plain reference), not
  append-only (another save must drop this game's records). Replaced whole, so nothing stays behind.
- Game side `bevyrrowind/crates/mw_rpg_bevy/src/created.rs`: `CreatedRecords` (the content and the save's
  `RecordOverlay`), `get_or_create(world, kind, stem, &value)`, `publish`, `replace` (load, new game). A record's own `id`
  field is stored empty. Value equality over the overlay is the dedup (`RecordOverlay::find`), a plain search: no
  fingerprint index until a measurement asks for one. A value that does not read back as itself is refused.
- `publish` reaches the bag, the trade, use, drop, pickup and the focus prompt. A created potion needs no `SourceDef`:
  drinking maps the record on use.
- A created spell is an effect source from the call that makes or loads it (2026-12-23): `publish` and `get_or_create`
  rebuild the source table, before the characters load.
- Waiting: `Derived` drafts (enchanted items), hosts that keep the content's own `Arc` (the crime host values a stolen created item at 0), clean-up of unused records.

Decided by the agents, owner to confirm: created records are shared by the world (equal results are one record and stack);
several at once is on, up to what the things allow; unused ones are kept until a measurement shows that they cost something.

The full design:

Existing, built: `sf_save_bevy::sections::records::RecordOverlay` (`create(kind, stem, &T) -> save:<stem>.<n>`,
`patch`, `apply`), saved as section `sf/records`, applied after all mods as one more source; skipped entries are
reported and kept. Missing, in this spec:

1. **A Bevy-free front.** `sf_crafting::Created` wraps `{ overlay: RecordOverlay, index: FingerprintIndex }`
   behind `get_or_create(&mut self, db: &mut RecordDb, source: SourceId, draft: &CreatedDraft) -> Result<RecordId>`.
   (The overlay type stays where it is; `sf_crafting` takes it as a trait `CreatedStore` implemented by the
   game crate, so `sf_crafting` does not depend on `sf_save_bevy`. If `RecordOverlay` moves into `sf_records`
   later, the trait goes away.)
2. **Get-or-create dedup** (OpenMW `Alchemy::getRecord`, `Enchanting::getRecord`: reuse an existing *dynamic*
   record with identical stats, never a content record, so brewing cannot mint quest items). Ours: the index
   maps `blake3(kind, canonical value)` to the first created id; built on load by fingerprinting the overlay's
   crafting-kind records (`RecordDb::fingerprint`), so it is not saved. Two identical potions stack because they
   share an id; "same name, different effects" does not collide.
3. **Derived items.** An enchanted item is the base item record with changes (`mwclass/weapon.cpp` 256-269:
   copy, new name, enchant id, flags). `CreatedDraft::Derived { kind, base: RecordId, ops: Vec<PatchOp>, stem }`
   resolves `base` from the db (`value_of`), applies `ops` with `sf_records::patch::apply_ops`, and creates the
   result. Field-path ops survive struct changes (save.md); a missing base at load skips and reports that record,
   keeping the entry for a returning mod.
4. **Live registration.** After `define_value` the host must make the record visible to its consumers in the same
   tick: the `sf_effects` `SourceDef` table (a created potion/spell/enchantment is a `SourceDef`), the item
   defs, the spell list UI. One host function `register_created(id, kind)` calls the adapter's
   `CraftRules::map_created(kind, value) -> CreatedMapped` (source defs, item def); this is the adapter's
   existing record-to-def mapping run on one record, not a new path (effects-adapter "Records to SourceDef").
5. **No garbage collection** in v1 (OpenMW never frees dynamic records). Budget: a record is ~300 B saved; 5,000
   created records are 1.5 MB in the save. A later `sf/records` compaction can drop created records referenced by
   no inventory, spell book or placement.
6. **Ids.** `save:<stem>.<n>` from `RecordOverlay::next_id`; `stem` is the kind ("potion", "spell", "ench",
   "item"). Ids are stable (net rule 7) and cross the wire as `RecordId`; co-op clients receive created records
   as `CreatedRecordEvent` (below) before any item that references them.

## Performance

A mix is arithmetic over at most a handful of things and is worked out when a place changes, never per frame. Not measured.

## Build plan

| Row | Deliverable | State |
|---|---|---|
| CR1 | `sf_crafting`: records, mix, session, notebook | built 2026-12-24, 10 tests |
| CR2 | Morrowind's potions on it: `mw.alchemy` a `Way` record (4 places, 2 at least, no twins, no `otherwise`), `mw_rpg_bevy::alchemy` stages with `Staged`; its formulas, roll and tests unchanged; the old staging deleted | built 2026-12-24 |
| CR3 | The view for any way: `sf_ui_screens::craft_screen` has no rules already; it has the notebook's pages under the items (a page asks to be staged) and no name row where a way needs none; "?" for what cannot be told is the app's text | built 2026-12-24, no host shows pages yet |
| CR4 | `sf_sample/src/making.rs`: tables as records, the screen, made-up food, potions, arrows and bombs by files; the notebook in the save (version 4); one more kind by a mod's files alone (test `a_fifth_kind_is_files_alone`). For every game: `Staged::fill` (a page), `Staged::make` (carry out, all or nothing) | built 2026-12-24, not seen |
| CR5a | Tasting: `Staged::taste`, a button beside each item on the screen, the way's `taste` (test `a_taste_costs_a_piece_and_tells_what_the_thing_is`) | built 2026-12-24, not seen |
| CR5b | Pages as items: `page` on `sample.item`, read when taken in the hand; one lies in the level `making` (test `a_page_found_is_read_once_and_stays_in_the_notebook`: a mod's pages, one lying and one in a chest, are files alone) | built 2026-12-24, not seen |
| CR6a | In the world: what is in the hand is thrown in and mixed without the window, `sf_crafting::Pot`, `sf_sample/src/pot.rs` (test `what_is_in_the_hand_is_thrown_in_and_made_without_the_window`) | built 2026-12-24, not seen |
| CR6b | Things lying near a table go in too, with one press: `Pot::gather`, `near` of a table (test `what_lies_near_the_pot_goes_in_with_one_press`); a made thing with powers stays | built 2026-12-24, not seen |
| CR6c | The fire under a pot, once fires of `claude/after-particles` are in | open |

Everything visible is off in the game until the owner has seen it.
