# Handoff: `net` (branch `claude/after-net-spike`)

**Playing together cannot be tried yet: the rules and the connection are there and tested, the sample's part is not.** No switch, nothing to see.

**State, 2026-12-25.** N1 (decision) and two of three slices of N2 are done. Design, corrected by the code: `superfargoth/docs/specs/net.md`, "First build".

## Built
- `superfargoth/crates/sf_net` (no Bevy, no sockets): messages and who may join, the host's queue of a guest's commands, the drawn way of others, the correction of one's own body, twelve tunables `net.*`.
- `superfargoth/crates/sf_net_bevy`: host, join, leave over UDP (`renet`), all systems off while alone.
- `sf_coords`: a position from the wire outside the grid is a read error now, no panic. `sf_action_bevy`: public set `ListOthers`.

**Tests that ran:** `sf_net_bevy` 5 (two and three games in one process: walk, see each other, leave, come back to the same place, host closes, host falls silent, nobody there, other
files refused by name), `sf_net` 25, `sf_coords` 10; clippy `-D warnings` on `sf_net`, `sf_net_bevy`, `sf_action_bevy`, `sf_physics_bevy`; three census scripts; hakari. CI never ran.

## Next
`sf_sample`, feature `net`; then the merge into `claude/after`.

## Question for the owner
May `xxhash-rust` (Boost licence, compatible with ours) be added to the exceptions in `deny.toml`? `bevy_replicon` needs it; N4 and N5 want that crate. N2 does not.
