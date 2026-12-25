# Crime data per town: guards, prisons, owned things, locks (for `law`)

Read 25 December 2026 from the records and cells of the owner's Morrowind.esm, Tribunal.esm and Bloodmoon.esm, merged (later files change or delete placed things); Python on the laptop
(`.sessions/night/local/realdata/`, untracked). Numbers only; nothing was checked in the running game.

**A town** = the exterior's name before its comma, an interior's name the same way, else the town its doors lead out to (the order `mw_crime/src/jurisdiction.rs` describes); Mournhold = every interior of that name. The rest is one row, "wilds and dungeons". Placed people only, not those a script brings in.
**A guard** = class `guard`, as our code and OpenMW take it.

**What the lane should know**
- **3,441 placed people, 391 guards.** Vivec's 103 guards (87 of them indoors, in the cantons) have the class `guard` and the faction Temple. Another **12 people have the class `ordinator` or `ordinator guard`** (five in Vivec's Justice Offices and barracks, two at the Ghostgate, two in Ald Daedroth, three without alarm): our rule does not see them as guards.
- **Many people report, not only guards:** alarm is 100 for 792 placed people and 90 for 497; 2,027 have 0.
- **15 guards do not have alarm 100**, listed below. A rule that starts at alarm 100 leaves them out.
- **Eight prisons**, each with its chest for stolen things in the cell the marker leads to: none is missing.
- **People and no guard at all,** among others: Tel Branora, Bal Isra, the four Ashlander camps, the Dren and Arvel plantations, Tel Fyr. Six towns have one guard: Vos, Gnaar Mok, Hla Oad, Ald Velothi, Khuul, Tel Aruhn.
- **32,960 of 42,582 loose things that can be taken are owned,** almost all by a person, few by a faction. 10,299 of 42,044 containers are owned.
- **1,529 owned loose things name a rank:** a member of the faction from that rank on may take them.
- **Locks:** 1,287 containers and 441 of 4,747 doors are locked. The levels are 1 to 100, most often 50, 10, 75, 25, 15 and 20. Another 226 doors and containers carry a lock field with level 0; four of them name a key.
- Rented rooms: doors and beds carry the name of a global variable (`Rent_...`) that lifts the ownership while it is set.

## 1. Prisons

| Marker stands in | Leads to |
|---|---|
| Seyda Neen | Seyda Neen, Census and Excise Office |
| Pelagiad | Pelagiad, South Wall |
| Ebonheart | Ebonheart, Hawkmoth Legion Garrison |
| Moonmoth Legion Fort (Balmora) | Moonmoth Legion Fort, Prison Towers |
| Buckmoth Legion Fort (Ald-ruhn) | Buckmoth Legion Fort, Prison |
| Wolverine Hall (Sadrith Mora) | Sadrith Mora, Wolverine Hall: Fighter's Guild |
| Fort Frostmoth (Solstheim) | Fort Frostmoth, Prison |
| Mournhold, Royal Palace: Courtyard (an interior) | Mournhold, Royal Palace: Jail |

So Vivec's prisoners go to the Legion at Ebonheart, whatever law they broke; Hlaalu, Redoran and Telvanni have no prison of their own. The only script of the game that calls `GotoJail` is `gotojailwhendone`; dialogue results are counted in `2-scripts-dialogue-effects.md`.
Temple markers (Almsivi): Ald-ruhn, Balmora, Gnisis, Molag Mar, Vivec, Mournhold. Divine markers: Seyda Neen has none; Buckmoth, Ebonheart, Gnisis, Moonmoth, Pelagiad, Wolverine Hall, Fort Frostmoth, Mournhold.

## 2. Guards per town

"Low alarm" = guards under 100. "Others at 100" = people who are neither guard nor ordinator, with alarm 100. Prison = the nearest marker by straight line from the middle of the town's cells, km of our scale (1 unit = 1.429 cm). Towns with 14 people or more, or a guard.

