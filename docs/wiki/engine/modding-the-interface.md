# Changing the interface with a mod

For people who write mods. Everything here is done with text files, a font and pictures; no programming. The examples
are one made-up mod, "Lantern", and a test loads them from this very page
(`bevyrrowind/crates/mw_boot_bevy/src/modding_page_tests.rs`), so what stands here works as it stands.

## Where a mod goes, and how to switch it on

A mod is one folder inside `mods`, in the game's user data folder:

- Windows: `%LOCALAPPDATA%\bevyrrowind\mods\`
- Linux: `~/.local/share/bevyrrowind/mods/`

In it stands `mod.toml`, which says what the mod is and where its files are.

`mods/lantern/mod.toml`:
```toml
id = "lantern"
name = "Lantern"
version = "1.0.0"
description = "Warm colours and a calmer screen"

[content]
assets = ["assets"]
records = ["records/"]

[ui]
styles = ["ui/lantern/colours.css", "ui/lantern/font.css", "ui/lantern/pause.css"]
```

`assets` is the folder with the mod's files. Every other path, here and in all the files below, starts inside it, with `/`
on Windows too. `records/` means every record file in that folder. `styles` are sheets that lie over the player's theme,
whichever it is; leave out what you do not have.

Switch the mod on with `bevyrrowind mods enable lantern`, off with `bevyrrowind mods disable lantern`. `bevyrrowind mods list`
shows what is there, `bevyrrowind mods report --mod lantern` what is wrong with it. Mods load in the order they were switched
on, and the later one wins. Start the game again after a change.

## Change a colour

The game's colours have names. Give one another value. The names stand in the table `VANILLA_COLORS` of
`bevyrrowind/crates/mw_boot_bevy/src/ui_theme.rs` (`color_normal_over` is `--mw-normal-over`), more in the `:root` blocks of
`bevyrrowind/base/ui/morrowind/theme.css`.

`mods/lantern/assets/ui/lantern/colours.css`:
```css
:root {
    --mw-normal: rgb(240, 196, 120);
}
```

## Change the font

Put the font file (`.ttf` or `.otf`) beside the sheet. An address in a sheet starts with `sf_ui_content://`.

`mods/lantern/assets/ui/lantern/font.css`:
```css
@font-face {
    font-family: "Lantern Hand";
    src: url("sf_ui_content://ui/lantern/LanternHand.ttf");
}

:root {
    font-family: "Lantern Hand";
}
```

## Change how one screen is laid out

Each part of a screen has a class, and the screen's name is the first part of it: `.sf-pause`, `.sf-journal-tab`,
`.sf-options-row`. The game's own sheet, named above, shows most of them. This puts the pause menu at the right edge.

`mods/lantern/assets/ui/lantern/pause.css`:
```css
.sf-pause {
    align-items: flex-end;
}

.sf-pause-column {
    width: 360px;
}
```

## A theme of your own

A theme is a sheet the player picks in Options, Interface, "Interface theme". It is a record and a sheet. With `based_on` the sheet holds only
what differs from that theme. Do not list it under `styles`, or it is always on.

`mods/lantern/assets/records/theme.ron`:
```ron
[
  define(kind: "ui.theme", id: "paper_moon", value: (
    name: "Paper moon",
    stylesheet: "ui/lantern/paper_moon.css",
    based_on: "morrowind",
  )),
]
```

`mods/lantern/assets/ui/lantern/paper_moon.css`:
```css
:root {
    --mw-panel: rgb(24, 28, 44);
}
```

## Frames of your own

The frames of the Golden look are a set of pictures: a folder with pieces under the original's names (`menu_thick_border_top.png`, ...) and a record of kind `ui.frames`
with `name`, `folder`, `prefer` (the highest is the default) and `strip` (the set's `menu_head_block` draws the chosen line). It stands in Options, Interface, "Frames". A piece
you leave out is the game's own. Finer pieces, up to any multiple of the original's thickness, keep the size on the screen. New sets are read at the next start.

## Add a part to the HUD

`shows` is one of `Image` (a picture of the mod), `Text` (a fixed text), `Bar` (`health`, `magicka`, `fatigue`, `breath`) or
`Mark` (`spell`, `level_up`). A bar or mark moves out of its usual place into the new part. `offset` counts inwards from
the anchor, on a screen 1080 high.

`mods/lantern/assets/records/hud.ron`:
```ron
[
  define(kind: "ui.hud_part", id: "hud.lantern", value: (
    label: "Lantern",
    shows: Image("ui/lantern/lantern.png"),
    place: (anchor: TopRight, offset: (0, 60)),
  )),
]
```

## Ship a HUD layout

The player picks it in Options, Interface, "HUD layout". It names only the parts it changes; what the player moved by hand
stays on top. The game's parts are listed in `superfargoth/base/framework/records/hud_parts.ron`.

`mods/lantern/assets/records/layout.ron`:
```ron
[
  define(kind: "ui.hud_layout", id: "by_lamplight", value: (
    label: "By lamplight",
    parts: {
      "hud.lantern": (anchor: BottomRight, scale: 1.5),
      "hud.compass": (anchor: Top, opacity: 0.6),
      "hud.quest": (shown: Never),
    },
  )),
]
```

## A background for the main menu

The lowest `order` that is there wins; the game's own start at 10. The picture must be 1920 wide or more, or the modern main menu
passes it over. `first_found` lets the classic menu show it too. `kind: Video` takes a `.bik` file.

`mods/lantern/assets/records/menu.ron`:
```ron
[
  define(kind: "ui.backdrop", id: "lantern_street", value: (
    kind: Picture, path: "ui/lantern/street.png", order: 1, first_found: true,
  )),
]
```

## Options

A mod cannot add a row to Options yet. What it can do: add choices to those two rows, as above, and
set what a value is until the player chooses. `bevyrrowind tunables --md` lists the names. A name the game has set itself is changed with
`patch` (the report lists that as a conflict, which is fine), any other with `define`. Here the new theme is on from the start, and the moved HUD parts stand further from the edges.

`mods/lantern/assets/records/values.ron`:
```ron
[
  patch(kind: "sf.tunable", id: "ui.theme.active", set: { "value": "paper_moon" }),
  define(kind: "sf.tunable", id: "ui.hud.safe_pct", value: (value: "4.0")),
]
```

## What a mod cannot do today

- **A row in Options.** The game reads its rows (`ui.setting`) from its own files only, so a mod's row is ignored without a word.
  A row that does something when pressed (`kind: Action`) needs Rust besides.
- **Translate its words.** A mod's `.ftl` files are not read. Names and labels are shown as written in the record, in one language.
- **Change one part in another mod's HUD layout.** The dot in `hud.compass` splits the path of a `patch`. Ship a layout of your own.
- **Show something new on the HUD.** A part shows what the game already has; a new bar or mark needs Rust.
- **Add a screen, or change when the world waits.** The game's screens (`ui.screen`) come from its own files.
- **Set fonts, icons or sounds in a theme's record.** `fonts`, `icons` and `sounds` are read by nothing; use `@font-face` in the sheet.

## Specs

`superfargoth/docs/specs/ui.md`, `mods.md`; how it works inside: [UI and menus](ui-and-menus.md), [Content as data](content-as-data.md).
