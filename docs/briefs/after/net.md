# Handoff: `net` (branch `claude/after-net-spike`)

**Playing together cannot be tried yet: the rules are there and tested, the connection and the sample's part are not.** No switch, nothing to see, nothing merged into `claude/after`.

**State, 2026-12-25.** Rows N1 (decision) and the first of three slices of N2 are done. Design, corrected by the code: `superfargoth/docs/specs/net.md`, "First build".
The builder stopped there because its context was full (long first reading), not because of a fault.

## Built: `superfargoth/crates/sf_net` (no Bevy, no sockets)
Messages and who may join, the host's queue of a guest's commands, the drawn way of other people, the correction of one's own body, eleven tunables `net.*`.
Also `sf_coords`: a position from the wire that lies outside the grid is a read error now; it was a panic, so any guest could have ended the host's game.

**Tests that ran:** `sf_net` 25 and `sf_coords` 10, all pass; clippy with `-D warnings` on both; the three census scripts; hakari unchanged. CI and `cargo deny` did not run.
Every refusal, lost, late and bursty commands without a lost press, the curve through its poses, a jump, the clock on a rough line, the limited run-on, the shift.
Not tested: anything over a socket, any crate that depends on `sf_coords`.

## Next, in this order
1. **`sf_net_bevy`.** The spec has the systems, their order and the traps. Manifest: bevy_app, bevy_ecs, bevy_log, bevy_math, bevy_time, bevy_transform (as in `sf_action_bevy`), renet and
   renet_netcode `=2.0.1` (new in the root workspace table), sf_action, sf_action_bevy, sf_coords, sf_net, sf_tunables_bevy, workspace-hack. Then `cargo hakari generate`: tried, it adds
   two lines to `workspace-hack`. Test: two `App`s over 127.0.0.1 with port 0: join, walk, positions agree, leave, come back to the same place, refused with other mods.
2. **`sf_sample`, feature `net`** (not default): `--host`, `--join`, `--name`, level `together.ron`, messages for who came, went and why a join failed.
   - The host's body for a guest: `fight::arm` too, or its stamina and its swings differ from the guest's own and it is pulled about; `CharacterId` apart from the player's 1 and the level's 2 and up.
   - Hash the files that decide the game (`records/`, `combat/`, `tactics/`, `animation/`) without `\r`: Windows checkouts differ in line ends. Not words, looks or keys.
   - `pause.rs`: no `Standstill` in a session. `fight.rs` `hold_back` goes by the paused clock, so a click on a menu would swing then: give it the screens' state.
   - Low walls round the level: a fall ends in a death on one side only.
3. Merge into `claude/after`; the test with two processes under Xvfb (it is there; `apt-get install mesa-vulkan-drivers libwayland-dev libasound2-dev libudev-dev libxkbcommon-dev`).
4. Clips on the bodies: not looked at whether a body of the engine can be had without Morrowind's data. `Seen` has speed, ground, move and its age for it.
5. The page for the owner (`docs/reviews/sheet-together-2026-12-25.html`): how friends find each other, what is seen of somebody who left, names over heads. N3: replay instead of shift.

## Question for the owner
May `xxhash-rust` (Boost licence, compatible with ours) be added to the exceptions in `deny.toml`? `bevy_replicon` needs it; N4 and N5 want that crate. N2 does not.
