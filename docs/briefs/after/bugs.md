# Lane `bugs`: the open lines of `docs/bugs.md` (branch `claude/after-bugs`, from 25 December 2026)

Repairs only: no switch, no scene. One commit per bug, each with a test that fails on the old code.

## Done
- BG-337: people outdoors had the wrong place name, so lines meant for one town could be missing or said elsewhere.
- BG-323: enemies went on fighting a player who had fallen (`sf_ai_bevy::combat::Fallen`).
- BG-509: a reward could come twice from a scripted thing taken from its place. Old saves are cleaned on their first tick.
- BG-476, first part: two people a script sets on each other fight. The engine's rule (`AiChallenged`, `queue_sight`), so an
  actor struck by another keeps it in sight too. Left in that line: who fights you and speaks first may hit with the window open.
- BG-587: people greeted, waved at, watched and kept turned to a dead player. Greeting, gestures, posts and heads now ask its health.

Each new test failed on the old code. CI never ran.

## Next, looked up already
- **BG-508**: same files; OpenMW never stacks scripted items.
- **BG-457**, looked up, not built: `waiting.rs` keeps only the player's commands, as a loaded actor may not be there yet. Keep the
  actors' too and hold them in a resource until `StatIndex` / `EffectIndex` has the owner (before `EffectSystems::Commands`), saved
  again while held; the section's shape stays. Check first that the index cannot still name the old game's body, and that the
  saved sheet is on the actor before the command runs.
- **BG-484**: `CrimePursuits::fights` needs a field in `sf_crime::save::PlayerLaw`, so a new `CRIME_VERSION`, a legacy step and a
  golden (`sf_save_bevy/src/tests_formats.rs`). `CrimePursuits::loaded` also leaves the old game's `fights` standing.
- **BG-507**: perhaps no fault (the poison was drunk before the save): ask before changing it.
- **BG-482**: sight takes a sneaking body at its standing height; needs a declared share for the crouched one (`sight.rs` `player_pose`).
- **BG-504 / BG-458**: levelled lists are sold already (`dialogue/shop_stock.rs`); left are owned chests and shelf wares. The seam
  is `MwTradeHost::owned_stock` (`mw_rpg/src/barter.rs`), which the game never fills.
- Then the lines without "repaired" or "fixed" in the sections Interaction, RPG, NPC AI, UI. Many others there are done and only
  wait to be moved to the archive.

## Machine
`apt-get install libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev mesa-vulkan-drivers`, then
`CARGO_PROFILE_DEV_DEBUG=0 bash bevyrrowind/tools/cargo_turn.sh test -p mw_rpg_bevy ...`: the first build is a long one, start it first.

## For the laptop
BG-476: console, near two townspeople, `<one>->StartCombat <other>` (ids of the two). Do both draw and strike, and does it end when one falls?
