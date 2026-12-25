# Models with several states

Status: researched 25 December 2026 (lane `mods`), **not built**. Bug BG-592. A window that is lit at night, a plant that looks picked, a lamp that is out: one model, several
looks, and something in the world that picks one.

## Industry comparison

Opened on 25 December 2026, all in OpenMW's `master`.

| What | How |
|---|---|
| Reading | A switch node starts on the child its file names; the node's name says who drives it: `NightDaySwitch`, `HerbalismSwitch` ([loader](https://github.com/OpenMW/openmw/blob/master/components/nifosg/nifloader.cpp), [names](https://github.com/OpenMW/openmw/blob/master/components/misc/constants.hpp)) |
| Day and night | Three states: 0 default, 1 outdoors at night, 2 indoors by day when the weather's sun glare is at least half; a model without that child shows child 0 ([hour](https://github.com/OpenMW/openmw/blob/master/apps/openmw/mwworld/weather.cpp), [enum](https://github.com/OpenMW/openmw/blob/master/apps/openmw/mwworld/weather.hpp), [switch](https://github.com/OpenMW/openmw/blob/master/apps/openmw/mwrender/animation.cpp)) |
| Picked plants | Child 1 when the container has nothing visible left (same file, `harvest`). Activating such a container takes everything instead of opening the window ([container](https://github.com/OpenMW/openmw/blob/master/apps/openmw/mwclass/container.cpp)) |
| Player's choice | Both can be switched off, both are on by default ([settings](https://github.com/OpenMW/openmw/blob/master/docs/source/reference/modding/settings/game.rst)) |

Still to open before the code: one shipped engine beside it (what drives lit windows at a distance matters most: far models must light too).

## Reuse check

- `mw_nif/src/lib.rs:419-430`: the node and its active child are read, the other children are kept and marked not visible. Nothing is lost at reading.
- `mw_bake/src/importer.rs:146`: a model with a switch is known as `Dynamic::Switch`; `:213` leaves out what is not visible, so the other states are not in the prepared data.
- `mw_bake/src/collision.rs:169`: collision walks the first child only, whatever is shown. That stays.

## Design (proposal)

- **Engine:** a prepared model may have named state sets; each state is a list of its meshes. A component on the placed object holds the state per set. Who picks is a
  record: set name, condition (hour range, indoors or outdoors, container empty), state. One more driver = a line in a file.
- **Morrowind's side:** the two node names map to two such records. The names never stand in the engine.
- **Cost:** a state changes with an event (dusk, dawn, a container emptied), never by a check each frame. Models of one state stay in one draw batch.
- **Order:** first day and night (nothing to decide for a player), then picked plants.
- **Tests:** a made-up model with three states under a made-up name; at the hour's edge the state changes once; a missing state shows the first; far and near agree.

## Owner

No answer yet. Day and night follows from the order of 25 December, 17:35 (`docs/briefs/lanes/mods.md` on `claude/orders`, "Windows lit at night"). Picked plants change what a
player does (take at once, or open the plant's window): that needs the page with options first.
