# Stations: one object people work at and the player uses

Status 2026-12-25: researched and designed, **no code yet**. Row IN42 of [interaction.md](interaction.md) ("Workstation"). Parents:
[interaction-activities.md](interaction-activities.md) (what people do as records), [interaction-outcomes.md](interaction-outcomes.md) (`opens`).

## Today (code read 2026-12-25)

- **Work:** `work.hammer` (`bevyrrowind/base/records/activities.ron`) lets a smith take a repair hammer that lies within 10 m and strike with it
  where it lay, in the air: it names no anvil. The place `smithy` offers it to the class smith, in the group `stand_in_work`, which is off
  (`places.ron`): no clip has been passed yet.
- **A place at an object:** an activity's `slot` role is found by tags, whatever the slot's kind, and claimed; a `prop` role may be looked for
  `near` it (`sf_people_bevy/src/activity.rs`:624-645). A `landmark` is never claimed, and only lit lights are found as one (`errand.rs`:281).
- **`SlotKind::Workstation`** is parsed (`sf_interaction/src/data.rs`:595) and queues by default; nothing reads its `jobs` or `player_verb`.
- **The player:** an outcome's `opens` opens a screen by name. `rest` and `alchemy` have one; `touch/brewing_table` in `level-touch-lab` shows it.
  Repair has no name: its session wants a tool's stack from the bag (`mw_rpg_bevy/src/self_repair.rs`, `RepairOpen`).

## Industry comparison

Opened 2026-12-25, code on the current main branches (not pinned):

| Source | How it does it | Ours |
|---|---|---|
| Veloren, [sprite/mod.rs](https://gitlab.com/veloren/veloren/-/raw/master/common/src/terrain/sprite/mod.rs), [interactable.rs](https://gitlab.com/veloren/veloren/-/raw/master/voxygen/src/session/interactable.rs), [inventory_manip.rs](https://gitlab.com/veloren/veloren/-/raw/master/server/src/events/inventory_manip.rs) | Forge, anvil and repair bench are kinds of object; using one opens its tab of the crafting window; the server checks distance and kind again | The same: the object's record names the screen, the host checks again |
| MineColonies, [AbstractEntityAICrafting.java](https://raw.githubusercontent.com/ldtteam/minecolonies/version/main/src/main/java/com/minecolonies/core/entity/ai/workers/crafting/AbstractEntityAICrafting.java) (`craft`, `hitBlockWithToolInHand`) | A worker walks to its work place, takes the recipe's tool in the hand, strikes the block with particles and a sound; the goods are real and wear the tool | Walk, tool, strike, spark and sound: the same. Goods: shown only |
| OpenMW, [actionrepair.cpp](https://raw.githubusercontent.com/OpenMW/openmw/master/apps/openmw/mwworld/actionrepair.cpp), [apparatus.cpp](https://raw.githubusercontent.com/OpenMW/openmw/master/apps/openmw/mwclass/apparatus.cpp), [aiwander.cpp](https://raw.githubusercontent.com/OpenMW/openmw/master/apps/openmw/mwmechanics/aiwander.cpp) | Repair opens from the tool, for the player only, never in a fight; a mortar in the world is an item to take; people play random idles tied to no object | The same window with the same rules, also from the object |
| Luanti, [furnace.lua](https://raw.githubusercontent.com/luanti-org/minetest_game/master/mods/default/furnace.lua) | The block itself holds goods and works by a timer | Not wanted: the owner asked for no new crafting |

Not opened, their hosts are blocked here: the Creation Kit's furniture pages, Unreal's Smart Objects, the RimWorld wiki. **No source read says what
happens when the player wants a station somebody works at**; design point 4 is our own.

## Reuse check

- Bevy and crates: not searched again; [interaction-activities.md](interaction-activities.md) found nothing that fits.
- Everything but one name is built: slots, claims, queue, activities with props and clips, offers by place and class, outcomes, `opens`.

## Owner

2026-11-25, all recommendations of `docs/roadmaps/interaction.md` section 7 taken: "Do NPCs visibly work at forges, alchemy tables and cooking pots,
and does the player use the same object? Recommended: yes; the player gets its Morrowind function (alchemy, repair), no new crafting in this
lane." Jobs are data; a new one never recompiles. 2026-12-09: the towns lack props the catalogue assumes, "check the game data first".
That fixes the design, so there is no page. (The points below: decided by the agents, owner to confirm.)

## Design

1. **A station is an object with a claimed slot**, tagged for what it is (`station.anvil`), in a file. Where one stands at it is the slot's frame.
2. **Work is an activity on that slot**, not a second runner: `roles: { "at": slot(all: ["station.anvil"]), "hammer": prop(any: ["hammer"], near: "at", within_m: 3.0) }`
   with the use `strike`. `Workstation`'s own `jobs` stay unread and go when this is built: an activity is the job.
3. **The strike is seen at the object:** spark and sound at the use's contact, as records. Work makes no goods.
4. **The player uses it by an outcome** with `opens`. The slot is the worker's, the window is the player's: somebody at work does not refuse the
   player, and the player needs no slot, because the window needs no body at the anvil. Whoever works goes on.
5. **Repair gets a name** (`add_screen(app, "repair")`), as `alchemy` has: the best repair tool in the bag is taken up; without one a toast says that a
   hammer is needed. The switch `self_repair.enabled` and the refusal in a fight stay the window's own.
6. Whose station it is does not matter for using it: nothing is taken.

## Slices

| # | What | Done when |
|---|---|---|
| 1 | **Check the game data first**, on a machine with the install: which records are anvils, forges and pots, where, and does a hammer lie within 3 m | a list with counts; none within reach: the activity brings the hammer in the worker's belongings (`own`) |
| 2 | The name `repair` and a made-up anvil in `level-touch-lab` | headless, from the key to the window; refused with words without a tool, in a fight, switched off |
| 3 | The made-up anvil as a slot, the activity on it, a smith in the level | headless: one smith claims it, a second does not, the player's window opens while the first works |
| 4 | Spark and sound at the strike; the game's anvils bound by record; the owner's look at `use.strike.hammer` | the group `stand_in_work` is on for the hammer |

One question stays open since `opens` was built: does a station bring its own tools? Built as no.
