# Handoff: `net` (branch `claude/after-net-spike`)

**Two people can walk through one yard together; nobody has seen it yet.** Try it on one machine, in two terminals:
`cargo run -p sf_sample --features net -- --host --name Ann`, then `cargo run -p sf_sample --features net -- --join 127.0.0.1 --name Ben`.
On another computer: `--join <address of the first>`; UDP port 24650 has to be open there. **The switch** is the cargo feature `net`, off by default; without it the sample is as before.
**Look for:** does the other one walk and jump smoothly? Does your own body ever twitch? Close Ben's window and start it again: does Ben stand where they were? Do the messages say what happened?
The other one is a coloured capsule without clips. Nobody can swing in a session, and Esc does not stop the game: both on purpose.

**State, 2026-12-25.** N1 and N2 are done. Design and as built: `superfargoth/docs/specs/net.md`, "First build".

## Built
- `sf_net` (no Bevy, no sockets): the rules, twelve tunables `net.*`. `sf_net_bevy`: host, join, leave over UDP (`renet`), off while alone.
- `sf_sample/src/net.rs`, level `together.ron`, words `net-*` in `sample.ftl`. One more level for it needs: a file.
- `sf_coords`: a position from the wire outside the grid is a read error, no panic. `sf_action_bevy`: public set `ListOthers`.

## What ran
- `sf_net_bevy` 5 and, in `sf_sample` with the feature, the 6 in `net::` (walk, jump, see each other, leave, come back, other mod named, no pause, no swing), all green on the merge.
  `pause::` and `start::` green without the feature too. `sf_net` 25, `sf_coords` 10, `sf_save_bevy` 42 and `sf_world` 50 by name, `body_block` 3: before the last merges.
- Clippy `-D warnings` with and without the feature, the census scripts, hakari. `cargo deny check` ok (after slice 2).
- One real run of two processes (Xvfb, software Vulkan), read from the logs only: Ben joined, was killed, came back to the same place, and heard that the line broke when the host
  was killed. **Nobody walked in that run**; walking between two games is tested in one process only.
- Not run: CI, two computers, Windows, a rough line (delay, loss) over a socket.

## Known gaps
- Two builds of the same version number but other code are not told apart; neither is `--set`.
- A player whose program died hears "you are in this game already" until the host's 5 s are over.
- Creatures, items, doors and jobs are not shared: `--host start` works, but each has their own.
- Hosting is IPv4 only. A generated world is refused.

## Next
1. The owner's look. Then `net.*` by eye: all values are guesses.
2. **Clips on the bodies.** `sf_character_bevy` draws a person from a recipe, but only through a game's `CharacterContent`, and the sample has none. Bodies without Morrowind's
   data are in the repo (`bevyrrowind/assets/animation/quaternius/UAL1_RM.glb`, `UAL2_RM.glb`), in the game's half. Missing: such an adapter for one rig file in the engine or the
   sample, and which clip goes with `Shown` (it has speed, ground, move and its age). Looked at for minutes only.
3. The page for the owner (`docs/reviews/sheet-together-2026-12-25.html`): how friends find each other, what is seen of somebody who left, names over heads.
4. N3: replay instead of shift. N4: hits, creatures.

## Question for the owner
May `xxhash-rust` (Boost licence, compatible with ours) be added to the exceptions in `deny.toml`? `bevy_replicon` needs it; N4 and N5 want that crate. N2 does not.