| Town | People | Guards (indoors) | Low alarm | Faction of the guards | Ordinators | Others at 100 | Nearest prison |
|---|---|---|---|---|---|---|---|
| (wilds and dungeons) | 1132 | 31 (27) | 0 | imperial legion 18, hlaalu 5, redoran 4, temple 3, blades 1 | 0 | 0 | - |
| Vivec | 444 | 103 (87) | 0 | temple 103 | 8 | 80 | Ebonheart, 0.3 |
| Ald-ruhn | 176 | 48 (40) | 2 | redoran 48 | 0 | 50 | Buckmoth Legion Fort, 0.2 |
| Mournhold | 152 | 49 (49) | 4 | temple 28, royal guard 18, imperial legion 3 | 0 | 13 | - |
| Sadrith Mora | 110 | 8 (2) | 0 | telvanni 8 | 0 | 38 | Wolverine Hall, 0.2 |
| Balmora | 109 | 15 (11) | 0 | hlaalu 15 | 0 | 43 | Moonmoth Legion Fort, 0.2 |
| Solstheim | 98 | 1 (0) | 0 | imperial legion 1 | 0 | 0 | Fort Frostmoth, 0.9 |
| Ebonheart | 89 | 14 (6) | 1 | imperial legion 13, none 1 | 0 | 14 | Ebonheart, 0.0 |
| Gnisis | 64 | 12 (7) | 0 | imperial legion 11, temple 1 | 0 | 23 | Buckmoth Legion Fort, 1.2 |
| Molag Mar | 51 | 2 (1) | 0 | temple 1, redoran 1 | 0 | 8 | Wolverine Hall, 1.4 |
| Caldera | 43 | 7 (2) | 0 | imperial legion 7 | 0 | 13 | Buckmoth Legion Fort, 0.3 |
| Suran | 40 | 6 (4) | 0 | hlaalu 6 | 0 | 7 | Pelagiad, 0.7 |
| Pelagiad | 39 | 10 (7) | 0 | imperial legion 10 | 0 | 8 | Pelagiad, 0.0 |
| Tel Branora | 35 | 0 (0) | 0 | - | 0 | 6 | Ebonheart, 1.6 |
| Fort Frostmoth | 35 | 25 (17) | 6 | imperial legion 24, none 1 | 0 | 1 | Fort Frostmoth, 0.0 |
| Hlormaren | 34 | 0 (0) | 0 | - | 0 | 0 | Moonmoth Legion Fort, 0.6 |
| Raven Rock | 33 | 3 (0) | 0 | east empire company 3 | 0 | 4 | Fort Frostmoth, 0.4 |
| Seyda Neen | 32 | 10 (5) | 2 | imperial legion 10 | 0 | 2 | Seyda Neen, 0.0 |
| Tel Aruhn | 31 | 1 (0) | 0 | telvanni 1 | 0 | 8 | Wolverine Hall, 0.4 |
| Ghostgate | 31 | 3 (3) | 0 | temple 3 | 2 | 12 | Buckmoth Legion Fort, 0.5 |
| Maar Gan | 31 | 6 (3) | 0 | redoran 6 | 0 | 5 | Buckmoth Legion Fort, 0.9 |
| Tel Mora | 29 | 2 (0) | 0 | telvanni 2 | 0 | 9 | Wolverine Hall, 1.4 |
| Tel Vos | 28 | 11 (6) | 0 | telvanni 11 | 0 | 5 | Wolverine Hall, 1.6 |
| Dagon Fel | 26 | 3 (2) | 0 | imperial legion 2, none 1 | 0 | 3 | Buckmoth Legion Fort, 2.3 |
| Dren Plantation | 26 | 0 (0) | 0 | - | 0 | 1 | Pelagiad, 0.2 |
| Buckmoth Legion Fort | 26 | 6 (3) | 0 | imperial legion 6 | 0 | 10 | Buckmoth Legion Fort, 0.0 |
| Skaal Village | 25 | 4 (0) | 0 | skaal 4 | 0 | 1 | Fort Frostmoth, 1.0 |
| Ald Daedroth | 24 | 0 (0) | 0 | - | 2 | 0 | Wolverine Hall, 2.1 |
| Rotheran | 21 | 0 (0) | 0 | - | 0 | 0 | Buckmoth Legion Fort, 1.8 |
| Erabenimsun Camp | 20 | 0 (0) | 0 | - | 0 | 0 | Wolverine Hall, 0.7 |
| Vos | 20 | 1 (0) | 0 | telvanni 1 | 0 | 3 | Wolverine Hall, 1.4 |
| Marandus | 20 | 0 (0) | 0 | - | 0 | 0 | Moonmoth Legion Fort, 0.6 |
| Gnaar Mok | 20 | 1 (0) | 0 | hlaalu 1 | 0 | 4 | Buckmoth Legion Fort, 0.7 |
| Hla Oad | 19 | 1 (0) | 0 | hlaalu 1 | 0 | 4 | Moonmoth Legion Fort, 0.6 |
| Andasreth | 19 | 0 (0) | 0 | - | 0 | 4 | Buckmoth Legion Fort, 0.8 |
| Urshilaku Camp | 17 | 0 (0) | 0 | - | 0 | 0 | Buckmoth Legion Fort, 1.6 |
| Ald Velothi | 17 | 1 (0) | 0 | redoran 1 | 0 | 5 | Fort Frostmoth, 1.3 |
| Ahemmusa Camp | 16 | 0 (0) | 0 | - | 0 | 0 | Wolverine Hall, 1.7 |
| Moonmoth Legion Fort | 16 | 3 (0) | 0 | imperial legion 3 | 0 | 13 | Moonmoth Legion Fort, 0.0 |
| Bal Isra | 16 | 0 (0) | 0 | - | 0 | 3 | Buckmoth Legion Fort, 0.6 |
| Khuul | 15 | 1 (0) | 0 | redoran 1 | 0 | 1 | Fort Frostmoth, 1.5 |
| Khartag Point | 15 | 0 (0) | 0 | - | 0 | 0 | Buckmoth Legion Fort, 0.8 |
| Valenvaryon | 14 | 0 (0) | 0 | - | 0 | 1 | Buckmoth Legion Fort, 1.6 |
| Wolverine Hall | 6 | 3 (0) | 0 | imperial legion 2, telvanni 1 | 0 | 2 | Wolverine Hall, 0.0 |

