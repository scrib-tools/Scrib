# Ledger: UI, screens, CSS theme (HUD, inventory, container, trade, message boxes, gamepad)

Format: `date | tried | result | verdict | commit or doc`. Newest first. Dialogue window lines live in
[dialogue-quests](dialogue-quests.md).

2026-11-29 | IV-1 icons only on hover: `GridPane::bind` bound cells spawned the same frame, so `nodes.get_mut(icon)` missed and the icon kept `display: none` until a hover rebound it; fix: bind a cell only once its nodes exist (next frame), rows spawn at their first offset | test `inventory_icons_show_without_hover` red first (icon hidden), green; sf_ui_screens 73 pass | kept; awaiting owner (IV-3) | sf_ui_screens inventory.rs
2026-11-29 | BG-46 message box, no cursor: `mw_rpg_bevy` `menu_open` looked at the Menu layer only, so a lone message box (Modal) left `PlayerMode::paused` off and `grab_cursor` kept the cursor grabbed and hidden; fix: Menu or Modal | test `a_message_box_alone_frees_the_cursor` | kept; gamepad navigation of every screen is a later slice (parity audit) | mw_rpg_bevy dialogue.rs
