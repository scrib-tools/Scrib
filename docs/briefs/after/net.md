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
- On 25 December, before the last merges: `mw_rpg_bevy` whole (856), `sf_sample` whole with the feature (202). By name: `sf_ui_screens` whole, `sf_net_bevy` 7, `sf_sample` with the feature `net::`, `menu::`, `pause::`, `start::`; clippy `-D warnings` with the feature and `mw_rpg_bevy`; the census scripts.
- Earlier: real runs of two processes on one machine, read from the logs only (walking, jumping, coming back; before the menus).
- Not run: CI, two computers, Windows, a rough line (delay, loss) over a socket; nobody has seen the two windows drawn.

## Known gaps
- BG-586: on a guest a swimmer shows the falling clip; legs stop when poses are late.
- Two builds of the same version number but other code are not told apart; neither is `--set`.
- A player whose program died hears "you are in this game already" until the host's 5 s are over.
- Creatures, items, doors and jobs are not shared: `--host start` works, but each has their own.
- Hosting is IPv4 only. A generated world is refused.

## Next: the owner's answers (25 December, 15:19: A, A, A; spec "First build", "Owner")
Built: the engine's part of 1 (`near.rs` in both crates: `look_near`, `look_away`, `NearGames`, `HostConfig::near`; the sample's open games answer). 
Built since (`net/screens.rs`, `SheetField` in `sheet_screen.rs`): 1. "Join a game" in the main menu (near by, played before, a line for the address), 2. "Play together" in the pause
menu (who is here; let others join, close, leave), 3. a visit is never saved (`net.rs`, `visit`). **Try it with the feature `net` and no other word:** New game, Esc, Play together, Let others join; the
second copy: Join a game. On one computer give the second `--name Ben`. **Look for:** does the other game appear in the list? Are the words clear?
Next, each its own commit:
4. **Names** (3A): `sf_ui_screens/src/name_tags.rs`, `NameTag { text, lift }` on an entity, `NameTagsPlugin<C>` for the camera with `C`; projected as `sf_combat_bevy/src/bar_nodes.rs` does; shown when the look passes within
   `ui.names.look_deg` of the body or it is further than `ui.names.far_m`, fading over `ui.names.fade_s`; under every menu.
5. Research still owed: two more opened sources (spec, "Industry comparison").
6. The owner's look at two walking together; `net.*` by eye. BG-586. N3: replay instead of shift. N4: hits, creatures.

A cloud machine needs `apt-get install libwayland-dev libxkbcommon-dev libasound2-dev libudev-dev` before the sample builds.

## Question for the owner
May `xxhash-rust` (Boost licence, compatible with ours) be added to the exceptions in `deny.toml`? `bevy_replicon` needs it; N4 and N5 want that crate. N2 does not.
