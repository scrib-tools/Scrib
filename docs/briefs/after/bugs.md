# Lane `bugs`: the open lines of `docs/bugs.md` (branch `claude/after-bugs`, from 25 December 2026)

Repairs only: no switch, no scene. One commit per bug, each with a test that fails on the old code.

## Done
- BG-337: people outdoors had the wrong place name, so lines meant for one town could be missing or said elsewhere.
- BG-323: enemies went on fighting a player who had fallen. The engine's rule now (`sf_ai_bevy::combat::Fallen`), for any game.

Both new tests failed on the old code. Seven other tests of `mw_rpg_bevy` were red before this lane began: BG-585.

## Next, looked up already
- **BG-509** (a reward could come twice), cause confirmed in code: `LocalScripts::sync` (`mw_rpg_bevy/src/dialogue/local_scripts.rs`)
  picks instances from the records and the region only; `take_placement` (`inventory.rs`) marks the thing removed in `WorldOverlay`,
  and nobody drops its instance. Wanted: whoever is removed (`PlacementOverlay::is_removed`, not `is_disabled`: hidden ones run on)
  has no instance, live or parked, also after a load. `apply_takes` reads `Rpg::placed_memory` first, so drop it after that.
  Tests to follow: `dialogue/item_memory_tests.rs`.
- **BG-508**: same files; OpenMW never stacks scripted items.
- **BG-484, BG-457, BG-507**: things a save forgets (`mw_saves_bevy/src/waiting.rs` keeps the player's commands only).
- **BG-504 / BG-458**: levelled lists are sold already (`dialogue/shop_stock.rs`); left are owned chests and shelf wares. The seam
  is `MwTradeHost::owned_stock` (`mw_rpg/src/barter.rs`), which the game never fills.
- **BG-476 / BG-463** (two people told to fight): `StartCombat` reaches `mw_walkers_bevy::script_fights`; look there first.
- BG-586 (a dead player is still greeted): found on the way. `mw_walkers_bevy` does not depend on `sf_death_bevy`.
- Then the lines without "repaired" or "fixed" in the sections Interaction, RPG, NPC AI, UI. Many others there are done and only
  wait to be moved to the archive.

## Machine
`apt-get install libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev mesa-vulkan-drivers`, then
`CARGO_PROFILE_DEV_DEBUG=0 bash bevyrrowind/tools/cargo_turn.sh test -p mw_rpg_bevy ...`: the first build is a long one, start it first.

## For the laptop
Nothing yet.
