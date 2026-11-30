# In-process A/B: `shadow.lamp.v2` on exterior_balmora

- shadow.lamp.v2 A=true B=false: 10 x 5.0 s phases (ABAB), first A+B cycle and 0.50 s per phase discarded, 4 pair(s) kept
- Δ = median over pairs of (B - A); |Δ| < 0.50 ms is noise; hitch = frame > 28.9 ms

| metric | Δ (B - A) | pair min..max | pairs | verdict |
|---|---:|---:|---:|---|
| frame median ms | -0.42 | -0.51..-0.34 | 4 | noise |
| frame p99 ms | -0.33 | -1.17..+0.33 | 4 | noise (pairs disagree) |
| hitches | +0.00 | +0.00..+0.00 | 4 | same |
| main busy ms | -0.38 | -0.40..-0.34 | 4 | noise |
| render busy ms | -0.41 | -0.49..-0.12 | 4 | noise |
| GPU timed ms | -0.21 | -0.43..-0.05 | 4 | noise |

| phase | arm | value | frames | median ms | p99 ms | hitches | main ms | render ms | GPU ms |
|---:|---|---|---:|---:|---:|---:|---:|---:|---:|
| 2 | A | `true` | 381 | 11.98 | 15.06 | 0 | 11.04 | 8.86 | 9.00 |
| 3 | B | `false` | 393 | 11.60 | 15.02 | 0 | 10.66 | 8.37 | 8.83 |
| 4 | A | `true` | 386 | 11.80 | 14.54 | 0 | 10.90 | 8.20 | 8.83 |
| 5 | B | `false` | 396 | 11.46 | 14.86 | 0 | 10.56 | 8.08 | 8.78 |
| 6 | A | `true` | 388 | 11.69 | 14.99 | 0 | 10.80 | 8.13 | 8.79 |
| 7 | B | `false` | 402 | 11.24 | 14.37 | 0 | 10.41 | 7.69 | 8.53 |
| 8 | A | `true` | 394 | 11.54 | 14.98 | 0 | 10.64 | 7.91 | 8.55 |
| 9 | B | `false` | 410 | 11.03 | 13.81 | 0 | 10.23 | 7.54 | 8.12 |
