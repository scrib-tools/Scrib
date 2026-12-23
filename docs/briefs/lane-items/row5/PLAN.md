# Row 5: soul trap, then recharge. Plan for a fresh builder

STATE: commit 1 (soul trap) is built; its section below is history. Commit 2 (recharge) is not started in the tree.
Drafts here, never compiled: `recharge.rs.txt` (all of `mw_rpg_bevy/src/recharge.rs`), `screens_hunks.diff.txt` (what
`claude/lane-screens` changes in shared files, to be copied identically). OpenMW = commit
ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f, `apps/openmw/`. Crate paths are under `bevyrrowind/crates/`.

Checked for commit 2 while building commit 1:
- Nobody buys or sells by `inv.category`, so a gem's own category changes no trade (`barter.rs` 307 asks for the MISC record).
- A `Refused` reason that is a Fluent key is localized (`sf_ui_screens/src/carry.rs` 624 `words_for`), so the fallback key of
  `gmst_text` is too. `sNotifyMessage51` goes to a toast: its fallback needs `say`, as the draft has it.
- Use on a gem would play the drink's sound (`inventory.use`): it needs a `ui.feel` row `inventory.use.soul_gem`
  (lane-screens has one for `apparatus`).
- Menu screens stack: `push` lays the window over the bag, closing it comes back. Test it with a gamepad (lane-screens'
  `alchemy_screen_tests.rs` `tap`), so that Confirm is seen not to reach the bag underneath.
- `ItemInfo::category` in `inventory_ui.rs` `item_info`; the test `every_item_category_has_its_row_and_its_tab` lists them.
- `RecordId` can be read from a record and lower-cases itself: better than `String` for `keeps`, `restored`, `failed`.
- `apply_item_use` has 13 parameters, lane-screens adds one: the door is the 15th of at most 16.
- `cast::EffectsOff` and `magic_window::Acting` are new: lane-screens' `idle_of` merges as it is (`page.defs`).
- `cargo_turn.sh` allows whole-crate tests of 3 crates an hour: run by name.

## Commit 1: soul trap

### OpenMW in words
- `mwmechanics/actors.cpp` `soulTrap` 166-230: on a creature's death (called from `killDeadActors` ~1831, only for CREA).
  Needs an active Soultrap and soul != 0. For each active Soultrap in order whose caster is an actor: smallest gem with
  no soul and `gem value * fSoulgemMult >= soul` (strictly smaller wins, so the first of equal ones). None: next caster.
  Fill ONE piece (unstack, set soul, restack), message `sSoultrapSuccess` if the caster is the player, static
  `VFX_Soul_Trap`, sound `conjuration hit`, return after the first success.
- `fSoulgemMult` default 3.0 (`apps/opencs/model/world/defaultgmsts.cpp` 1810). The spec's "U (~0.4)" is wrong: fix it.
- `mwclass/misc.cpp` `isSoulGem`: id starts with `misc_soulgem`. NPCs never have a soul.

### Files (all done by apply.py)
- `mw_effects/src/mgef.rs`: `SOULTRAP = 58` beside `SOUND` (237); `pub const SOUL_TRAP: &str = "soultrap"`; arm in
  `archetype()` -> `(Archetype::Request { kind: Tag::new(SOUL_TRAP) }, ArgKind::None)`; import `Tag`. Export in `lib.rs`.
- `mw_rpg/src/lib.rs`: `mod souls;` + exports (`register_kinds as register_soul_kinds`).
- `mw_mods/src/lib.rs` 137 and 560: register `mw.soul_gems` beside `sf_effects::page::register_kinds`.
- `mw_rpg_bevy/src/cast.rs`: `pub mod souls`, `souls::add(app)` after `strikes::add`, test mod, doc line.
- `cast/strikes.rs`: `loadout_of` becomes `pub(super)`.
- `cast/strikes_tests.rs`: `Rig` (app, body), `run/stat_op/spawn/wield/hit` `pub(super)`; `rig()` = `rig_of(|_| {})`.
- `mw_devtools_bevy/src/perf/tunables.rs` 151: CATALOG row.
- `inventory_ui.rs`: `name_soul(db, stack, info)` used by both `ItemCatalog`s (`ItemRecords` 233, `CarryCatalog` 319):
  "Gem (Pale Spirit)", as OpenMW's caption.
- Docs: `crafting-adapter.md` "As built" under "Soul capture"; `content-as-data.md` row; `rpg-and-scripting.md` ~136.
  Not in apply.py: a line in `superfargoth/THIRD_PARTY_NOTICES.md`; effects-adapter.md 211 lists Soultrap as "later".

### Seams
- Tunable `magic.souls.enabled` (bool, false, Dev, Gameplay, Live), `bind_resource` into `SoulSettings`, as `items.rs`.
- System `trap_souls`: `FixedUpdate`, `.after(EffectSystems::Out).after(StatSystems::Events)`. Reads
  `StatMessage(StatEvent::Depleted { owner, pool, .. })`, pool == `table.role(Role::Health)`, owner `StatOwner::Actor`.