**Guards with low alarm:** alarm 0: `apelles matius` (Ebonheart, no faction), six at Fort Frostmoth (`gaea artoria`, `saenus lusius`, `zeno faustus`, `vilbia herennia`, `severia gratius`, `raccan`), `redoran guard sarethi1` and `2` (Ald-ruhn, Sarethi Manor), `chargen boat guard 2` and `3` (prison ship); alarm 90: `guard_helseth_attack` (three times) and `ivulen irano` (Mournhold).
**Guards of a faction our four faction rows do not name** (Hlaalu, Redoran, Telvanni, Imperial Legion): Temple (Vivec, Mournhold, Ghostgate, one each at Gnisis and Molag Mar, three outside towns), Royal Guard (Mournhold), Skaal (4), East Empire Company (Raven Rock, 3), none (`thalestris` at Dagon Fel, `saenus lusius`, `apelles matius`). They take the law of the place they stand in; Mixed towns: Mournhold, Gnisis, Molag Mar, Wolverine Hall.
The first town, Seyda Neen, has ten guards, levels 5 to 20, two of them on the prison ship. Elsewhere level 20 is the rule; Vivec 13 to 26, Mournhold 20 to 60, Fort Frostmoth 20 to 50.

## 3. Owned things and locks per town

Value = base values from the records, gold, all owned loose things together. "By person, faction" = how many of them each. Levels are "middle, highest". "Key, trap" = how many name a key, how many carry a trap (locked or not).

