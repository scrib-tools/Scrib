# `items.check`, 20 s: build plan (read against 70dc6f86a, 2026-12-23)
Tags: [M] measured before (source given), [C] computed or read in code, [G] guess. Nothing was run. S = `superfargoth/crates/sf_physics/src/steps.rs`, K = `.../cook.rs`, H = `.../shape.rs`; R = rapier3d 0.36.1 source.

## Answer
**The row's claim is half right and its cure is the wrong one.** Yes, one world holds everything near any thing of the page [C]. But rapier does not pay for resting neighbours on each tick: a small world saves almost nothing and can change verdicts. The shapes are built anew for every page; that can go with **the same bytes**. Count first, then do that.

## What runs per page (S:480-600)
Pages run side by side, one thread each. A page is 8x8x8 cells or one interior.
1. Reads the page and every item model's `body.cook`.
2. For EVERY static model on the page, near an item or not: reads `collision.cook` and builds a `MeshShape` (S:528-537; H:36: hashes corners and edges, builds a tree). Only then does S:539 ask if it is within 1 m of an item. **Built again on every page that uses the model.**
3. Statics whose box encloses an item get the `support.cook` mesh (S:544), also built per page.
4. One terrain patch per spot (exterior only).
5. `settle` (S:379), ONE world. Lowest first, each thing: a shrunk awake body goes in (S:391), up to 30 ticks, out, then in as Fixed at its placed pose (S:408). It ends early when it fell > 5 cm or after 5 still ticks in a row.
   - Free fall ends after 6 ticks [C]. A resting thing likely 6-15 [G], a restless one 30.
   - Its hulls are built from points twice per thing, up to 8 pieces each (K:126), never shared, even for ten equal bottles.

## Does the size of the world cost?
- Fixed bodies are not in the active set; fixed-fixed pairs are never made; contacts are computed only for the awake body's pairs [C, R `broad_phase_bvh/update.rs`].
- What grows with the page: one full tree refit in the tick after each removal (`must_full_refit`), so once per thing. Average page: 32 things, 24 statics [C]: microseconds out of about 2 ms [G].
- A tick costs hull pieces x near triangles: the same in a small world.

## Where the time goes
- [M, 2026-10-13, ROADMAP archive :773] 1,350 pages, 42,582 things, 32,489 statics; 82 s summed over threads.
- [C] = 1.9 ms per thing. 20 s x 16 threads allows 320 s, 7.5 ms each: unexplained (hot laptop, newer rapier, other bodies, one long page).
- Shapes 30-60 %, ticks the rest [G]. **Not known.**
- **Free number:** the bake already prints `step: built N hit N failed N, run X s summed, wall Y` under `items.check:` (`mw_bake/src/body.rs:418`). X far under 16 x Y: one long page sets the 20 s, slices 1-2 help less.

## Verdict, readers, neighbours
- Product: per thing `hold` + `drop`, `rise`, `shift` (floats, no poses), and `supports`. The game uses only `hold != No` and `supports` (`mw_walkers_bevy/src/physics.rs:865`); the floats only feed reports.
- Stacks: a thing sees only things EARLIER in the order (bottom height, then index), always Fixed at their PLACED pose, whatever their own verdict. So a cup on a floating plate is `No`. There is never a moving neighbour.

## Shortcuts: when is each safe?
| Shortcut | Same verdict only if | Worth it |
|---|---|---|
| Shared built shapes | always: same inputs, same order, same bytes | **yes** |
| Small world | at most one collider pair ever near the thing. With more, pairs come in tree order, another tree gives another solving order, low bits differ, a drop near 5 cm can flip | no |
| Cast finds nothing: `Unsupported` | the shrunk box, grown by 7 cm (engine margins) and swept 6 cm down, meets nobody's box | no: saves 6 contact-free ticks on at most 8 % of things |
| Cast finds ground: `No` | **a hit is not enough** (table edge, slope, leaning, sunk). Needs all: starts free of overlap; under everything it can reach by tipping or sliding, unbroken ground under 5 cm below its lowest corner; that ground flatter than friction holds (26 deg at 0.5) and thick enough not to be passed; nothing else in that space | not now: false on shelves and near edges, where the things are; VERSION up |
| Skip rule-held lights (6 %) | always; reported floats become 0 | not now: most fall in 6 ticks |

