# Lane `bugs`: the open lines of `docs/bugs.md` (branch `claude/after-bugs`, from 25 December 2026)

Repairs only: no switch, no scene. One commit per bug, each with a test that fails on the old code.

## Done
- BG-337: people outdoors had the wrong place name, so lines meant for one town could be missing or said elsewhere.
- BG-323: enemies went on fighting a player who had fallen (`sf_ai_bevy::combat::Fallen`).
- BG-509: a reward could come twice from a scripted thing taken from its place. Old saves are cleaned on their first tick.
- BG-476, first part: two people a script sets on each other fight. The engine's rule (`AiChallenged`, `queue_sight`), so an
  actor struck by another keeps it in sight too. Left in that line: who fights you and speaks first may hit with the window open.
- BG-587: people greeted, waved at, watched and kept turned to a dead player. Greeting, gestures, posts and heads now ask its health.
- BG-457: a taunt's new will to fight was lost when the game was saved in the same talk. A save now writes what waits for a
  person's sheet into it (`stats::persist_actor_stats`). What waits for a person's effects is still lost.
- BG-484: who fights for the law is saved (`sf/crime` v2, v1 loads), so a pardon after a load ends that fight. A load also
  forgets who fought in the game that was left.

Each new test failed on the old code. CI never ran.

## Next, looked up already
- **BG-508**: same files; OpenMW never stacks scripted items.
- **BG-507**: perhaps no fault (the poison was drunk before the save): ask before changing it.
- **BG-482**: sight takes a sneaking body at its standing height; needs a declared share for the crouched one (`sight.rs` `player_pose`).
- **BG-504 / BG-458**: levelled lists are sold already (`dialogue/shop_stock.rs`); left are owned chests and shelf wares. A feature,
  not a repair: the seam `MwTradeHost::owned_stock` (`mw_rpg/src/barter.rs`) takes several holders and the session's lines name
  theirs, but `Rpg::trade_quotes` and the trade screen know one provider stack list. Also needed: which owned containers are in the
  loaded cells (`ObjectLaws` has the owners), their stores seeded (`inventory::container_store`) before the session opens.
- **BG-307**: containers use `InventoryGrid::point_at` already (`sf_ui_screens/src/container.rs`); left is the trade screen's hover
  (`sf_rpg_ui/src/trade.rs`, `set_focus`). Check that first.
- Then the lines without "repaired" or "fixed" in the sections Interaction, RPG, NPC AI, UI. Many others there are done and only
  wait to be moved to the archive.

## Machine
`apt-get install libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev mesa-vulkan-drivers`, then
`CARGO_PROFILE_DEV_DEBUG=0 bash bevyrrowind/tools/cargo_turn.sh test -p mw_rpg_bevy ...`: the first build is a long one, start it first.

## For the laptop
BG-476: console, near two townspeople, `<one>->StartCombat <other>` (ids of the two). Do both draw and strike, and does it end when one falls?
