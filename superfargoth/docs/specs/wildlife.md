# Wild animals

Herds of a world live by themselves: which kinds, where, how many and with what temper is a text file. Crates `sf_wildlife`
(without Bevy) and `sf_wildlife_bevy`. Off in the game (`wildlife.enabled`), on in the scene `level-wildlife`.
Written after the first slice was built; "Compared with what is built" says what the research changed.

## Owner

Page: `docs/reviews/sheet-wild-animals-2026-12-25.html`. Answered 2026-12-25, after 18:00: "B; big animals warn: yes; herds grow back
after three days: yes; a herd every few minutes: yes." B: every kind has its temper, hunters really kill, big animals warn before they
attack, the player can hunt, a thinned herd stays small for some days. "Every few minutes" is `herds_per_km2` of a world's own file.
The row itself (`NEXT.md`, `world-life`): kinds by climate, water and woods, in herds or alone, awake when, in a text file beside
the world's species file; they wander, drink, flee or attack; the same each time from the seed; far ones cost nothing.

## Industry comparison

Opened 2026-12-25, as code at fixed commits. Articles and talks on commercial games (Red Dead Redemption 2, Horizon, Far Cry,
theHunter) are on hosts the cloud sessions cannot open: nothing is claimed from them. Open: that comparison, theHunter's
developer article and Guerrilla's talk on Horizon's herds first.

| Source | What it does | Taken |
|---|---|---|
| Veloren, [`wildlife.rs`](https://gitlab.com/veloren/veloren/-/blob/f5c420a3a1342eaba0ac99e1acd19b6d7479bbf1/world/src/layer/wildlife.rs#L139) | a density function in Rust per place (temperature, humidity, trees, rock, water's distance) and a file of packs: weight, group size, land, ice, water or air, times of day. Slopes over 1.3 are left out (:599). The draw is random at each load of a chunk (:552), so a herd is another one on return | climate, group size and hours as data; not the functions in code, not the random draw |
| Veloren, [`agent.rs`](https://gitlab.com/veloren/veloren/-/blob/f5c420a3a1342eaba0ac99e1acd19b6d7479bbf1/common/src/comp/agent.rs#L254) | `Psyche`: share of health below which it flees (pig 0.5, sheep 0.25, boar 0.1), sight 40 m, hearing 30 m, a pull back to where it began | for B: flight by lost health, per kind |
| 0 A.D., [`UnitAI.js`](https://github.com/0ad/0ad/blob/61a3b9507d974084e6badb88a0826bd89a6d5b8b/binaries/data/mods/public/simulation/components/UnitAI.js#L80) and [`template_unit_fauna.xml`](https://github.com/0ad/0ad/blob/61a3b9507d974084e6badb88a0826bd89a6d5b8b/binaries/data/mods/public/simulation/templates/template_unit_fauna.xml) | temper as a stance: skittish (on sight), passive (when struck), defensive, aggressive. Feeding 15 to 60 s, roaming 2 to 8 s, and animals linger first so that they do not "move all at the same time" (:1704) | stands of up to a minute; each member in its own time; for B: temper as a word in the kind |
| Cataclysm: DDA, [`mammal.json`](https://github.com/CleverRaven/Cataclysm-DDA/blob/c8dcaf5826ff960c757917331dc077e885fd3c36/data/json/monsters/mammal.json#L1055) and [`monster.cpp`](https://github.com/CleverRaven/Cataclysm-DDA/blob/c8dcaf5826ff960c757917331dc077e885fd3c36/src/monster.cpp#L1916) | fear and anger as numbers with causes as data: deer fear sound and nearness, a moose is angered by nearness and hurt, a bear by nearness to its young; a dying friend changes those who see it (:3380) | for B: causes of fear and anger as lists in the kind |
| OpenMW, [`aiwander.cpp`](https://github.com/OpenMW/openmw/blob/6b464b5f36209d6026e945d9b568a23cc26ffc90/apps/openmw/mwmechanics/aiwander.cpp#L384) and [`actors.cpp`](https://github.com/OpenMW/openmw/blob/6b464b5f36209d6026e945d9b568a23cc26ffc90/apps/openmw/mwmechanics/actors.cpp#L641) | wanders to random points round its first place, 0.2 to 1 of its distance; nothing engages beyond one processing range | home and roaming range |

## Reuse check

- Deciding: `sf_ai::htn` with `base/framework/wildlife/minds.ron`. No planner of its own.
- Bevy has no animals or herds. The crates found (`bevy_boids`, `boids_rs_bevy`) were seen as search results only: flocking of one kind, no needs, no
  water, no placement. They may serve birds and fish later; not opened, so not judged further.
- Veloren is GPL-3.0 and Rust, but its animals are bound to its own ECS, voxels and chunks: read, nothing copied.
- Placement: the hats and climate classes of the plants' species file (`sf_worldgen::scatter_species`), same words.

## Design

- **A kind** (`<name>.wildlife.toml`, `kinds.rs`): where it lives (climate classes, hats over temperature, slope, height, distance to water, woods; herds per km2),
  the size of its herd, when it is awake, what it fears and hunts (tags), its ranges and speeds, its mind.
- **Placing** (`place.rs`): herds of one 512 m square from the file, the seed and the ground alone. The same on return, nothing baked or saved. One more kind moves
  no other's herds.
- **Living** (`herd.rs`): the herd decides, its members walk. Wandering, each member sets out in its own time; fleeing, hunting and drinking, all at once.
- **Temper** (words of the kind): `fears` it runs from, `hunts` it kills, `guards` it stands up to. Whoever it guards against within `guard_m` is
  warned: the herd stands, turns to them, rears. After `wildlife.warn_s` of it one member charges, strikes once, and the warning begins anew.
  Going away runs the time down again. No charge without the whole warning, unless they struck first.
- **Struck**, a kind with a `bite` fights back while more than `flees_below` of the struck one's health is left; below it, or without a bite, the herd runs. It forgets after `wildlife.grudge_s`.
- **Blood** (`sf_wildlife_bevy::fight`): a bite takes health off an animal or a `Combatant` (`sf_combat_bevy::harm`; a dodge avoids it). Every `Blow`
  (`sf_interaction_bevy`: swings and shots with their damage) strikes an animal once, a shot only the first on its way.
- **A kill** lies for `wildlife.carcass_s`; its hunter eats for `wildlife.eat_s` and hunts again after `hunger_h`.
- **Growing back** (`losses.rs`): each death is kept by world and herd number with its moment, and forgotten after `wildlife.regrow_days`; a herd
  wakes that much smaller. The one thing saved (`sf/wildlife`).
- **Near only** (`sf_wildlife_bevy`): awake within `wildlife.wake_m`, gone past `wildlife.sleep_m`, at most `wildlife.max_animals`.
- **In a generated world:** `wildlife = "<file>"` in the world's recipe, beside `species`.

## Compared with what is built

- Corrected: a herd walked off as one block; each member now has its own delay (`wildlife.straggle_s`). The longest stand was 20 s; now 60 s, as in 0 A.D.
- Holds: herds from the seed. Veloren draws anew at each load; ours are the same on return, which the row asks for.
- Holds: the whole herd takes fright together. Cataclysm lets it pass from one to the next; to look at when they have voices.
- Taken for B: 0 A.D.'s tempers and Cataclysm's causes as data, as lists of tags in the kind; Veloren's flight by lost health, per kind.
- Missing: the player's armour is not asked by a bite; no sound with the warning; no body to bump into; no loot from a kill.
