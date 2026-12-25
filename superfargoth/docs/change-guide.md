# Change this file, see that

Seven small changes to the sample, each a text file of its own, and what you see after each. No Rust. The sample's own files stay as they are:
your changes lie in a folder beside the repo, and a file you delete is a change undone. Never written a mod? The
[starter guide](starter-guide.md) builds a room from an empty folder and says what to install first.

## The folder

Make a folder `my-changes` beside the repo's folder, with this file in it:

`my-changes/mod.toml`

```toml
id = "my-changes"
name = "My changes"
version = "0.1.0"
description = "The sample, a little different."

[dependencies]
sample = "0.1"

[content]
assets = ["assets"]
records = ["records/"]
```

Take any of the changes below, in any order. Files are read when the game starts, so quit it (Esc, Quit) and start it again after each,
from the repo's folder:

```sh
cargo run -p sf_sample -- --mod ../my-changes start
```

`patch` means: take what is there and set only this. `kind` and `id` say what is changed, `set` says which of its values.

## Change 1: jump higher

`my-changes/assets/records/jump.ron`

```ron
[
    patch(kind: "sf.tunable", id: "sample.move.jump_height_m", set: { "value": "3.5" }),
]
```

**See:** press Space. You jump 3.5 meters high instead of 1, enough for the tall dark box to the right.

The other numbers of this kind are in `records/tunables.ron`: how fast you walk, run and sprint, gravity, how far the camera is.

## Change 2: a brute that takes more

`my-changes/assets/records/brute.ron`

```ron
[
    patch(kind: "sample.creature", id: "sample/brute", set: { "height": 2.6, "fight.health": 200.0 }),
]
```

**See:** go north, past the ramp and the stairs. The blue one there is taller than before and takes more than three times as many blows.

`fight.health` is the `health` inside `fight`. All creatures and their values are in `records/creatures.ron`.

## Change 3: a thief with more in his pockets

`my-changes/assets/records/pockets.ron`

```ron
[
    patch(kind: "sf.rpg.loot", id: "sample/thief", set: { "entries.blade": (item: "sample/blade") }),
]
```

**See:** search the thief behind the yard in the west once he is dead. Besides the key and the pearl he has a blade.

`blade` is a new name in his list, so it is added. A name that is there already is replaced. All other lists are in `records/loot.ron`.

## Change 4: other words

`my-changes/assets/l10n/en/my-changes.ftl`

```ftl
person-ann = Captain Ann
ann-hello = Stand up straight when you talk to me.
```

**See:** talk to the grey one to the right of where you start. She has a new name and greets you in another way.

The file is called after the `id` in your `mod.toml`. The names on the left are those of the sample's words, in `l10n/en/sample.ftl`.

## Change 5: a new thing in the chest

`my-changes/assets/records/apple.ron`

```ron
[
    define(kind: "sample.item", id: "my/apple", value: (
        name: "Apple",
        interact: "sample/item",
        shape: Box(size: (0.1, 0.1, 0.1)),
        material: Red,
        hold: (0.4, 0.8, 0.25),
    )),
    patch(kind: "sf.rpg.loot", id: "sample/chest", set: { "entries.apple": (item: "my/apple", count: (3, 3)) }),
]
```

**See:** search the chest behind you when you start. There are three apples in it.

`define` makes something new. Begin its `id` with a word of your own (`my/`). `count` is the fewest and the most there can be.

## Change 6: one more person

One file makes a person: who it is, how it looks and what it says.

`my-changes/assets/records/olga.ron`

```ron
[
    define(kind: "sample.person", id: "my/olga", value: (
        name: "Olga",
        interact: "sample/person",
        height: 1.8,
        radius: 0.3,
        material: Orange,
    )),
    define(kind: "sample.body", id: "my/olga", value: (
        model: "models/person.glb",
        graph: "animation/person.animgraph.ron",
        paint: ["M_Main"],
        root: Some("root"),
    )),
    define(kind: "sf.dialogue.rule", id: "olga/hello", value: (
        concept: Greeting,
        criteria: ["speaker.id is my/olga"],
        line: (topic: "greeting", response: "olga-hello"),
    )),
    define(kind: "sf.dialogue.rule", id: "olga/key", value: (
        concept: Greeting,
        criteria: ["speaker.id is my/olga", "player.item.sample/yard_key >= 1"],
        line: (topic: "greeting", response: "olga-key"),
    )),
]
```

Her words are a file too. If you made Change 4, add the two lines to that file instead.

`my-changes/assets/l10n/en/my-changes.ftl`

```ftl
olga-hello = I am new here. One file, and there I was.
olga-key = Is that the key to the yard? Finn is looking for it.
```

Now she needs a place. Copy the sample's level, `superfargoth/crates/sf_sample/base/assets/levels/start.ron`, to
`my-changes/assets/levels/start.ron`: yours is played instead of the sample's. In your copy, put this line under `placed: [`:

```ron
        (id: "my/olga", at: (0.0, 0.0, 5.0), yaw: 180.0),
```

**See:** Olga stands ahead of you when you start. Talk to her, then again once you have the thief's key.

`at` is in meters: x goes east, y up, z south. `yaw` turns her: 0 looks north, 90 west, 180 south.

## Change 7: one more lamp

In the same copy of the level, put this line under `objects: [`:

```ron
        (name: "my-lamp", shape: Box(size: (0.3, 1.5, 0.3)), at: (2.0, 0.0, 5.0), material: White, interact: Some("sample/lamp")),
```

**See:** a white post to the right of the way north. Walk up to it and press E: it lights.

## When something is wrong

The terminal names the file, often with the line and the column; the [starter guide](starter-guide.md#when-it-does-not-start) shows the usual
messages. Three belong to this page. A `patch` for something that is not there:

```text
record file records/brute.ron:2:5: sample.creature record "sample/brut" does not exist and cannot be patched
```

A value that the thing does not have; the ones it has come after it:

```text
record file records/brute.ron:2:5: sample.creature record "sample/brute": unknown field `helth`
```

A person in the level whose file is missing or whose `id` is another:

```text
level start: no item, container, table, person or creature `my/olgo`
```

## Every file and what it is for

The table "What a modder edits" in [sample.md](specs/sample.md) has all of them. The folder they are in is `superfargoth/crates/sf_sample/base/assets/`.
