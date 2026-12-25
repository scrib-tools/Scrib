# Checksums of the start, stop and pivot clips (for `moves`)

Read 25 December 2026 with `sha256sum` from `animation packs/generated/pivots1` on the laptop. Answers point 3 of "For the laptop" in `docs/briefs/after/moves-start-stop.md`. The method was checked on `turn.left.90` take 00: same sum as its row in `sources.ron`.

**The four asked for**, ready for the `generated` source in `bevyrrowind/base/animation/sources.ron`; all four are "keep" in the owner's `verdicts.toml`:

```ron
(name: "pivots1/walk.start/act/walk.start.act.ground0.00.bvh", sha256: "6b49e961ac279d79ad125980b42a10e75eb436fd90d85848bfc014cf9c61f173"),
(name: "pivots1/walk.stop.left/act/walk.stop.left.act.ground0.00.bvh", sha256: "0497144949eeeacb35fbec2b790032d6c445874324e43b3ba27d96e15df4795b"),
(name: "pivots1/walk.stop.right/act/walk.stop.right.act.ground0.00.bvh", sha256: "f5f13b5cfefd84f55680d9845d10b7cffb5b96145225e706717eb27507c89b8a"),
(name: "pivots1/walk.pivot.180/act/walk.pivot.180.act.ground0.00.bvh", sha256: "6b91b5d6f034d04aa0deeaf511227d3a93fa884148cfb0202b15b9d1d6a01f86"),
```

**The other takes of the same moves the owner kept**, if one more is wanted:

```ron
(name: "pivots1/walk.start/act/walk.start.act.ground0.01.bvh", sha256: "700f5c6ad5e9603b68c897aff4f71560946535d57cea4c53824d793c25f6e775"),
(name: "pivots1/walk.stop.left/act/walk.stop.left.act.ground0.02.bvh", sha256: "f53dc0bf4eac0268caa432a8eadec649da30380275a8d9e0970c0784b12eb568"),
(name: "pivots1/walk.stop.right/act/walk.stop.right.act.ground0.01.bvh", sha256: "2554967f5a5112603950d1b781f12461bd6d97c36ec21574e907d5d999f25612"),
(name: "pivots1/walk.stop.right/act/walk.stop.right.act.ground0.02.bvh", sha256: "0fd4a855e22288a0df9ca12b3ba47c6564a953185b6cb3350bb05154ff76d4d6"),
(name: "pivots1/walk.pivot.180/act/walk.pivot.180.act.ground0.01.bvh", sha256: "ec6903827d4958e444f46bc0cda295b4c3fdb2b3117ff8fd0c0241521a301893"),
```

Rejected by the owner, do not use: `walk.start` 02, `walk.stop.left` 01, `walk.pivot.180` 02.

Not done: points 1, 2 and 4 of the brief need a bake, cargo or the game.