| Town | Owned loose things | Value | By person, faction | Owned containers | Locked containers | Levels | Key, trap | Locked doors | Levels | Key, trap | Owned beds |
|---|---|---|---|---|---|---|---|---|---|---|---|
| (wilds and dungeons) | 1783 of 6843 | 78143 | 1778, 5 | 884 of 27452 | 311 | 15, 100 | 53, 178 | 150 of 1589 | 15, 100 | 132, 136 | 49 of 198 |
| Vivec | 6282 of 6960 | 793728 | 6229, 53 | 1785 of 2933 | 171 | 30, 100 | 11, 16 | 83 of 753 | 50, 100 | 56, 12 | 141 of 170 |
| Ald-ruhn | 3877 of 4073 | 46865 | 3642, 235 | 1135 of 1236 | 101 | 40, 100 | 14, 12 | 13 of 212 | 50, 80 | 9, 2 | 97 of 103 |
| Mournhold | 1324 of 1449 | 2748572 | 1324, 0 | 572 of 988 | 86 | 50, 100 | 2, 1 | 11 of 139 | 75, 100 | 2, 0 | 35 of 43 |
| Sadrith Mora | 1477 of 1568 | 49816 | 1476, 1 | 372 of 452 | 25 | 75, 100 | 1, 0 | 7 of 116 | 25, 50 | 3, 3 | 20 of 21 |
| Balmora | 2618 of 2690 | 66101 | 2258, 360 | 486 of 599 | 73 | 40, 94 | 3, 6 | 33 of 165 | 50, 100 | 14, 3 | 45 of 47 |
| Solstheim | 197 of 524 | 2955 | 197, 0 | 46 of 398 | 116 | 50, 100 | 1, 6 | 2 of 80 | 75, 100 | 2, 0 | 4 of 18 |
| Ebonheart | 769 of 933 | 8521 | 768, 1 | 132 of 313 | 21 | 30, 100 | 2, 2 | 13 of 127 | 50, 95 | 8, 0 | 20 of 22 |
| Gnisis | 1043 of 1131 | 66316 | 923, 120 | 370 of 467 | 20 | 30, 75 | 3, 3 | 6 of 65 | 47.5, 75 | 4, 2 | 21 of 30 |
| Molag Mar | 586 of 621 | 10475 | 586, 0 | 150 of 201 | 8 | 75, 100 | 1, 0 | 1 of 58 | 55, 55 | 1, 1 | 19 of 19 |
| Caldera | 1244 of 1314 | 24908 | 1187, 57 | 357 of 370 | 20 | 37.5, 90 | 3, 5 | 8 of 77 | 30, 50 | 6, 0 | 28 of 31 |
| Suran | 982 of 1002 | 66043 | 982, 0 | 135 of 140 | 7 | 50, 75 | 0, 0 | 6 of 59 | 75, 75 | 1, 0 | 18 of 18 |
| Pelagiad | 665 of 824 | 6289 | 664, 1 | 285 of 373 | 37 | 25, 75 | 0, 3 | 12 of 83 | 37.5, 95 | 6, 0 | 25 of 26 |
| Tel Branora | 531 of 545 | 17325 | 531, 0 | 107 of 163 | 7 | 50, 75 | 1, 0 | 1 of 36 | 15, 15 | 1, 1 | 8 of 8 |
| Fort Frostmoth | 796 of 809 | 26667 | 706, 90 | 197 of 225 | 37 | 60, 90 | 2, 0 | 3 of 76 | 80, 80 | 0, 0 | 16 of 16 |
| Hlormaren | 3 of 243 | 1050 | 3, 0 | 4 of 101 | 2 | 57.5, 65 | 2, 0 | 4 of 23 | 15, 15 | 4, 0 | 0 of 15 |
| Raven Rock | 858 of 977 | 19562 | 788, 70 | 257 of 299 | 1 | 100, 100 | 1, 0 | 2 of 51 | 65, 100 | 1, 0 | 11 of 15 |
| Seyda Neen | 431 of 543 | 14317 | 430, 1 | 177 of 275 | 11 | 25, 50 | 1, 0 | 12 of 46 | 27.5, 100 | 2, 0 | 7 of 8 |
| Tel Aruhn | 451 of 455 | 17975 | 451, 0 | 93 of 98 | 16 | 75, 100 | 0, 0 | 2 of 26 | 60, 60 | 2, 0 | 4 of 4 |
| Ghostgate | 402 of 402 | 302562 | 402, 0 | 105 of 105 | 20 | 40, 75 | 0, 2 | 4 of 23 | 75, 100 | 2, 0 | 15 of 22 |
| Maar Gan | 927 of 944 | 22712 | 927, 0 | 341 of 348 | 16 | 25, 75 | 1, 3 | 7 of 53 | 25, 35 | 3, 0 | 11 of 11 |
| Tel Mora | 498 of 506 | 20530 | 498, 0 | 148 of 157 | 11 | 50, 75 | 0, 0 | 0 of 26 | 0, 0 | 0, 0 | 10 of 10 |
| Tel Vos | 402 of 421 | 50163 | 402, 0 | 88 of 104 | 10 | 50, 100 | 0, 1 | 5 of 56 | 12, 35 | 1, 2 | 7 of 7 |
| Dagon Fel | 445 of 513 | 32268 | 445, 0 | 185 of 223 | 4 | 25, 25 | 0, 0 | 8 of 50 | 25, 30 | 2, 0 | 5 of 7 |
| Dren Plantation | 225 of 232 | 102786 | 225, 0 | 175 of 184 | 13 | 50, 95 | 10, 6 | 3 of 33 | 60, 60 | 3, 2 | 3 of 3 |
| Buckmoth Legion Fort | 106 of 110 | 1575 | 105, 1 | 26 of 65 | 10 | 75, 75 | 0, 0 | 3 of 31 | 70, 75 | 3, 0 | 4 of 4 |
| Skaal Village | 237 of 309 | 20654 | 237, 0 | 45 of 79 | 1 | 70, 70 | 0, 0 | 0 of 22 | 0, 0 | 0, 0 | 11 of 12 |
| Ald Daedroth | 0 of 48 | 0 | 0, 0 | 0 of 25 | 1 | 35, 35 | 0, 1 | 0 of 14 | 0, 0 | 0, 0 | 0 of 2 |
| Rotheran | 0 of 77 | 0 | 0, 0 | 0 of 10 | 1 | 15, 15 | 0, 0 | 4 of 10 | 45, 45 | 4, 0 | 0 of 12 |
| Erabenimsun Camp | 118 of 119 | 4341 | 118, 0 | 138 of 144 | 1 | 75, 75 | 0, 0 | 0 of 20 | 0, 0 | 0, 0 | 14 of 18 |
| Vos | 597 of 652 | 4566 | 597, 0 | 193 of 399 | 8 | 25, 75 | 0, 0 | 5 of 36 | 10, 15 | 4, 0 | 9 of 10 |
| Marandus | 0 of 231 | 0 | 0, 0 | 0 of 58 | 5 | 5, 50 | 0, 0 | 0 of 13 | 0, 0 | 0, 0 | 0 of 15 |
| Gnaar Mok | 222 of 233 | 1013 | 222, 0 | 117 of 172 | 6 | 27.5, 50 | 0, 0 | 2 of 23 | 20, 20 | 1, 0 | 3 of 3 |
| Hla Oad | 93 of 101 | 1012 | 93, 0 | 99 of 123 | 7 | 35, 75 | 2, 0 | 1 of 16 | 20, 20 | 0, 0 | 2 of 2 |
| Andasreth | 0 of 95 | 0 | 0, 0 | 0 of 108 | 2 | 5, 5 | 0, 0 | 1 of 12 | 20, 20 | 0, 0 | 0 of 1 |
| Urshilaku Camp | 105 of 105 | 3219 | 101, 4 | 144 of 158 | 0 | 0, 0 | 0, 0 | 0 of 20 | 0, 0 | 0, 0 | 13 of 17 |
| Ald Velothi | 240 of 289 | 1530 | 240, 0 | 130 of 166 | 5 | 15, 75 | 0, 0 | 6 of 28 | 27.5, 30 | 0, 0 | 3 of 4 |
| Ahemmusa Camp | 107 of 107 | 4705 | 107, 0 | 118 of 188 | 1 | 75, 75 | 0, 0 | 0 of 18 | 0, 0 | 0, 0 | 13 of 17 |
| Moonmoth Legion Fort | 229 of 230 | 4208 | 229, 0 | 36 of 36 | 12 | 75, 90 | 0, 1 | 0 of 28 | 0, 0 | 0, 0 | 8 of 8 |
| Bal Isra | 391 of 396 | 35303 | 0, 391 | 136 of 170 | 8 | 27.5, 75 | 0, 1 | 0 of 14 | 0, 0 | 0, 0 | 8 of 8 |
| Khuul | 144 of 152 | 1056 | 144, 0 | 127 of 148 | 8 | 31, 75 | 0, 3 | 2 of 22 | 22.5, 25 | 0, 0 | 0 of 0 |
| Khartag Point | 0 of 31 | 0 | 0, 0 | 0 of 34 | 0 | 0, 0 | 0, 0 | 0 of 15 | 0, 0 | 0, 0 | 0 of 0 |
| Valenvaryon | 38 of 145 | 16604 | 38, 0 | 10 of 30 | 0 | 0, 0 | 0, 0 | 0 of 12 | 0, 0 | 0, 0 | 0 of 14 |
| Wolverine Hall | 0 of 10 | 0 | 0, 0 | 0 of 13 | 0 | 0, 0 | 0, 0 | 0 of 20 | 0, 0 | 0, 0 | 0 of 0 |

