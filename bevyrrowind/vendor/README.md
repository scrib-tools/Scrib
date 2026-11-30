# Vendored third-party crates (game side)

Copies of third-party crates the game needs changed, wired with a `[patch]` table in the root `Cargo.toml` and
excluded from the workspace (not ours to lint or test). Game-only: GPL-3.0-only code stays out of `superfargoth/`.
Framework vendored crates live in `superfargoth/vendor/` (its README).

| Crate | Base | Change | Drop when |
|---|---|---|---|
| `delirium` | `crates/delirium` of github.com/ronokopl/delirium-physics-no-game at `cb8ccecd03d8427f43b798a8bcbf6c2fb9c5fa0e` (0.7.0, GPL-3.0-only, `LICENSE`) | **Manifest only** (2026-11-30, UP-1): the `=0.20.0` pins on `bevy_math`, `bevy_transform`, `bevy_tasks`, `bevy_ecs` widened to `0.20` so the workspace takes Bevy 0.20.1; workspace-inherited fields written out; `delirium-data` from the same git rev; `[lints.rust] unused = "allow"` (a path dependency is not lint-capped like a git one, so its upstream warnings would show in every build). `src/` and `examples/` byte-identical to the commit | the fork's manifest allows Bevy 0.20.1 (then bump the `rev` in the root `Cargo.toml` and delete this folder + its `[patch]` table) |

Check a copy is untouched: `diff -r <cargo git checkout>/crates/delirium/src bevyrrowind/vendor/delirium/src`.
Wired: `[patch."https://github.com/ronokopl/delirium-physics-no-game"]`; `cargo tree -i delirium` shows the path.
