# Owner bug list, 2026-11-27 (for the big bug-fixing session)

Noticed by the owner on 2026-11-27 (exe main 5b29ccaa) during the check sitting and play. **Not for the running
loops** (owner: "we'll do a big bug fixing session later for all the things I've noticed"). Each line: what the owner
saw, then where it lives. Diagnose before fixing (CONTRIBUTING "How we decide" 5).

## Performance

1. **Performance took a massive hit** (owner: "I think, to be confirmed"). Confirm first with one `perf suite` run
   against the last ledger numbers (`docs/ledger/perf.md`, `bevyrrowind/docs/perf.md`), then a proper optimization
   pass (ROADMAP 1.22, 1.25; frame target 8.3 ms median, 11 ms p99).
2. **The 10x generated world takes ~4 min from launch to first frame**, on every launch (forest cached or not;
   launches 20:47 and 21:05). Time each `world:` load step headless, cache the slow ones on disk like the scatter
   product. Worldgen lane.

## Character, movement, swimming

3. **Arms extend sideways whenever the character brushes past a wall.** Should only happen when glued to a wall for a
   long time or bracing for an impact. ROADMAP 3.1 wall brace/stop (AL-11).
4. **No diving: can't swim down.** ROADMAP 3.6 (FL-5 `mw_environment_bevy/src/swim.rs`).
5. **No swimming animation** (noted before: ROADMAP 3.6).

## Interaction and UI

6. **Quick actions on objects (take, interact, ...) need a proper design.** Interaction lane prompt/verbs.
7. **IN-19 untestable: E is "Take" on carryable candles and lanterns, so Snuff is never offered** (Arrille's
   Tradehouse). `visual-checks/interaction.md` IN-19.
8. **IN-38: `Delete` breaks nothing on the dock crates.** Log: `breakables: 64 records (Pottery 31, Glass 30)`,
   `dev break: the focused placement is not breakable`: no CONT in the breakables table. IN-38 entry.
9. **Inventory is not finished: "absolutely terrible"**, many actions missing (drop items on the ground, etc.).
   ROADMAP 2.2 (`sf_rpg_ui`).
10. **Message boxes show no mouse cursor.** And everything must be gamepad compatible. ROADMAP 2.1b, 2.2.

## Dialogue

11. **A hovered keyword stays highlighted after the mouse moves away.** ROADMAP 2.4.
12. **Some keywords have different colours but can't be clicked.** ROADMAP 2.4.
13. **Characters (or the player) can walk away during a dialogue and the window stays open.** ROADMAP 2.4.
14. **No "cinematic" dialogue yet** (a feature, not a bug). ROADMAP 2.4.

## World and rendering

15. **Shadows don't update properly; many lamp shadows are very blocky.** ROADMAP 1.36.
16. **Not sure foliage moves in the wind; it should.** Check first whether wind animation exists (groundcover,
    trees). Vegetation / groundcover lanes.
17. **Generated world (x10hs-b2w-e2): many mushrooms float in the air**: trunk fungi placed as ground flora instead of
    on trunks. WG-E2 entry.
18. **Generated world: no groundcover or grass.** Not wired on `world:` arms. Groundcover lane.
19. **Generated world rocks look very sparse** ("doesn't look good at all"). Measure density and its causes first.
    WG-E3 entry.
20. **Some trees have no foliage** (owner: likely the assets). WG-E2 entry.
