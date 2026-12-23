> **Status, 2026-12-23** (plan, read only at the merge of `main` 7b09edd9e; the plan itself: nothing compiled or run; S1 to S5 are built; the spec `superfargoth/docs/specs/combat-delivery.md` wins). Decided by the agents, owner to confirm.

# Plan: what a fighter carries, alive and dead (review of 06f6db2ab, points 1 to 4)
`P` = bevyrrowind/crates/mw_player_bevy/src, `R` = .../mw_rpg_bevy/src, `A` = .../mw_actors/src, `AB` = .../mw_actors_bevy/src, `W` = .../mw_walkers_bevy/src, `SF` = superfargoth/crates/sf_character_bevy/src.

## Causes, confirmed by reading
1. **A creature's corpse keeps what was taken**: `dress_bodies` (R/body_loot.rs:210) writes `EquippedHeld` for `NPC_` only. Lifting that gate is not enough: `carry_lights_when_dark` (AB/held.rs:246) calls
   `held_equipped` (A/source.rs:404), which knows `Npc` only, so `state.held` becomes `None` and the record's weapon returns. Holds for shields too, on any flagged `CREA` corpse.
2. **A corpse's weapon is gone after a reload** (live today): a weapon has `sheathed: None`, so it is hidden unless `Drawn`; `DeathFact` (SF/death.rs:45) saves only when it died, `mark_died_before` (:244) restores that and the pose.
3. **An archer that died with a sword**: `as_authored` and `seed_body` (R/body_loot.rs) both use the record's bow. `EquippedHeld` is not saved.
4. **Ammunition half booked**: the count lives in `Quiver` (P/fighter_arms.rs:50), filled from the record per spawned body (`roll_packs` :203), not saved; `loose` (R/shot.rs) lowers only that. The store is
   `RpgState::inventories[ActorKey(placement)]`, saved; `body_store` seeds it at the first search. Barter reads the same map but seeds it differently (`seed_store`, R/dialogue/services.rs:247: no levelled lists, no
   weapon equipped, restock marks): whoever comes first wins.

## Slices, one commit each
- **S1 (2), built 2026-12-23**: a one-byte state blob `death_readiness` beside the fact (as `DeathPose`), written only for Drawn; `mark_died_before` also inserts `CharacterReadiness(Drawn)`; `remember_deaths` (W/deaths.rs) records it when
  `record_death` returns true. Test W/deaths_tests.rs `one_who_died_with_a_weapon_out_has_it_out_when_spawned_again`; one assertion in the deaths round trip of mw_saves_bevy.
- **S2 (1), built 2026-12-23**: `held_equipped(kind, ..)`: `CREA` through `held::equipped`, `LEVC` through `leveled_pick`; drop the gate in `dress_bodies`. Tests `a_creature_given_nothing_to_hold_holds_nothing`,
  `a_creatures_weapon_leaves_its_hand_when_taken` ("zorp" with "flat_stick").
- **S3 (needed by S4, S5), built 2026-12-23** (the flag is the count's sign, as in the record): one seeder. `npc_store` seeds through `seed_body`, `seed_store` goes; `body_inventory` carries a restock flag per stack, stripped as a stack enters the player's pack. Visible: merchants offer
  rolled levelled goods. Test `a_store_is_the_same_whoever_opens_it_first`; the merchant tests stay green.
- **S4 (3), built 2026-12-23**: `settle_dead` (R/body_loot.rs, after `searched_again`, before `request_loots`): `Added<Dead>`, `Without<Searched>`, `&EquippedHeld`: the store's hands become what `held::equipped` picks, and the body counts as
  wearing its store. Test `a_body_holds_what_it_died_with`.
- **S5 (4), built 2026-12-23**: the store is the truth, `Quiver.left` its cached count: `loose` takes 1 from `body_store` of a placed person; `sync_quivers` before `ready` sets `left` from the store when it exists. Bodies without a placement
  keep the plain count. OpenMW takes the piece from the actor's own store (`apps/openmw/mwrender/weaponanimation.cpp:144`, `:170`, openmw-0.48.0). Tests in R/archer_people_tests.rs: `what_it_shot_is_gone_from_its_store`,
  `spawned_again_it_has_only_what_it_had_left`.

## Risks and leftovers
- A respawned archer may show a full quiver for one tick. Only the best ammunition is counted. Every archer who shot adds a store to the save.
- `LEVC` corpses have no loot at all. A torch lit by the dark rule is in the hand but not in the store's hands.
- Not checked: which real creature records and rigs meet cause 1.
