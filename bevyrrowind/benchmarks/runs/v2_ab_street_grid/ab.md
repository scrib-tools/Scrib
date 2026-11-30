# In-process A/B: `shadow.lamp.v2` on exterior_balmora

- shadow.lamp.v2 A=true B=false: 10 x 5.0 s phases (ABAB), first A+B cycle and 0.50 s per phase discarded, 4 pair(s) kept
- Δ = median over pairs of (B - A); |Δ| < 0.50 ms is noise; hitch = frame > 28.9 ms

| metric | Δ (B - A) | pair min..max | pairs | verdict |
|---|---:|---:|---:|---|
| frame median ms | -0.40 | -0.76..+0.52 | 4 | noise (pairs disagree) |
| frame p99 ms | -0.95 | -1.08..+0.87 | 4 | B faster (pairs disagree) |
| hitches | +0.00 | +0.00..+0.00 | 4 | same |
| main busy ms | -0.25 | -0.46..+0.28 | 4 | noise (pairs disagree) |
| render busy ms | -0.46 | -0.60..+0.08 | 4 | noise (pairs disagree) |
| GPU timed ms | -0.02 | -0.05..+0.05 | 4 | noise (pairs disagree) |

| phase | arm | value | frames | median ms | p99 ms | hitches | main ms | render ms | GPU ms |
|---:|---|---|---:|---:|---:|---:|---:|---:|---:|
| 2 | A | `true` | 397 | 11.38 | 14.75 | 0 | 10.49 | 8.41 | 9.75 |
| 3 | B | `false` | 385 | 11.90 | 15.61 | 0 | 10.78 | 8.49 | 9.80 |
| 4 | A | `true` | 383 | 11.85 | 15.31 | 0 | 10.75 | 8.14 | 9.35 |
| 5 | B | `false` | 408 | 11.10 | 14.47 | 0 | 10.29 | 7.54 | 9.29 |
| 6 | A | `true` | 395 | 11.46 | 15.49 | 0 | 10.54 | 7.98 | 9.31 |
| 7 | B | `false` | 407 | 11.18 | 14.43 | 0 | 10.29 | 7.58 | 9.29 |
| 8 | A | `true` | 381 | 11.82 | 16.63 | 0 | 10.70 | 8.25 | 9.31 |
| 9 | B | `false` | 399 | 11.30 | 15.55 | 0 | 10.44 | 7.72 | 9.28 |
