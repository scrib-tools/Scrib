# Player-facing English texts: proposed wording (origin/claude/after at 20b959827)

`\n` in a cell is a line break in the file. "Fallback only": the test asserts the same words as a Rust default in `sf_ui_screens` and does not read the `.ftl`, so editing the file alone does not break it; the default then differs from the file.

## bevyrrowind/base/l10n/en/bevyrrowind.ftl

key | old | new | tests that assert it
--- | --- | --- | ---
inventory-view-wear | Character | Equipment | fallback only, breaks only if the Rust default changes too: superfargoth/crates/sf_ui_screens/src/tests.rs:4256
inventory-view-carry | Bag | Inventory | fallback only, breaks only if the Rust default changes too: superfargoth/crates/sf_ui_screens/src/tests.rs:4256
dialogue-standing | { $value }/{ $highest } | Disposition { $value }/{ $highest } | bevyrrowind/crates/mw_rpg_bevy/src/dialogue/words.rs:138 (compares the file with ScreenLabels' default: change sf_ui_screens/src/labels.rs too)
stat-personality-about | How much people like you. It sways what they tell you and what they charge you. | Raises people's Disposition toward you, which affects what they tell you and what they charge. | none
keybind-gameplay-use | Use | Activate | bevyrrowind/crates/mw_controls_bevy/src/lib.rs:879
level-up-mark | Ready to advance | Ready to level up | none
level-up-ready-menu | You are ready to advance. Level up from the menu. | You are ready to level up. Choose Level up in the menu. | none
level-up-ready-other | You are ready to advance. | You are ready to level up. | none
character-level-ready | You are ready to advance. Choose this row to level up. | You are ready to level up. Select this to begin. | none
death-respawn | Come back | Respawn | fallback only, breaks only if the Rust default changes too: superfargoth/crates/sf_ui_screens/src/tests.rs:2651
death-load-recent | Load the most recent save | Load last save | fallback only, breaks only if the Rust default changes too: superfargoth/crates/sf_ui_screens/src/tests.rs:2619
hud-use-open-owned | Open owned | Open (owned) | bevyrrowind/crates/mw_player_bevy/src/hud.rs:608
set-audio-master-volume | All sound | Master volume | bevyrrowind/crates/mw_exterior_bevy/src/pause_menu.rs:1085
set-audio-ambience-volume | Surroundings | Ambience | none
set-mouse-sensitivity | Mouse speed | Mouse sensitivity | none
set-stick-sensitivity | Controller look speed | Controller sensitivity | none
set-invert-y | Invert up and down | Invert Y-axis | none
set-graphics-post | Edges and glow | Anti-aliasing and bloom | none
set-feature-sky-froxels-enabled | Fog with light in it | Volumetric fog | none
set-feature-water-caustics | Light on the sea floor | Water caustics | none
set-feature-water-shafts | Rays under water | Underwater light rays | none
set-feature-water-lens | Drops on the picture | Water drops on screen | none
set-feature-terrain-blend-enabled | Soft edges on the ground | Terrain blending | none
set-group-quality | Quality in detail | Detailed settings | none
set-graphics-preset-desc | Sets everything under Quality in detail at once. | Sets all the detailed settings at once. | none
set-combat-hud-poise | Enemy balance | Enemy stagger bar | none
set-group-edges | Edges of the picture | Screen effects | none
set-edges-hurt | Red when hurt | Damage indicator | none
set-edges-hidden | Dark when hidden | Sneak indicator | none
set-group-fight | Fighting | Combat | none
set-group-bind-fight | Fighting and magic | Combat and magic | none
set-group-bind-walk | Moving | Movement | none
set-group-bind-look | Looking | Camera | none
set-group-view | Looking around | Camera | none
set-group-bind-hands | Using things | Interaction | none
keybinds-gamepad | Pad | Controller | none
stat-fatigue-about | Your breath. Running, jumping and fighting use it up. The less you have, the worse almost everything goes. | Running, jumping and fighting use it up. The less you have, the worse you do at almost everything. | none
stat-health-about | How much harm you can take. At nothing you die. | How much harm you can take. You die when it reaches zero. | none
stat-level-about | Raise your class's skills to come closer to the next level. | Raise your major and minor skills to reach the next level. | none
stat-reputation-about | How well known you are. People who have heard of you like you better. | How well known you are. People who have heard of you have a higher Disposition toward you. | none
alchemy-matches | Go with your choice | Matching ingredients | none
alchemy-effect-shared | Also in your choice | Shared with your choice | none
alchemy-effects-hidden | { $count ->\n    [one] One effect you cannot tell yet\n   *[other] { $count } effects you cannot tell yet\n} | { $count ->\n    [one] One unknown effect\n   *[other] { $count } unknown effects\n} | bevyrrowind/crates/mw_rpg_bevy/src/alchemy_screen_tests.rs:166
alchemy-too-weak | You are not skilled enough for these. | Your Alchemy skill is too low for these ingredients. | none
alchemy-full | All four places are taken. | You can use at most four ingredients. | none
recharge-items | Items short of charge | Items to recharge | bevyrrowind/crates/mw_rpg_bevy/src/recharge_tests.rs:177
recharge-gem | Gem in use | Soul gem | none
recharge-about | Every try spends one gem. | Each attempt uses up one soul gem. | none
recharge-none | None of your items is short of charge. | All your items are fully charged. | bevyrrowind/crates/mw_rpg_bevy/src/recharge_tests.rs:233
recharge-failed | That did not work. { $item } got no charge, and the soul is gone. | Recharge failed. The soul is lost, and { $item } gained no charge. | bevyrrowind/crates/mw_rpg_bevy/src/recharge_tests.rs:220
item-magic-constant | Works while worn | Constant effect | bevyrrowind/crates/mw_rpg_bevy/src/item_magic_tests.rs:137
service-train-act | Learn | Train | none
service-spells-empty | This person has nothing more to teach you. | This person has no more spells to sell you. | bevyrrowind/crates/mw_rpg_bevy/src/dialogue/service_list_screen/tests/spells.rs:187
spellmaking-refuse-combat | Not while enemies are fighting you | You can't make spells while enemies are fighting you | none
travel-refused-hostiles | Not while enemies are hunting you | You can't travel while enemies are hunting you | none
stuck-not-now | Not now. Stand up, climb down or end the fight first. | You can't do this while seated, climbing or fighting. | none
inventory-wear-nothing | Nothing to wear here | Nothing you carry fits here | fallback only, breaks only if the Rust default changes too: superfargoth/crates/sf_ui_screens/src/tests.rs:4174
inventory-tab-equipped | Worn | Equipped | none
inventory-refuse-nothing | Nothing to do with it here | You can't use this here | none
inventory-refuse-no-room | There is no ground here to put it on | There is no room to drop it here | none
inventory-refuse-no-model | It would lie there unseen and could not be picked up again | You can't drop this. It would be lost. | none
set-inventory-cell-desc | How big things are drawn in your bag. Smaller shows more at once. | How large items are shown in your inventory. Smaller shows more at once. | none
container-other-side | Other side | Switch side | fallback only, breaks only if the Rust default changes too: superfargoth/crates/sf_ui_screens/src/tests_loot.rs:201, superfargoth/crates/sf_ui_screens/src/tests_loot.rs:204, superfargoth/crates/sf_ui_screens/src/tests_loot.rs:216
hud-part-quest | Followed quest | Tracked quest | none
hud-part-replies | Replies | Quick answers | none
hud-edit-hint-part | Other part | Change part | none
hud-edit-hint-put-back | Put back | Cancel move | none
hud-edit-confirm-reset | Put every part back where it was at first? | Reset every part of the HUD to its default? Your layout changes will be lost. | none
options-confirm-leave | You have changes that are not applied. Leave without them? | Discard the changes you haven't applied? | none
pause-rest | Rest / Wait | Rest or wait | fallback only, breaks only if the Rust default changes too: superfargoth/crates/sf_ui_screens/src/tests.rs:2539
rest-note-sleep | You can rest here, or only let the time pass. | You can rest or wait here. | none
saves-cant-load | Can't load during a transition | Can't load right now. Try again in a moment. | none
saveload-damaged | Unreadable | Damaged save | fallback only, breaks only if the Rust default changes too: superfargoth/crates/sf_ui_screens/src/tests.rs:2195
saves-fell-back-damaged | Your newest save is damaged: { $name }. Loaded instead: { $instead }. | Your newest save ({ $name }) is damaged. Loaded { $instead } instead. | none
saves-fell-back-newer | Your newest save was made by a newer version of the game: { $name }. Loaded instead: { $instead }. | Your newest save ({ $name }) was made by a newer version of the game. Loaded { $instead } instead. | none
saves-fell-back-other | Your newest save can't be loaded: { $name }. Loaded instead: { $instead }. | Your newest save ({ $name }) can't be loaded. Loaded { $instead } instead. | none
place-gone | The place to load is not in the loaded content (is a mod missing?); your saves are unchanged. | Could not load: this place is not in the game. A mod may be missing. Your saves are unchanged. | none
leave-not-saved | Your game could not be saved. Leave again to go without saving. | Your game could not be saved. Choose it again to leave without saving. | none
map-not-baked | This map has not been drawn yet. "Prepare the world again" in the options draws it. | This map has not been drawn yet. To draw it, choose "Prepare the world again" in Options. | none
crime-stolen-refuse | Some of this is stolen, and the merchant will not buy it. Take it out of the offer to go on. | Some of this is stolen, and the merchant will not buy it. Remove it from the offer to continue. | none
chargen-go-on | Go on | Continue | none
chargen-window-missing | Something is still to choose here. | You still have something to choose here. | none
chargen-found-gone | Your answers come to { $pick }, which this game does not have. Choose another way. | Your answers suggest { $pick }, which this game does not have. Choose another way. | none
chargen-class-lost | Your class could not be saved. You start as someone else. | Your custom class could not be saved, so your character is not the one you made. | none
setup-never-title | First start | First-time setup | bevyrrowind/crates/mw_boot_bevy/src/setup_app_tests.rs:79; also superfargoth/crates/sf_ui_screens/src/tests_setup.rs:236 if the Rust default changes
setup-never-note | The world is prepared once from your installed game. That folder is not changed. | The world is prepared once from your copy of Morrowind. Your Morrowind folder is not changed. | none
setup-go-on | Go on | Continue | fallback only, breaks only if the Rust default changes too: superfargoth/crates/sf_ui_screens/src/tests_setup.rs:275, superfargoth/crates/sf_ui_screens/src/tests_setup.rs:421
setup-skip | Go on without it | Continue without it | none
setup-stop-note | You can stop or quit at any time. Next time it goes on from there. | You can stop or quit at any time. Preparation resumes where it left off. | none
setup-broke-off | It crashed: { $words } | The step crashed: { $words } | none
setup-unfinished | It ended before everything was done. | The step stopped before it finished. | none
setup-up | { "" }.. up | { "" }.. up one folder | fallback only, breaks only if the Rust default changes too: superfargoth/crates/sf_ui_screens/src/tests_setup.rs:481
setup-part-things | Things | Objects | none
setup-part-scene | Placed world | World layout | none
setup-without-distance | the land in the distance | distant land | none
start-leave | Leave for later | Skip for now | none
start-left | Left for later | Skipped | fallback only, breaks only if the Rust default changes too: superfargoth/crates/sf_ui_screens/src/tests_start.rs:197, superfargoth/crates/sf_ui_screens/src/tests_start.rs:236
start-later | Left for later: { $parts } | Skipped for now: { $parts } | fallback only, breaks only if the Rust default changes too: superfargoth/crates/sf_ui_screens/src/tests_start.rs:236
start-take-back | Take back | Don't skip | fallback only, breaks only if the Rust default changes too: superfargoth/crates/sf_ui_screens/src/tests_start.rs:197
start-to-check | To check | Not checked | fallback only, breaks only if the Rust default changes too: superfargoth/crates/sf_ui_screens/src/tests_start.rs:196
start-mods-note | If two mods have the same file, the lower one wins. | If two mods have the same file, the one lower in the list wins. | fallback only, breaks only if the Rust default changes too: superfargoth/crates/sf_ui_screens/src/tests_start.rs:326

## superfargoth/crates/sf_sample/base/assets/l10n/en/sample.ftl

key | old | new | tests that assert it
--- | --- | --- | ---
items-title | What you have | Inventory | none
keybind-gameplay-items | What you have | Inventory | none
making-items | What you have | Inventory | none
items-about | Choose one to hold it, again to put it away | Select an item to hold it. Select it again to put it away. | none
death-respawn | Come back | Respawn | fallback only, breaks only if the Rust default changes too: superfargoth/crates/sf_ui_screens/src/tests.rs:2651 (the file's own line does not affect it)
pause-confirm-quit | Leave the game? What is not saved is lost. | Quit the game? Unsaved progress will be lost. | none
pause-confirm-quit-saves | Leave the game? It is saved first. | Quit the game? Your game is saved first. | none
pause-confirm-main-menu | Back to the main menu? What is not saved is lost. | Return to the main menu? Unsaved progress will be lost. | none
pause-confirm-main-menu-saves | Back to the main menu? The game is saved first. | Return to the main menu? Your game is saved first. | none
leave-not-saved | The game could not be saved. Leave again to go without saving. | Your game could not be saved. Choose it again to leave without saving. | none
leave-went-unsaved | The game was not saved when you left. | Your game was not saved when you left. | none
menu-confirm-quit | Quit? | Quit the game? | none
options-confirm-reset-page | Set everything on this page back? | Reset the settings on this page to their defaults? | none
options-keybinds | Keys | Key bindings | none
keybinds-unbind | Take it from there | Unbind the other | none
set-mouse | Mouse speed | Mouse sensitivity | none
set-stick | Stick speed | Stick sensitivity | none
set-save-on-exit | Save when leaving | Save on quit | none
set-save-on-exit-desc | Leaving the game from its menu saves it first. | Quitting from the menu saves your game first. | none
save-kind-exit | Saved on leaving | Exit save | none
verb-make | Make things at | Craft at | superfargoth/crates/sf_sample/tests/it/making.rs:99,142,150,174,191,210,266,330,332,354,361,396 and later "Make things at" lines
making-slots | What goes in | Ingredients | none
making-result | What comes out | Result | none
making-times | Times: { $count } of { $most } | Amount: { $count } of { $most } | superfargoth/crates/sf_sample/tests/it/making.rs:182
making-add | Put in | Add | none
making-in | In there: | Added: | none
making-full | Nothing more goes in | There is no room for more | none
making-twin | That is in already | Already added | none
making-unfit | That does not go in there | You can't use that here | none
making-too-few | Put something in | Add something first | superfargoth/crates/sf_sample/tests/it/making.rs:102
making-no-items | Nothing you have goes in | You have nothing to use here | none
making-known | There is nothing more to learn of it | You have learned everything about it | superfargoth/crates/sf_sample/tests/it/making.rs:186
page-about | Taken in the hand, it is read | Hold it to read it | none
page-new | In your notebook now: { $item } | Added to your notebook: { $item } | superfargoth/crates/sf_sample/tests/it/making.rs:303, superfargoth/crates/sf_sample/tests/it/making.rs:317
page-known | That is in your notebook already: { $item } | Already in your notebook: { $item } | superfargoth/crates/sf_sample/tests/it/making.rs:306
search-nothing | There is nothing in it | It is empty | none
ben-ask | Beyond the ramp and the stairs stands a big blue one that hits everybody. Will you beat it? I have a medal for who does. | Beyond the ramp and the stairs stands a big blue one that hits everybody. Will you beat it? I have a medal for whoever does. | none

## Not fixable by these files

- `inventory-view-wear` / `-carry`, `death-*`, `setup-*`, `start-*` and others also exist as English defaults in `superfargoth/crates/sf_ui_screens/src/{labels,setup_labels,start_labels}.rs`.
- `hud-edit-hidden` is used both as a value beside "Shown" and as a suffix "(hidden)"; "Shown: hidden" needs a second key in code.
- Where Morrowind.esm has its own game setting (character creation headings, most refusals and services), the game shows that and not the file's line; those lines were left alone.
