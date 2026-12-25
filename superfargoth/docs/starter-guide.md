# Starter guide: your own room, in text files

You start with an empty folder and end with a room, a teapot to pick up and someone to talk to. You write six small text
files and no Rust. They are played by the sample, a plain game of grey boxes: it brings the character, the camera, the keys and the
menus, your folder brings the place, the things and the people.

## Before you start

- Install [Rust](https://rustup.rs). On Linux also [the packages Bevy needs](https://github.com/bevyengine/bevy/blob/v0.20.0/docs/linux_dependencies.md).
- Get this repo and open a terminal in its folder. The first run builds the engine, which takes many minutes; later ones start quickly.
- Make an empty folder `tea-room` beside the repo's folder. Every path below that starts with `tea-room/` is in it. Make the
  folders in between as you need them, and save every file as plain text (UTF-8).

You will run the same command after every step, from the repo's folder:

```sh
cargo run -p sf_sample -- --mod ../tea-room start
```

`--mod` names your folder, `start` the level to go into. Files are read when the game starts: close it (Esc, Quit) and run it
again to see a change. You walk with W, A, S and D, look with the mouse and use things with E. A pad works too.

Most files end in `.ron`: names and values in brackets, a comma after each, words in quotes, `//` before a note to yourself.

## Step 1: a floor to stand on

Two files. The first says that this folder is a mod, what it is called and where its files are:

`tea-room/mod.toml`

```toml
id = "tea-room"
name = "The tea room"
version = "0.1.0"
description = "A room, a teapot and Mira."

[dependencies]
sample = "0.1"

[content]
assets = ["assets"]
records = ["records/"]
```

`id` is a short name in small letters. `sample` is the game you build on: whatever you do not write yourself comes from there.

The second is the level. Sizes and places are in meters: `at: (x, y, z)`, where x goes east, y up and z south.

`tea-room/assets/levels/start.ron`

```ron
(
    name: "start",
    hour: 10.0,
    cameras: [(name: "overview", eye: (10.0, 8.0, 12.0), target: (0.0, 0.0, 0.0))],
    spawns: [(name: "start", at: (0.0, 0.0, 8.0))],
    objects: [
        (name: "floor", shape: Ground(size: (30.0, 30.0)), at: (0.0, 0.0, 0.0)),
    ],
)
```

- `hour` is the time of day. At 10 the sun is up, so you can see.
- `spawns`: the character starts at the one called `start`, and faces north.
- `cameras`: every level has to name one. The sample does not use it, you look over the character's shoulder.

**Run it.** You stand on a bare floor. Walk off its edge and you die and come back, which is right. The terminal says that `records/`
has no files yet; that is right too.

## Step 2: walls and a way in

Replace the level by this one. The new lines are the walls: five boxes, with a gap between the two at the front.

`tea-room/assets/levels/start.ron`

```ron
(
    name: "start",
    hour: 10.0,
    cameras: [(name: "overview", eye: (10.0, 8.0, 12.0), target: (0.0, 0.0, 0.0))],
    spawns: [(name: "start", at: (0.0, 0.0, 8.0))],
    objects: [
        (name: "floor", shape: Ground(size: (30.0, 30.0)), at: (0.0, 0.0, 0.0)),
        (name: "back", shape: Box(size: (8.0, 2.5, 0.2)), at: (0.0, 0.0, -4.0), material: Grey),
        (name: "left", shape: Box(size: (0.2, 2.5, 8.0)), at: (-4.0, 0.0, 0.0), material: Grey),
        (name: "right", shape: Box(size: (0.2, 2.5, 8.0)), at: (4.0, 0.0, 0.0), material: Grey),
        (name: "front-left", shape: Box(size: (3.0, 2.5, 0.2)), at: (-2.5, 0.0, 4.0), material: Grey),
        (name: "front-right", shape: Box(size: (3.0, 2.5, 0.2)), at: (2.5, 0.0, 4.0), material: Grey),
    ],
)
```

- `size` is how wide (x), how high (y) and how deep (z) a box is, `at` the middle of its underside.
- `material` is a colour: `Grey`, `Dark`, `White`, `Orange`, `Yellow`, `Green`, `Blue`, `Red` or `Purple`.
- There is no roof, so the sun lights the room.

**Run it.** Walk ahead with W, through the gap and into the room.

## Step 3: something to pick up

A thing is written down once, as a *record*, and then placed wherever you want it. First the record:

`tea-room/assets/records/items.ron`

```ron
[
    define(kind: "sample.item", id: "tea/teapot", value: (
        name: "Teapot",
        interact: "sample/item",
        shape: Box(size: (0.25, 0.2, 0.2)),
        material: Blue,
        hold: (0.4, 0.8, 0.25),
    )),
]
```

- `id` is what other files call it. Begin yours with a word of your own (`tea/`), so that they never clash with others.
- `interact: "sample/item"` makes it something one can pick up.
- `hold` is where it is carried: how far to the right, up and ahead of the feet.

Then the level, with a table (a box like the others) and a new list, `placed`:

`tea-room/assets/levels/start.ron`

```ron
(
    name: "start",
    hour: 10.0,
    cameras: [(name: "overview", eye: (10.0, 8.0, 12.0), target: (0.0, 0.0, 0.0))],
    spawns: [(name: "start", at: (0.0, 0.0, 8.0))],
    placed: [
        (id: "tea/teapot", at: (0.0, 0.8, 0.2)),
    ],
    objects: [
        (name: "floor", shape: Ground(size: (30.0, 30.0)), at: (0.0, 0.0, 0.0)),
        (name: "back", shape: Box(size: (8.0, 2.5, 0.2)), at: (0.0, 0.0, -4.0), material: Grey),
        (name: "left", shape: Box(size: (0.2, 2.5, 8.0)), at: (-4.0, 0.0, 0.0), material: Grey),
        (name: "right", shape: Box(size: (0.2, 2.5, 8.0)), at: (4.0, 0.0, 0.0), material: Grey),
        (name: "front-left", shape: Box(size: (3.0, 2.5, 0.2)), at: (-2.5, 0.0, 4.0), material: Grey),
        (name: "front-right", shape: Box(size: (3.0, 2.5, 0.2)), at: (2.5, 0.0, 4.0), material: Grey),
        (name: "table", shape: Box(size: (1.2, 0.8, 0.8)), at: (0.0, 0.0, 0.0), material: Orange),
    ],
)
```

The table is 0.8 high, so the teapot is at 0.8 up.

**Run it.** Walk up to the table: "Pick up Teapot" appears. Press E, then I to see what you have. Choose the teapot there to hold it.

## Step 4: someone to meet

A person is a record too:

`tea-room/assets/records/people.ron`

```ron
[
    define(kind: "sample.person", id: "tea/mira", value: (
        name: "Mira",
        interact: "sample/person",
        height: 1.7,
        radius: 0.3,
        material: Green,
    )),
]
```

and one more line under `placed`:

`tea-room/assets/levels/start.ron`

```ron
(
    name: "start",
    hour: 10.0,
    cameras: [(name: "overview", eye: (10.0, 8.0, 12.0), target: (0.0, 0.0, 0.0))],
    spawns: [(name: "start", at: (0.0, 0.0, 8.0))],
    placed: [
        (id: "tea/teapot", at: (0.0, 0.8, 0.2)),
        (id: "tea/mira", at: (2.8, 0.0, 0.8), yaw: 90.0),
    ],
    objects: [
        (name: "floor", shape: Ground(size: (30.0, 30.0)), at: (0.0, 0.0, 0.0)),
        (name: "back", shape: Box(size: (8.0, 2.5, 0.2)), at: (0.0, 0.0, -4.0), material: Grey),
        (name: "left", shape: Box(size: (0.2, 2.5, 8.0)), at: (-4.0, 0.0, 0.0), material: Grey),
        (name: "right", shape: Box(size: (0.2, 2.5, 8.0)), at: (4.0, 0.0, 0.0), material: Grey),
        (name: "front-left", shape: Box(size: (3.0, 2.5, 0.2)), at: (-2.5, 0.0, 4.0), material: Grey),
        (name: "front-right", shape: Box(size: (3.0, 2.5, 0.2)), at: (2.5, 0.0, 4.0), material: Grey),
        (name: "table", shape: Box(size: (1.2, 0.8, 0.8)), at: (0.0, 0.0, 0.0), material: Orange),
    ],
)
```

`yaw` turns something on the spot, in degrees: 0 looks north, 90 west, 180 south.

**Run it.** Mira stands to the right of the table and turns to you when you talk to her, but has nothing to say yet.

## Step 5: something to say

What people say comes in two files. One has the rules, who says what and when:

`tea-room/assets/records/talk.ron`

```ron
[
    define(kind: "sf.dialogue.rule", id: "mira/hello", value: (
        concept: Greeting,
        criteria: ["speaker.id is tea/mira"],
        line: (topic: "greeting", response: "mira-hello"),
    )),
    define(kind: "sf.dialogue.rule", id: "mira/found", value: (
        concept: Greeting,
        criteria: ["speaker.id is tea/mira", "player.item.tea/teapot >= 1"],
        line: (topic: "greeting", response: "mira-found"),
    )),
]
```

- `concept: Greeting` is what someone says first when you talk to them.
- `criteria` is what has to be true. If several rules fit, the one that asks for the most is said: the second, once you have the teapot.
- `response` is the name of the words, which are in the other file. That one is called after the `id` in your `mod.toml`:

`tea-room/assets/l10n/en/tea-room.ftl`

```ftl
menu-title = The tea room
mira-hello = Hello. Have you seen my teapot? It must be on the table.
mira-found = You found it! Now we can have tea.
```

`menu-title` is there already in the sample. Yours takes its place.

**Run it.** Talk to Mira, close the window with Esc, pick up the teapot and talk to her again.

Now leave out `start`, and it is a game of its own: it opens on its main menu, with your title. It keeps its saves apart from the sample's.

```sh
cargo run -p sf_sample -- --mod ../tea-room
```

## When it does not start

The terminal says which file or record is wrong, often with the line and the column. Some messages and what they mean:

A name in the level that no record has. Compare it with the `id` in your record files, letter by letter:

```text
level start: no item, container, table, person or creature `tea/teepot`
```

A comma or a bracket is missing, just before this place (line 8, column 9):

```text
levels/start.ron: 8:9: Expected comma
```

A word that the format does not have; the ones it knows come after it:

```text
record file records/items.ron:6:9: sample.item record "tea/teapot": Unexpected field named `colour`
```

A line for someone who does not exist:

```text
mira/hello: nobody is `tea/mirra`
```

The file with the words has the wrong name:

```text
l10n/en/words.ftl [tea-room]: ignored: a mod's Fluent file is `l10n/en/tea-room.ftl`
```

If someone says `mira-hello` instead of the words, that name is not in the file with the words. If your level is not there but the
sample's, look at the name and the folder of your `start.ron`.

## Where to go on

Seven small changes to the sample itself, and what you see after each: [change-guide.md](change-guide.md).

The sample is made of the same kind of files, with notes in them. Look there, and copy what you like into files of your own, with an
`id` of your own. They are in `superfargoth/crates/sf_sample/base/assets/`:

| You want | Look at |
|---|---|
| a topic to ask about | `records/people.ron`, the rule `ann/door` |
| a choice that takes something and gives something | `records/people.ron`, from `ann/stone` to `ann/fine` |
| a creature to fight | `records/creatures.ron`, and `sample/brute` under `placed` in `levels/start.ron` |
| a chest to search, and what is in it | `records/containers.ron` and `records/loot.ron`, and `sample/chest` under `placed` in `levels/start.ron` |
| a job with a reward | `records/jobs.ron` |
| a quest with two people, a foe and a locked door | `records/yard.ron`, all of it in one file, and the lines with `yard` in `levels/start.ron` |
| a choice between two people, which both remember | `records/yard.ron`, the rules `yard/free`, `yard/lie` and those of `gwen/` |
| a door that needs a key | `sample/yard_door` in `records/yard.ron` |
| a lamp, a door, stairs, a ramp | `levels/start.ron` |
| faster running, higher jumps | `records/tunables.ron` |
| another level | one more file in `levels/`; run it by its name instead of `start` |

All files and what each is for: [sample.md](specs/sample.md) "What a modder edits". Everything a level can have:
[test-levels.md](specs/test-levels.md) "Format". Everything a rule can ask and do: [dialogue-rules.md](specs/dialogue-rules.md).