- `EffectIndex::get(owner) -> Option<Entity>`, `Effects.active.sources()` (landing order) -> `ActiveSource { caster,
  effects: [ActiveEffect { effect, phase, .. }] }`, `phase.is_live()`.
- `super::is_dead(owner, Option<&StatTableRes>, Option<&StatIndex>, &Query<&Stats>)`: a revived one keeps its soul.
- `mw_actors::leveled_pick(db, id) -> Option<(&'static str, RecordId)>`: a `Character::Record` id may be a levelled list.
- `Loadout::split(stack, n)` splits n OFF, `stack` keeps the rest; `set_attr(stack, key, Option<AttrValue>) ->
  Result<StackId, _>` may merge: use the id it returns. `AttrValue::Id(RecordId)`.
- `crate::dialogue::gmst_text(db, "sSoultrapSuccess", fallback)`, `Toasts::push`.

### Decisions (mark "decided by the agents, owner to confirm")
- Who is trapped is read from active effects; the Request message itself is not handled. Its End needs no answer.
- `GRACE_TICKS = 4`, a const with a reason: a strike's effects land 1-2 ticks after the killing blow.
- One soul per death, to the caster whose trap landed first and who has a gem (OpenMW, deterministic, co-op ready).
  Non-player casters only if they have a store in `rpg.state.inventories`.
- No fitting gem: only OpenMW's silence. A player hint would be one more toast in the `None` arm, if wanted.
- Gems are records (`mw.soul_gems`, `prefix`), because CONTRIBUTING forbids testing a content name in Rust.

### Tests (drafted): three in souls_tests.rs
1. trapped first / by the killing blow fills one of three middle gems, once, name shown, bag round-trips postcard, a second
   strike and a respawned entity give nothing. The respawn there is a FRESH spirit; strengthen it: restore a depleted sheet
   (spawn from a saved overlay blob, `STATS`/`EFFECTS_BLOB`) with a live trap, and see that nothing is filled.
2. too small / switched off then on / trap ran out (1 s) / trap cast on a corpse: nothing.
3. shipped RON row: `Misc_SoulGem_Petty` is a gem, `misc_cup` is not; an NPC has no soul.

### Traps
- Map entries without an MGEF record are dropped: fixtures need `MagicEffect { effect_id: EffectId::SoulTrap, .. }`
  (enum spelling `SoulTrap`, key spelling `soultrap`). NO_MAGNITUDE is a hardcoded flag.
- Records are stored under lower-case ids; prefixes in lower case.
- `mw_effects` tests may assert which indices have no def: run that crate's tests by name after mapping 58.
- UNCHECKED names in the drafts: `RecordError`, `db.register::<MiscItem>()`, `spirit.data.health` type, `Toasts` text
  access outside strikes_tests, `d.define` for a kind already registered. Fix on the first `cargo check`.
- With the switch off the magic window still lists Soul Trap as built. Either report it or have the page say
  "magic-no-effect" (`magic_window.rs` `nothing()`), as item text does for switched-off kinds.

## Commit 2: recharge

### OpenMW in words
- `mwmechanics/recharge.cpp` `rechargeItem(item, gem)` 39-108: luck term = 0.1 Luck, set to 1 if < 1 or > 10; int term =
  0.2 Int clamped to 1..20; `x = (Enchant + int + luck) * fatigue term`; roll 0..99. `roll < x`: charge += `soul *
  roll / x`, capped at the full charge, sound `Enchant Success`; else `Enchant Fail`. Either way Enchant is used with
  `Enchant_Recharge` and one gem goes. Last of its stack: `sNotifyMessage51` (gem name for `%s`), and
  `Misc_SoulGem_Azura` comes back empty. Note there: charge -1 (full) + restored is their bug path; we list only not full.
- `mwworld/actionsoulgem.cpp` 21-54: refused in a fight (`sInventoryMessage5`), empty gem (`sNotifyMessage32`), unknown
  soul: nothing. Else a dialog (enchant or recharge). `mwgui/recharge.cpp`: lists rechargeable items, shows the gem's soul
  (`sCharges`), stays open; with the gem gone the player picks another.

### Files
- `mw_effects/src/enchant.rs`: `RechargeIn { enchant, intelligence, luck, fatigue_term, soul, roll: u32 }` and
  `recharged(&RechargeIn) -> Option<f32>` (`None`: failed), beside `recharge_per_second`. Port tests from
  `crafting-adapter.md` "Recharge" (Enchant 40, Int 50, Luck 50: x = 55; roll 10 gives soul*10/55; roll 55 fails).
- `mw_rpg/src/souls.rs`: `SoulGems` gets `#[serde(default)] keeps: Vec<String>` (ids that come back empty);
  `soul_gems.ron` lists `misc_soulgem_azura`. `empty_gem(db, bag, stack)`: `Loadout::take(stack, 1)`, or for a kept one
  split and `set_attr(.., None)`.
