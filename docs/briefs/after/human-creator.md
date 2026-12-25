# human-creator: shaping a person in character creation (branch `claude/after-human-creator`)

For the owner: nothing to see in the game yet. Open `docs/reviews/sheet-human-creator-2026-12-25.html`: three ways to shape a person, clickable, three questions.

Researched: yes (`superfargoth/docs/specs/human-creator.md`). The makers' own pages of Baldur's Gate 3, Cyberpunk and MetaHuman were blocked; open source was read instead.

**Works (headless):** a person has a shape by name (`Person::shape`), it reaches the recipe, is saved (`PlayerExt` v6, a v5 save loads as it was), stays with
a character whose looks are picked again over a running game, and is empty for a new one. `ShapeWeights::mix` goes from one person towards another.
**How to try:** console `chargen shape <name> <value>`, `chargen shape none`, `chargen` says it. No part in the game has such a shape, so nothing changes on screen.
**Checked here:** clippy on the touched crates; tests by name: `sf_character` shape, `mw_rpg_bevy` chargen, `mw_saves_bevy` player, `mw_exterior_bevy` come_back, all of `mw_mods`. No CI run; `cargo deny` and `hakari` are not installed here (`mw_mods` now depends on `sf_human`).
**Nobody has seen:** anything.
**Repaired on the way:** the game did not know the kinds of `framework/records/human.ron`, so its base files did not load; `mw_mods` registers them.

**Next**
1. The owner's answer (in this lane's file or `NEXT.md` on `claude/orders`), into the spec's section "Owner".
2. A step kind for shapes in `sf.chargen.flow` (`sf_rpg/src/chargen.rs` `StepKind`), its people and sliders from the files of `human-measures`; the screen in `sf_ui_screens/src/chargen_screen.rs` with `spawn_slider`.
3. When `human-core`'s mesh is a character part: the figure shows the shape by the recipe; frame face and body by `inv.framing` rows.

CHANGELOG line: A character keeps a body and face shape by name, for the ready-made human (nothing uses it yet).
