# Handoff: `net` (branch `claude/after-net-spike`)

**State, 2026-12-25:** row `net-spike` (N1) is done: decision and design in `superfargoth/docs/specs/net.md`, "Crate decision" and "First build".
Researched: yes (code read and compiled; the web was closed). No code yet: nothing to see or try. CI never ran.

## Next, in this order
1. `sf_net` (no Bevy) with its tests, then `sf_net_bevy`, then feature `net` and level `together` in `sf_sample`; a test with two apps over localhost.
2. Merge into `claude/after` by 18:30 (Bangkok), off by default.
3. The page for the owner (`docs/reviews/sheet-together-2026-12-25.html`): how friends find each other, what is seen of somebody who left, names over heads.
4. N3: replay instead of shift.

## Question for the owner
May `xxhash-rust` (Boost licence, compatible with ours) be added to the exceptions in `deny.toml`? `bevy_replicon` needs it; N4 and N5 want that crate. N2 does not.
