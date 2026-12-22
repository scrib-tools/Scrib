# Ledger: crafting (alchemy, enchanting, spellmaking, records made in play)

Format: `date | tried | result | verdict | commit or doc`. Newest first.

- 2026-12-22 | A1: alchemy's rules as pure functions in a Bevy-free crate `mw_crafting`; five GMSTs added to `MwGmst` with OpenMW's default values | 9 exact tests green, every cell of the tool table by hand; the values were not compared with a real Morrowind.esm (no install; `mw_stats/tests/real_install.rs` prints them) | kept; nothing calls it yet | crafting-adapter.md "Alchemy"
- 2026-12-22 | CR2 smallest form: records made in play as a layer over the shared database (`RecordDb::over`), handed out whole by `mw_rpg_bevy/src/created.rs`; section `sf/records` registered | headless green: bag, use, sale, drop, pickup, save and load, new game (`created_tests`, `mw_saves_bevy` `a_created_potion_*`); found on the way: the focus prompt kept its own records and cached names by id, so a dropped created potion could not have been picked up (`set_focus_records`); one more record over 500: 2 ms (`time_one_more_record`) | kept; no player-visible maker yet, not seen live | crafting.md "Created records"
