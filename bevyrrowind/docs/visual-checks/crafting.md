# Visual checks: crafting

Open checks for brewing, and later enchanting and spellmaking (ROADMAP 2.7). Index and how-to: [`../visual-checks.md`](../visual-checks.md).

### AL-1: brewing a potion from the bag (`cargo dev scene level-alchemy`, 12:00, brewing switched on)
- Kind: test scene (`levels/alchemy.ron`, kit `alchemy.kit.ron`), awaiting owner. Built: the mortar in the bag offers "Mix"; it opens a screen with your ingredients, four places, what the potion will do, the chance, a name, an amount and Brew. Off in the game (`alchemy.enabled`); the panel (Insert) has the switch.
- Do: open the bag (I, pad Y), Misc, the mortar, Mix. Place Marshmerrow and Wickwheat, Brew. Then Vampire Dust with anything (nothing in common). Then several at once, a name of your own, and once the whole way with the gamepad.
- Expect: a new character's Alchemy is probably low, so many brews fail (the ingredients are used up, as in Morrowind) and effects you cannot tell show as "?": one more per 15 points of Alchemy on an ingredient, two more per 15 on the potion. The screen shows the chance. For a skilled brewer, type `player->SetAlchemy 60` in the console (backtick). The better of the two calcinators counts by itself; the screen does not show the tools.
- Ask (yes/no): (1) Is it clear what to do, from the bag to the finished potion? (2) Is it clear what the potion will do, how likely it is to work, and what "?" means? (3) When something is missing or nothing is in common, does the screen say what? (4) Does brewing several at once feel right, with mouse and with gamepad?
- Reachable (headless): `mw_exterior_bevy` `alchemy_lab_tests` (the level, its pack, the scene's switch, "Mix" on the mortar; `real_install_the_pack_brews` needs an install and has not run yet), `mw_rpg_bevy` `alchemy_screen_tests` (the whole way with a gamepad, over made-up ingredients).
- Not seen by the builder: no window and no Morrowind data on that machine.
