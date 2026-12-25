# Handoff: `net` (branch `claude/after-net-spike`)

**Two people can walk through one yard together and see each other as people who walk, run, jump and stand; the owner has not seen it yet.** Try it on one machine, in two terminals:
`cargo run -p sf_sample --features net -- --host --name Ann`, then `cargo run -p sf_sample --features net -- --join 127.0.0.1 --name Ben`.
On another computer: `--join <address of the first>`; UDP port 24650 has to be open there. **The switch** is the cargo feature `net`, off by default; without it the sample is as before.
**Look for:** does the other one walk and jump smoothly? Does your own body ever twitch? Close Ben's window and start it again: does Ben stand where they were? Do the messages say what happened?
Do the legs fit the way they go? The other one is the sample's figure in a colour of their own (a capsule until it is loaded, or if it is missing). Nobody can swing in a session, and Esc does not stop the game: both on purpose.

**State, 2026-12-25.** N1 and N2 are done. Design and as built: `superfargoth/docs/specs/net.md`, "First build".

## Built
- `sf_net` (no Bevy, no sockets): the rules, twelve tunables `net.*`. `sf_net_bevy`: host, join, leave over UDP (`renet`), off while alone.
- `sf_sample/src/net.rs`, level `together.ron`, words `net-*` in `sample.ftl`. One more level for it needs: a file.
- **Bodies.** A `sample.body` record with `others: true` (`records/bodies.ron`) is worn by the other players, several in turn; one more is a record. `net.rs` gives a `Person`
  an `Other` (which one, colour) and on a guest a `Gait` out of `Shown`; `bodies.rs` drives the clips from `ActionBody` or `Gait`. Figure and clips are in the repo (`models/person.glb`, CC0).
- `sf_coords`: a position from the wire outside the grid is a read error, no panic. `sf_action_bevy`: public set `ListOthers`.

## What ran
- `sf_net` 28 and `sf_net_bevy` 7 (new: two open games on one computer are found over 127.0.0.1, joined from the list, gone when closed; a real network's broadcast nobody has tried).
- Before that, in `sf_net_bevy` 5 and, in `sf_sample` with the feature, the 7 in `net::` (new: each sees the other's legs walk, jump and rest, both sides) and 4 in `bodies::`.
  `pause::` and `start::` green without the feature too. `sf_net` 25, `sf_coords` 10, `sf_save_bevy` 42 and `sf_world` 50 by name, `body_block` 3: before the last merges.
- Clippy `-D warnings` with the feature (without it: before `near.rs`), the census scripts, hakari. `cargo deny check` ok (after slice 2).
- One real run of two processes (Xvfb, software Vulkan), read from the logs only: Ben joined, was killed, came back to the same place, and heard that the line broke when the host
  was killed.
- A second real run, one after the other walking and jumping by sent keys: each side's log had the other's clips at 4.57 m/s, in the air, and at rest again. It ran at ~14 pictures a second,
  with a log line that is not in the commit. At 3 a second the guest saw the host glide (BG-586).
- Not run: CI, two computers, Windows, a rough line (delay, loss) over a socket.

## Known gaps
- BG-586: on a guest a swimmer shows the falling clip; legs stop when poses are late.
- Two builds of the same version number but other code are not told apart; neither is `--set`.
- A player whose program died hears "you are in this game already" until the host's 5 s are over.
- Creatures, items, doors and jobs are not shared: `--host start` works, but each has their own.
- Hosting is IPv4 only. A generated world is refused.

## Next: the owner's answers (25 December, 15:19: A, A, A; spec "First build", "Owner")
Built: the engine's part of 1 (`near.rs` in both crates: `look_near`, `look_away`, `NearGames`, `HostConfig::near`; the sample's open games answer). **No screen uses it yet.**
In this order, each its own commit:
1. **"Join a game" in the sample's main menu.** The engine's window of rows (`sf_ui_screens/src/sheet_screen.rs`) gets an optional line under its list, `field: Option<SheetField { label, button, value }>`, and a message
   `SheetTyped { screen, text }`; copy the field, its press observer and the Up/Down/typing rules of `setup_screen.rs` (`SetupPart::Field`, `on_setup_press`). Down from the last row goes to the field, Up back; an empty list
   begins in it. Rows: "Near by" (name, "1 of 4"; level and address in the detail; keep the focus by `focus_key` when the list changes) and "Played before" (addresses, kept in the
   user folder after `Happened::Joined`, newest first, a handful). Screen record `join` in `records/ui.ron`.
   Way in: `Together` with no `Meeting` at first (`main.rs`: install it whenever the feature is on and `content.stage` is there); a choice sets it, runs `menu.rs` `new_game`, and `begin` (one time only: "New game" later must not join
   again) knocks at `OnEnter(InGame)`. `Refused` or `NoAnswer` after that: back to `AppPhase::Frontend` with the screen open and the words in its `about`. Both sides play the menu's level `start`; another level is refused, in words.
2. **Opening one's game from the pause menu.** `PauseChoice` gets `Others` (word `others`, label "Play together"; `ALL` stays), the record `pause.others` and `offered` in `menu.rs` take it out without the feature. It opens a sheet: who is here,
   "Let others join" / "Close the game to others", for a guest "Leave this game" (`ToFrontEnd`), one's address on this network. If port 24650 is taken: any free one, the list knows it.
3. **A guest's game is not saved:** `SaveGate::refuse` while `Session::Joined`, `allow` after; else leaving writes the visit over "Continue". Not done yet, also not for `--join`.
4. **Names** (3A): `sf_ui_screens/src/name_tags.rs`, `NameTag { text, lift }` on an entity, `NameTagsPlugin<C>` for the camera with `C`; projected as `sf_combat_bevy/src/bar_nodes.rs` does; shown when the look passes within
   `ui.names.look_deg` of the body or it is further than `ui.names.far_m`, fading over `ui.names.fade_s`; under every menu.
5. Research still owed: two more opened sources (spec, "Industry comparison").
6. The owner's look at two walking together; `net.*` by eye. BG-586. N3: replay instead of shift. N4: hits, creatures.

A cloud machine needs `apt-get install libwayland-dev libxkbcommon-dev libasound2-dev libudev-dev` before the sample builds.

## Question for the owner
May `xxhash-rust` (Boost licence, compatible with ours) be added to the exceptions in `deny.toml`? `bevy_replicon` needs it; N4 and N5 want that crate. N2 does not.
