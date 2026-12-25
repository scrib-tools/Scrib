# Lane `bugs`: the open lines of `docs/bugs.md` (branch `claude/after-bugs`, from 25 December 2026)

Repairs only: no switch, no scene. One commit per bug, each with a test that fails on the old code.

## Done
- BG-337: people outdoors had the wrong place name, so lines meant for one town could be missing or said elsewhere.
- BG-323: enemies went on fighting a player who had fallen (`sf_ai_bevy::combat::Fallen`).
- BG-509: a reward could come twice from a scripted thing taken from its place. Old saves are cleaned on their first tick.
- BG-476, first part: two people a script sets on each other fight. The engine's rule (`AiChallenged`, `queue_sight`), so an
  actor struck by another keeps it in sight too. Left in that line: who fights you and speaks first may hit with the window open.

Each new test failed on the old code. CI never ran.

## Next, looked up already
- **BG-508**: same files; OpenMW never stacks scripted items.
- **BG-484, BG-457, BG-507**: things a save forgets (`mw_saves_bevy/src/waiting.rs` keeps the player's commands only).
- **BG-504 / BG-458**: levelled lists are sold already (`dialogue/shop_stock.rs`); left are owned chests and shelf wares. The seam
  is `MwTradeHost::owned_stock` (`mw_rpg/src/barter.rs`), which the game never fills.
- BG-586 (a dead player is still greeted): found on the way. `mw_walkers_bevy` does not depend on `sf_death_bevy`.
- Then the lines without "repaired" or "fixed" in the sections Interaction, RPG, NPC AI, UI. Many others there are done and only
  wait to be moved to the archive.

## Machine
`apt-get install libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev mesa-vulkan-drivers`, then
`CARGO_PROFILE_DEV_DEBUG=0 bash bevyrrowind/tools/cargo_turn.sh test -p mw_rpg_bevy ...`: the first build is a long one, start it first.

## For the laptop
BG-476: console, near two townspeople, `<one>->StartCombat <other>` (ids of the two). Do both draw and strike, and does it end when one falls?
