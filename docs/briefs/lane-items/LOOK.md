# Next after row 5, needed by row 6: things made in play are seen on the body and in the hand

A made weapon never reaches `state.held` under its id. Read against the code on 2026-12-23, not built. Smaller than the first plan: no
swap of `HeldRules` or `Characters`, no `Arc` fields. Their caches go by `BODY` part and model path, never by item.

Why it fails, two causes:
- The record's own `id` is empty (`created.rs` `stored`), and `held_items` (`mw_actors/src/held.rs`), `held_ids` (`body.rs`) and `order_worn`
  (`source.rs`) name the item by it.
- `MwActors.db` is the start's `Arc`; `HeldRules::graph_params` and `torch_info` (`mw_actors_bevy/src/held.rs`) read it too.

Design:
1. `mw_rpg_bevy/src/created.rs` `CreatedRecords::over`: apply a copy of the overlay whose values have their empty `id` field set to the
   record's id, so a made record is like the content's for every reader. The saved value stays empty, so equal things still stack.
   `get_or_create`'s "reads back" check compares with that filled value.
2. `MwActors`: `items: RwLock<Arc<RecordDb>>`, the start's at first, with `items()` and `set_items(&self, db)`. `held_equipped`, `order_worn`,
   `graph_params` and `torch_info` look items up there. `BODY`, `RACE`, `NPC_` stay with `db`.
3. `sf_character` `PartLookup::wearable` returns `Option<Cow<Wearable>>`: the table's, else built on demand from `items()` (`MwActors::wearable`
   is cheap). `order_worn` keeps an item that `wearable` knows. Other implementers: `RecordDb`, the tests of `sf_character_bevy`.
4. `mw_actors_bevy::held::set_records(world, db)`, called by `created::show`: `set_items`, then `set_changed` on each `EquippedHeld` (held is
   compared before it is written), and on a `Character` whose worn wearables differ between the old and the new records (a load can
   give the same `save:` id to another thing).

Then one test of the whole chain over made-up records, for a weapon, a shield and a body armour, nothing set by hand in the middle: made, in the
bag, equipped, `state.held` / `state.worn`, `Wielded`, attack stats, defence.
