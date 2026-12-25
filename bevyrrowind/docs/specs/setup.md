# The first start: a setup screen inside the game

Status: being built (2026-12-23, lane menu), headless only: a start without a command opens the screen when something is to be prepared (`apps/bevyrrowind/src/main.rs` `start`, `setup_window.rs`), and "Prepare the world again" in the main menu's Options leads back to it. Decided by the owner 2026-12-23: inside the game, no launcher; while it
prepares the player sees progress and nothing else; no character making there. Downloads, licences and mod list import are
a later part (below, "Later"). Related: bake.md "What bakes when", mods.md ("Mods directory and profiles"), menus.md.

## What the player gets

1. No prepared data: this screen instead of the menu. Folder found: it is shown, one button starts. Not found: where it looked;
   a folder is picked in the screen's own list, typed, or dropped on the window. A wrong one is refused with the reason; one that
   only lacks an archive is taken, and the page says what is not in it. The choice
   is kept in the user data folder and used by every later start and command (after `--morrowind` and `BEVYRROWIND_MORROWIND`).
2. One bar, the step in plain words, the time left, computed from what was done and how long it took. No text names a number of minutes.
3. A failure says what failed and offers another try; what is finished stays. When the data is usable all the same, the game can start.
4. Stopping or closing is safe at any moment: products are written whole or not at all, and the next start finds the finished ones.
5. Nothing changed: straight to the menu. Changed content whose older data the game can run with: also straight to the menu (since 2026-12-24, BG-546: the
   fingerprint counts the game's own files, so every update stopped the player). When a mod alone can be told apart from an update, a mod added or removed gets the same screen, only what changed is
   made; the older data can be used as it is. Main menu, Options, Gameplay: "Prepare the world again" (`mw_exterior_bevy` `prepare_again.rs`): the game ends and starts
   again with `--setup again`. Not in the pause menu, nor in a run with a command. A product whose file is damaged in place is not noticed
   (`sf_bake` looks for the file, not at its content), so the words promise only what is missing or made from other files.

## Design

- **Steps are records** (`ui.setup_step`): a check, an action, required or not. Two kinds. `Folder(holds: [...], expects: [...])`: right when it
  holds one of `holds`. What it lacks of `expects` (an archive beside its content file) is told and never refused (decided by the agents 2026-12-23): only the work knows whether
  the folder serves without it. Its files may lie unpacked, or `Morrowind.ini` may not list it; such a copy plays, and prepared it goes straight to the menu, without a word. A half-copied one reads what is missing
  before it prepares, and again if that fails. A folder without `Morrowind.esm` is what `mw_install` does not open either. `Work(run, stages)`: a verb the game registers in Rust, with its stages, their words and their weights in the file. One more
  step over an existing verb, or one more folder, is a file.
- **Which folder:** one the host was given (command line, environment) first, and a wrong one is refused, not passed over; then the
  player's own choice; then the places a game is usually in. Only what the player chose is remembered, as a full path.
- **Failed or stopped work stays unfinished** (`SetupChoices.begun`) until a run ends well, even when its check says done: a bake
  saves its data before it reports what failed. The next start offers to go on or to start with what there is. After a failure another folder can be taken.
- **A failure the player read and started with is not asked for again** (decided by the agents, owner to confirm): `SetupChoices.accepted` keeps the
  content's fingerprint. Other content, or "Prepare again", asks again; leaving the program on the failure page is no answer.
- **The check** (`mw_boot_bevy` `first_start.rs`): the profile's stored fingerprint against the content's, and the world index and terrain the game does not open
  without. The content it read is handed on, not read twice. A line more in `Morrowind.ini` is another profile name: "changed" too, but the older data cannot be used.
  Nor can data another version of the game made in a format this one does not read (`mw_bake/src/formats.rs` `READ`: one product of each kind is
  read, about ten files), whatever the content says (BG-590).
- **No records of steps, or some that do not read, is an error the player reads**, never "everything is ready".
- **Read before any game data exists**, so from the base folders, not through a profile. A mod cannot change them on a first start.
- **Progress** (`sf_ui` `Progress`): the worker says begin, count, end and asks whether to stop. Time left = weight left x (seconds spent / weight
  done); parts that were ready count in neither, and then the text says "at most", since more may be ready.
- **Parts of the work** (2026-12-24, for the start page; `sf_ui` `setup_parts.rs`): data beside the stages of a `Work` step: the work it is made of, the kinds of
  product it owns, whether the game starts without it and what is missing then. A part that ended before a stop reads ready at the next start as long as the content is the same
  (`SetupVerbs::made_from`); other content makes every part read "to check". A failure stays on its part until that part runs again.
- **The game's parts** (2026-12-24, `setup_steps.ron` `parts`, `mw_boot_bevy` `parts.rs`): eleven, in the order they begin. The bake says when each work runs and tells each failure as it is found, all
  of them; a model that is not in the content is no failure, as in the bake's own report. Distant land, the map and the rivers can wait (`mw_bake::early::LATER`). The rock libraries count to the distant
  land: only generated worlds read them. Sizes are the lengths of the stored files, read from the folders' listing at every start: 0.11 s for 100,000 small files on a Linux machine with four threads, the
  files just written (`cargo test -p sf_bake measure_the_sizes -- --ignored --nocapture`); not measured on Windows. The solved waters lie beside the store and are not in the size of theirs.
- **The start page** (2026-12-24, `sf_ui_screens` `start_page.rs`): Play has the focus while the game can start as it is, else Prepare. With both possible (a mod
  was switched, a part that can wait is missing) both are there. Details lists the parts with their buttons; none of them while work runs. A failed part shows each cause once, three at most.
  Mods: the lower one wins; a switch or a move only asks the host, Save writes. A mod that is off shows nothing wrong. Nothing can be changed while work runs, since it read the mods as they were.
- **The start page over the real work** (2026-12-24, `sf_ui_screens` `start_run.rs`, `start_mod_host.rs`): the checks run off the frame, so the page is there at once and says that it
  looks. Play writes nothing: what failed or is missing is on the page again next time. Save writes the mods into the profile of this start and nothing else, then everything is checked again. "Save and play" prepares
  first when that check finds work (decided by the agents, as the order's row 4 asks for Hookshot's way). A profile that does not read locks the mods page and is never written. The writer keeps settings, bindings and
  limits, but no comments. Another game folder can be taken from Details at any time but while work runs or folders are looked at; switches and moves not saved yet stay.
- **The switch** (2026-12-24, `ui.setup.start_page`, off until the owner passed the page): on, every start without a command opens the start page in place of this screen, "Prepare the world again" too. `--setup page` opens it
  once with the switch off. Play starts the program again with `--setup skip`, so the page never comes twice. Read before the game's app exists: the base records' value, then the player's `tunables.toml`; a mod cannot turn it
  on. A file that does not read turns nothing on, and the game tells of it as before. The mods shown are those of the profile this start selected, and Save writes that file alone.
- **An own small app**, run before the game's: the game's app is built from the finished data (index, terrain, records), and one process can
  hold only one window event loop. So when all is ready the program **starts itself again** with the same arguments and
  ends; the menu opens. Not the seamless change the owner asked for first; they allowed this if it proves too large.
- **No native folder dialog**: a pad cannot use one, and screens are full screen (owner's rule).
- **Stopping inside a stage**: the bake's `Inputs` refuse with an I/O error once a stop is asked (`mw_boot_bevy` `prepare.rs` `Gate`).
  sf_bake never keeps an I/O error as a result, but some steps swallow a product's error and would be kept without it (`sf_physics`
  `steps.rs` items check and settle, `sf_lod` `bake.rs` clusters). So only the models stop on the way. The two
  phases after them (`places`, `distance`) are chains side by side (`side_by_side`): once a stop is asked no chain begins, one of several steps
  gives up between two, and what runs ends. Behind the start point (`mw_bake::early`) the game can be started without the rest. While it stops, the player can leave.
- Framework: `sf_ui` (`progress.rs`, `setup.rs`), `sf_ui_screens` (`setup_screen.rs`). Morrowind: the records (`base/records/setup_steps.ron`), the texts (Fluent), the verb over
  `mw_boot_bevy::bake::run` and the restart's arguments (`first_start.rs`), the app without its window (`setup_app.rs`), the folders `mw_install` looks at.

## Open

- A renderer that does not start: no screen can say so; the crash report and the command line are what is left.
- Weights of the stages are guesses until a full run is timed; the estimate corrects itself while it runs.
- A new version of a step's code does not change the fingerprint, so the start check misses it (bake.md gap 7).

# Later: downloads and mod lists (draft of 2026-10-26, not part of the first start)

## Industry practice

| Reference | What it does | What we take |
|---|---|---|
| OpenMW launcher + installation wizard | finds or installs the Morrowind data, imports `Morrowind.ini`, manages content files and data paths | install detection and ini import (we already have `mw_install`), content list UI |
| Wabbajack | installs whole mod lists from a manifest of sources + hashes; downloads directly where allowed, opens the page and waits for the user's manual download where not (non-premium Nexus), then verifies by hash | **the download model**: a manifest of sources with hashes, two download kinds, watch the Downloads folder |
| Mod Organizer 2 | profiles, virtual file system over a mods folder | mod list import format (`modlist.txt`, `plugins.txt`); our VFS is `sf_vfs` |
| Steam / console first run | shader and cache builds with a progress screen before the menu | bake progress screen, resumable |

## Design (draft)

- **Sources manifest** (extends `bevyrrowind/base/animation/sources.ron` into a general one): per source its licence,
  official page, expected files, SHA-256, size, and a download kind:
  - `Direct(url)`: the licence allows fetching the original file (e.g. GitHub releases, Zenodo). One click: download,
    verify hash, unpack into the library folder.
  - `Guided(page)`: the site needs the user's own click (itch.io pay-what-you-want pages, Mixamo with an Adobe account,
    NVIDIA's DLSS terms). The screen opens the page, watches the Downloads folder, and imports the file when one with
    the right hash appears.
  - `Manual`: the user points at a file or folder they already have.
- **Licences are shown before every download**, with "redistributable" or "bring your own" labels. Nothing we bake from
  a non-redistributable source ever leaves the player's machine (animation-sources.md principle 3).
- **Mod list import:** `Morrowind.ini` (built in `mw_install`), `openmw.cfg` content and data lines, MO2 profile
  (`modlist.txt` / `plugins.txt`) mapped onto our mods directory and profiles (mods.md).

## Open questions

1. DLSS: which NVIDIA files may a player fetch directly, and from where (NGX runtime DLL vs SDK)? Today `sdk/` is never
   redistributed and DLSS is a separate plugin package.
2. Direct downloads from GitHub for LaFAN1: allowed (CC BY-NC-ND permits sharing unmodified copies); confirm per source.
3. Where the library folder lives for players (today `BEVYRROWIND_ANIM_SOURCES`, else `<repo>/animation packs`).
