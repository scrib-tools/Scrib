# keep-sculpting (lane climb), 25 December

**For the owner:** a generated world can be changed by hand (raise a hill, dig a bay, in any program that paints 16-bit grey pictures), and baking it again keeps the change. No scene, no switch: it is a tool for makers and
nothing of it runs in the game. Nobody has shaped a real world with it yet.

**How to try it** (laptop, Scrib, `claude/after`, after `bake-world.sh skerry_sound`; `W` = the baked folder):

    bash bevyrrowind/tools/cargo_turn.sh run --release -p sf_worldgen --bin scrib-worldgen -- world-heights $W        # writes $W/sculpt/heights.png
    # paint it lighter or darker somewhere, save as 16-bit grey, same size
    bash bevyrrowind/tools/cargo_turn.sh run --release -p sf_worldgen --bin scrib-worldgen -- world-heights $W --from $W/sculpt/heights.png

then `bake-world.sh skerry_sound` again and `scene world-walk`. A world baked before this must be baked once more first; the command says so.
**To check there:** that `bake-world.sh` bakes into the same folder and does not empty it first (`scrib-worldgen` was not attached to this session). If it does empty it, `sculpt/` has to be kept.

**Researched: yes.** Spec `superfargoth/docs/specs/worldgen-sculpt.md`; code `sf_worldgen/src/world/sculpt.rs`, tests `tests_sculpt.rs`.

**Next, if wanted:** a tile that sets a height instead of adding (a level yard stays level); shaping in the running game (`sf_level_edit_bevy` moves objects already).

Lines to add. CHANGELOG: "A generated world keeps what was shaped by hand when it is baked again (`world-heights`, `sculpt/`)." Ledger worldgen: none measured.
