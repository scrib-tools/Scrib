# Visual checks: crime

Open checks for crime, law, stolen goods, locks and traps (crime lane, ROADMAP 2.8). Index and how-to: [`../visual-checks.md`](../visual-checks.md).

### LW-7: Taking Arrille's goods is theft, and he won't buy them back (`owner_launch.sh view "Seyda Neen, Arrille's Tradehouse"`; LW-WIRE, LW-WIRE2)
- Kind: game location (gameplay, not a look), player mode, default flags (Modern stolen-goods rules), any hour (interior). Proof in `last.log`: at load `crime: N object laws (...)` (N > 0); per theft `crime: offence mw.crime.theft by PlayerId(..) against Some(ActorKey(..)) (item Some("<id>"), value V)`; on the refused sale `crime: ActorKey(..) took back [..]`, then a second theft line against him (the take-back counts as theft, as OpenMW's `confiscateStolenItemToOwner`).
- Reachable (headless, real install): `mw_crime_bevy` `tests::arrille_tradehouse_owned_take_is_theft_and_arrille_refuses_it`: 48 loose items in the Tradehouse are Arrille's and takeable; taking one files a theft against Arrille, marks it stolen, and his barter vetoes it with the take-back label.
- Do: on a shelf or counter, aim at a loose item (a bottle, a plate), hold the take key (an owned item's Take is a hold, not a tap). Then talk to Arrille, Barter, offer that item for sale, Accept. Then sell him something you brought in (not his).
- Ask (yes/no): (1) Does the held Take put the item in your inventory? (2) After it, does `last.log` show one `crime: offence mw.crime.theft ... against Some(ActorKey(..))` line for it? (3) Offering it to Arrille and pressing Accept: does the trade window close without a sale, the item leave your inventory, and your gold stay the same? (4) An item that was never his: does it still sell normally?
- Known, not part of this check: nobody reacts yet (no witness reports, bounty or guards: LW9a and the AI loop's AI22); no message says why the sale was refused (BG-138); Classic rules (refuse without taking back) are not on a switch in the game yet.
- Status: **awaiting owner** (built 2026-12-01, wt/crime `57f0d4e3` + `46971c94`; log line from this entry's commit).
