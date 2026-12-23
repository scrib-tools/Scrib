# A weapon breaks a crate (C14): state on 2026-12-23, f77a4b435

**Built, on by default, headless only:** `sf_combat_bevy/src/swing_path.rs` sends `BladeSwept` for every open blade row (player, NPCs, creatures); `mw_rpg_bevy/src/prop_blows.rs` turns it into a
`Blow` (weapon record's damage, fists by `bash_fist_force`, creatures the middle of their range); `sf_interaction_bevy/src/blow.rs` casts it against the bodies, writes one `PropDamage` per blow and
object, and `BlowLanded`. A wall in front stops the blow. `sf_combat` is untouched. Nothing in a fight reads these messages, so hits on people should be as before (from the code, no test).
Clippy of the four crates and the three census and wiki checks: clean. `cargo hakari` and `cargo deny` were not run (not installed here): `sf_interaction_bevy` has a new optional `sf_controller`.

**Left, in this order**
1. A test from the attack key through `BladeSwept` to the broken object and its loot, with a person behind the crate. `swing_path.rs` has no test at all: the tests write `BladeSwept` or `Blow` by hand.
   Measure there whether a level swing passes over a low crate: the rays follow the blade and do not aim down. If so, fix it before the owner looks.
2. Arrows, without a change in `sf_combat*`: in `mw_rpg_bevy` after `CombatSystems::Delivery` and before `land` (it drops the flight from `ShotsInFlight`), a `Blow` along the flight's last way, a
   little past `ProjectileEnded.ended.at`, kind `arrow`, a token with a high bit set; it must be spent on the first object (a flag on `Blow`). Arrows fly on through light loose pots, because
   the world probe does not see them: the combat lane's `d0b4a16f9` and `11fd5f4c0` are near this.
3. The cue: `BlowLanded` has no reader, so a blow that does not break shows nothing. Place: `mw_player_bevy/src/surface_fx.rs`, by the material's tag; `wood` exists, `clay`, `glass`, `cloth` do not.
4. The lab: a crate in `touch-lab`, its texts, kit check IN-BREAK, visual-check entry. Check first that a level's object disappears when it breaks (removal goes through `ActivePlacements`).
5. What a mod writes for one more breakable: today the classes are Rust name tables in `mw_interaction/src/breakable.rs`. The order asks for data.
6. A culprit is named only for someone with an `InteractionUser`; an NPC fighter has none, so its break has no culprit.
7. A weapon does not bash a locked door or chest: only registered breakables take blows.
Then BG-156 (baskets), BG-155 (pieces keep their size), BG-139 (check main first). Then `IN-HAND-PLAN.md`.