## Build
**Slice 0, count (~30 lines).** `ItemsCheckStep` (S:257) gets `Arc<CheckTimes>` (atomics): time in reads, mesh builds, item shapes, settle; ticks; slowest page and its time. One more line in the report. Never in the product.

**Slice 1, static meshes once per bake (~70 lines).**
- S:528: `cx.product_digest(COLLISION_COOK, model)`, then a cache by digest on the step holding `{lo, hi, mesh: CollisionMesh, shape: OnceLock<Option<Arc<MeshShape>>>}`; on a miss `cx.product`. The shape is built only after the zone test (S:539). Same for `SUPPORT_COOK` (S:544).
- Cache: `Decoded<T>` in `mw_bake/src/nav.rs:582` is exactly this (by digest, byte budget, oldest out). Move it to `sf_bake` and use it from both. **nav.rs is being edited right now: wait for that commit.** Size from `TriMesh::total_memory_size`; budget 256 MiB, `// tunables: const (cache capacity)`.
- `product_digest` records the same dependency as `product` (sf_bake lib.rs:205, :234). Insert order stays.
- **Trap:** scaled copies live inside `MeshShape` and today die with the page. Shared, they pile up (rocks of any scale). At the page's end drop the world, then `release_scale` (H:95) for every scale used; a copy another page holds stays.

**Slice 2, item hulls once per model and scale (~35 lines).** `ShapeRef::Built(Arc<BuiltShape>)` (opaque, scale already applied; rapier stays hidden). `settle` keeps a map (shape pointer, scale bits) -> built, for both scales: S:391 shrunk, S:408 placed. The shrink depends only on scale and bounds (S:332), so equal things share. Per page first.

**Slice 3, only if slice 0 says so.** One page dominates: split it into groups of things and statics whose zones touch, one world each, in parallel. That is a small world: VERSION up, verdicts compared on the install first.

## Proof
- `settle` takes its shape builder as a private argument. Test: fresh hulls (old way) against shared ones on every page below, all floats compared by bits.
- Step test with stand-in `world.page`, `collision.cook`, `body.cook` products: two pages with the same models, each with a cold step and both through one step: bytes equal; also with a cache of 1 byte; no scaled copies left after.
- On the laptop, once: `Baker::verify` over all `items.check` keys (sf_bake lib.rs:476) re-runs and compares bit by bit with the stored old products. It has no command: wire it into the `body_report` example.

**Made-up pages** (`cook_tests.rs:128` `mod settle`; some exist). Run them on the OLD code first and pin what it says; expected:
1. stack of three: No x3; a cup on a floating plate: plate Unsupported, cup No.
2. 15 deg slope: No. 40 deg: slides about 20 cm down in 0.5 s [C]: Unsupported.
3. table edge, weight 2 cm inside: No; 2 cm outside: tips off, probably Unsupported [G].
4. floating, 40 cm up: Unsupported. 5. sunk 4 cm into a MESH table: No, `rise` > 0.
6. book leaning on a box, book leaning on nothing: No (topple).
7. thing in a shelf whose collision is one box: No, and listed in `supports`.
8. ten equal bottles, two scales; a scaled static; an eight-piece stool.

**Measurement:** `#[ignore = "measurement: items.check per stage"]`: 8 pages sharing 60 models (400 triangles each, one of 5,000), each 200 statics and 300 things of 40 models, a quarter in 8 pieces; prints time per stage, ticks per thing, slowest page: (a) as today, (b) shared, (c) with 2,000 far statics added: the row's claim as a number.

## VERSION, player, gain
- Slices 0-2: **`version()` stays 6** (S:466), `ITEMS_FORMAT` 2: the bytes are equal. Nobody prepares again; the gain shows on a first bake. One bit differs: stop.
- The player sees only a shorter first preparation. Gain [G]: 20 s -> 9-14 s if all threads are busy, less if one page sets the time.
- Risks: memory, scaled copies, lock waits (build outside the lock).
- For `docs/bugs.md`: "center" in `fell` (S:355) is the model's origin, not its centre.
- Docs: wiki and ledger physics.md, bake.md:112.
