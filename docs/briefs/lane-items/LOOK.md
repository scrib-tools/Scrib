# Next after row 5, needed by row 6: things made in play are seen on the body and in the hand

Slice B (e1ca59700) made the fight's records follow. A made weapon still never reaches `state.held` under its id, because its record's
own `id` is empty, so in the game it does not fight yet either. Plan from reading, untested:

1. `mw_actors` `held.rs`: `Loadout` gets `weapon_id` / `left_id` from the item looked up; used by `held_items` (~333-353) and `held_ids` in
   `body.rs` (~62). `source.rs` `order_worn` (~517) uses the id passed in, not `item.id()`.
2. `MwActors::with_records(&self, db)`: parts, wearables, skins, probe and held_models behind `Arc`; keep the start's db; a small `made` map of
   wearables for ARMO / CLOT whose record is not `ptr::eq` to the start's, looked at first. Built from the start's each time, so nothing stale stays.
3. `MwCharacters::with_records`: manifest, animation and cloth behind `Arc`.
4. `sf_character_bevy`: `Characters::set_content`, the `Shared` caches as `Arc` fields so that they survive.
5. `mw_actors_bevy` `set_records(world, db)`: swap `HeldRules` and `Characters`, then `set_changed` on the characters whose ids name another
   record now. Call it from `created::show`.

Then one test of the whole chain: made, in the bag, equipped, `state.held`, `Wielded`, attack stats.