- NEW `mw_rpg_bevy/src/recharge.rs` (+ `recharge_tests.rs`): messages `RechargeOpen { player, gem }`,
  `RechargeRequest { player, gem, item }`, event; the window (screen id `recharge`).
- `item_use.rs` `apply_item_use`: before the `Alchemy` else-branch (~278), if the switch is on and
  `mw_rpg::gem_capacity(db, &item).is_some()`: a door param (pattern: `AlchemyDoor` on origin/claude/lane-screens,
  `alchemy.rs`; combat test = `AiHostilities::hostile(actor, PerceptTarget::Player(HOST_KEY))` over living `AiActor`s).
  Answer `InventoryOutcome::Used` or `Refused(text)`. Import and insert on lines lane-screens does not touch.
- `base/records/inventory.ron`: gems need a Use verb. Give them their own `inv.category` (`soul_gem`), set in
  `name_soul` or `item_info`, listed in the tab that has `misc`. lane-screens adds `VerbRow::needs: Option<String>`,
  `InventoryData::offer`, `offer_switched`, `CarryRecords::offered`: copy those hunks IDENTICALLY (identical hunks merge
  clean), then `needs: Some("magic.souls.enabled")`.
- `base/ui/screens.ron`: `ui.screen` row `recharge` like `magic` (layer Menu, pause WhileOpen, `Template("magic")`).
  lane-screens adds a row there too: a one-line conflict. It also makes `magic_window::say` / `number` `pub(crate)` and
  adds `add_screens`: copy those hunks as they are.

### Window (pattern: magic_window.rs `open` / `pick` / `refresh`, all in `Update`, since the world is paused)
- `open.before(ScreenSystems::Spawn)`; `pick.after(ScreenSystems::Input)`; `refresh.after(pick).before(ScreenSystems::Sync)`.
- Model `SheetScreenModel { heading, about, columns: Vec<Vec<SheetSectionView { title, rows }>> }`, written only when it
  differs. Row = `SheetRow { name, value: "12 / 50", key: stack id, detail, .. }`; click = `SheetRowChosen { screen, key }`.
- Rows: every bag stack with `magic_of(db, table, item)` and `charge_of(magic, attrs)` = `Some(left)` with
  `left < max_charge`. `Page::charge` and `Page::item(magic, attrs, acts)` give the words. Read the bag each frame: live.
- Gem gone after a use: go on with another piece of the same gem and soul, else close the window (decision).
- Opening from the bag: the bag is on layer Menu, so `open`'s "no menu" check must allow it or close the bag. See how
  lane-screens' `alchemy_screen.rs` does it.
- `RechargeRequest` host side: check both stacks again, roll `sf_effects::roll(RollSeed, 0, 0)` * 100. The tick stands still
  while paused, so mix a counter of tries into the seed (as `AlchemySession::tries`); own salt bit, 1<<28 is free
  (used: 29, 30, 31, 61, 62).
- Charge: `items::set_charge(loadout, stack, charge, max)` (private, make `pub(crate)`); split a stack first as
  `spend_charge` does; call `readied.item_moved(stack, now)` with the returned id.
- Skill: `StatOp::UseSkill { skill: table.find("enchant"), use_kind: 0, scale: 1.0 }` via `StatCommand` (0 =
  `Enchant_Recharge`; 1 and 3 exist in items.rs / strikes.rs). Trains on failure too.
- Attributes: as `item_use.rs` `eater_chance` (`MwStats` idx, `idx.fatigue_term`).

### Fluent keys (`base/l10n/en/bevyrrowind.ftl`)
`recharge-title`, `recharge-about` (gem, soul, size), `recharge-none`, `recharge-done` (item, points), `recharge-failed`,
`inventory-verb-soul-gem`. GMST texts: `sNotifyMessage32`, `sNotifyMessage51`, `sInventoryMessage5`.

### Tests (fixtures: `items_tests::{define_items, add_bag, switch, RING, MAX}`, `magic_window::tests::with_a_bag_of`)
Formula exact; Use on a filled gem opens with only the not-full items; empty gem, in a fight, switched off: refused, no
window; choosing restores by the seeded roll, spends one gem, trains Enchant (also on failure); a kept gem comes back
empty; a second use refills on another roll; a charge changed underneath and the last gem show at once.

## Ruled out
- Handling `EffectRequestMessage` for the trap (needs own state; active effects already hold it).
- `Added<Dead>` (fires for streamed-in corpses). `Depleted` is not sent by a restored sheet (inferred, not tested).
- A new `mw_crafting` crate: lane-screens creates it. A test on the name "Azura" in Rust.

## Left / for bugs.md
- A filled gem's price (OpenMW: value x soul; `mw_rpg/src/barter.rs` not looked at). Trap particles and sound.
