# Lane `bugs`: the open lines of `docs/bugs.md` (branch `claude/after-bugs`, from 25 December 2026)

Repairs only: no switch, no scene. One commit per bug, each with a test that fails on the old code.

## Written, NOT compiled or tested yet (the first build was still running)
- BG-337: people outdoors had the wrong place name, so lines meant for one town could be missing or said elsewhere.
- BG-323: enemies went on fighting a player who had fallen.

## Next, looked up already (start here, do not read again)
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
- Found on the way, not checked further: `post.rs`, `mannerism.rs`, `greeting.rs` and `head_track.rs` of `mw_walkers_bevy` ask for
  `physics::Dead` on the player, but the player's death sets another type (`sf_death_bevy::Dead`), so people may still greet and
  watch a dead player. The crate does not depend on `sf_death_bevy`.
- Then the lines without "repaired" or "fixed" in the sections Interaction, RPG, NPC AI, UI. Many others there are done and only
  wait to be moved to the archive.

## Machine
`apt-get install libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev mesa-vulkan-drivers`, then
`CARGO_PROFILE_DEV_DEBUG=0 bash bevyrrowind/tools/cargo_turn.sh test -p mw_rpg_bevy ...`: the first build is a long one, start it first.

## For the laptop
Nothing yet.