Of the locked ones, 105 doors and 758 containers are owned; opening the others is no crime by ownership.
Owners by faction, loose things: Telvanni 490, Redoran 416, Hlaalu 265, Imperial Legion 213, Thieves Guild 154, Mages Guild 136, Fighters Guild 129, Morag Tong 104, East Empire Company 70, Camonna Tong 11, Ashlanders 4, Temple 2, Imperial Cult 1.
Traps most used: shock 48, fire 42, frost 38, poison 35, health 35 (`trap_...00`), paralyze 21, potent poison 17, deadly poison 16.

## 4. The settings in the files

| Setting | Value | Setting | Value |
|---|---|---|---|
| `iCrimeKilling` | 1000 | `iAlarmKilling` | 90 |
| `iCrimeAttack` | 40 | `iAlarmAttack` | 50 |
| `iCrimePickPocket` | 25 | `iAlarmPickPocket` | 20 |
| `iCrimeTresspass` | 5 | `iAlarmTresspass` | 5 |
| `fCrimeStealing` | 1.0 | `iAlarmStealing` | 1 |
| `iCrimeThreshold` | 1000 | `iCrimeThresholdMultiplier` | 10 |
| `iWereWolfBounty` | 1000 | `iDaysinPrisonMod` | 100 |
| `fCrimeGoldDiscountMult` | 0.5 | `fCrimeGoldTurnInMult` | 0.9 |
| `fAlarmRadius` | 2000 (28.6 m) | `fPickPocketMod` | 0.3 |
| `fDispCrimeMod` | 0 | `fDispPickPocketMod` | -25 |
| `iFightPickpocket`, `iFightTrespass` | 25, 25 | `iFightAlarmMult` | 1 |

## 5. Answers to `docs/briefs/after/law.md`, "For the laptop"

- `com_chest_01` (container, "Chest"), `iron claymore` (weapon, worth **80**) and `iron_cuirass` (armour, worth **70**) exist: both things are over the 40 the scene needs.
- **A fence:** people of the Thieves Guild who buy nearly everything (class Pawnbroker) and stand in the world: `sottilde` (Balmora, South Wall Cornerclub), `allding` (Ald-ruhn, The Rat In The Pot), `both gro-durug` (Sadrith Mora, Dirty Muriel's Cornerclub), `hinald` (Gnaar Mok). All have alarm 100.
- **A trap for a second chest:** `trap_shock00`, "Shock Trap", the one used most (48 times): 2 to 20 points for 3 seconds. `trap_fire00` and `trap_frost00` are the same with fire and frost.
- Not answered: what the log of the scene `level-break-in` says. It needs the game running.
