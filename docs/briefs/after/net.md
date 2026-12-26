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

## What ran
- On 25 December, evening: `sf_ui_screens` whole (499), `sf_sample` with the feature `net::`, `dev::`, `menu::`, `pause::`; clippy `-D warnings` of both with the feature; the census scripts.
- Real runs of two processes were read from the logs only, before the menus and the names.
- Not run: CI, two computers, Windows, a rough line (delay, loss) over a socket; nobody has seen the two windows drawn.

## Known gaps
- BG-586 (b): on a guest the others' legs stop for as long as poses are late. (a), the swimmer who seemed to fall, is repaired on this branch; `docs/bugs.md` still lists it.
- Two builds of the same version number but other code are not told apart; neither is `--set`.
- A player whose program died hears "you are in this game already" until the host's 5 s are over.
- Creatures, items, doors and jobs are not shared: `--host start` works, but each has their own.
- Hosting is IPv4 only. A generated world is refused.

## Next: the owner's answers (25 December, 15:19: A, A, A; spec "First build", "Owner")
Built: 1. "Join a game" in the main menu, 2. "Play together" in the pause menu, 3. a visit is never saved (`net/screens.rs`, `net.rs`). **Try it with the feature `net` and no other word:** New game, Esc,
Play together, Let others join; the second copy: Join a game. On one computer give the second `--name Ben`. **Look for:** is the other game in the list? Are the words clear?
4. **Names** (3A, `sf_ui_screens/src/name_tags.rs`, `NameTag` + `NameTagsPlugin<C>`): over whom one looks at, a moment longer, and over whoever is further than 30 m; five tunables `ui.names.*`,
   in the sample's dev panel. **Look for:** does Ben's name come when Ann looks at him and go soon after? Is it readable, at the right height, far enough off when he is far?
   Walls do not hide it (as in Luanti, Veloren, Xonotic): right? Two names in one line cover each other.
5. **Who swims** (BG-586 (a)): `Pose` and `Seen` say it (`swims`), `PROTOCOL` is 2, the level `pool` has a second start. **On `claude/after-net-spike` only, not in `claude/after`**: it came after the
   last cut. Try it: both commands above with the word `pool` at the end; let one swim. **Look for:** does the other one swim, not fall, at the top and under water?
   Ran, 25 December 21:53: `sf_net` (28) and `sf_net_bevy` (8) whole, `sf_sample` `net::` (10) and `pool::` (9), clippy with the feature. Not run: CI, `cargo hakari` (`sf_controller` is now a normal
   dependency of `sf_net_bevy`), the two windows. Merges clean with `claude/after` a4edcdfbe or later: merging it is the next step.
Next, each its own commit:
6. The owner's look at two walking together; `net.*` by eye. BG-586 (b). N3: replay instead of shift. N4: hits, creatures.

A cloud machine needs `apt-get install libwayland-dev libxkbcommon-dev libasound2-dev libudev-dev` before the sample builds.

## Question for the owner
May `xxhash-rust` (Boost licence, compatible with ours) be added to the exceptions in `deny.toml`? `bevy_replicon` needs it; N4 and N5 want that crate. N2 does not.
