# In-process A/B: `shadow.lamp.v2` on exterior_balmora

- shadow.lamp.v2 A=true B=false: 10 x 5.0 s phases (ABAB), first A+B cycle and 0.50 s per phase discarded, 4 pair(s) kept
- Δ = median over pairs of (B - A); |Δ| < 0.50 ms is noise; hitch = frame > 28.8 ms

| metric | Δ (B - A) | pair min..max | pairs | verdict |
|---|---:|---:|---:|---|
| frame median ms | -0.01 | -0.08..+0.13 | 4 | noise (pairs disagree) |
| frame p99 ms | -1.37 | -3.46..+0.51 | 4 | B faster (pairs disagree) |
| hitches | +0.00 | +0.00..+1.00 | 4 | same |
| main busy ms | -0.06 | -0.85..+0.03 | 4 | noise (pairs disagree) |
| render busy ms | -0.15 | -0.54..+0.40 | 4 | noise (pairs disagree) |
| GPU timed ms | -0.00 | -0.02..+0.02 | 4 | noise (pairs disagree) |

| phase | arm | value | frames | median ms | p99 ms | hitches | main ms | render ms | GPU ms |
|---:|---|---|---:|---:|---:|---:|---:|---:|---:|
| 2 | A | `true` | 384 | 11.60 | 16.57 | 0 | 10.09 | 8.19 | 10.59 |
| 3 | B | `false` | 387 | 11.52 | 15.07 | 1 | 10.10 | 8.59 | 10.59 |
| 4 | A | `true` | 385 | 11.52 | 18.84 | 0 | 10.09 | 8.39 | 10.58 |
| 5 | B | `false` | 388 | 11.50 | 15.37 | 0 | 10.12 | 8.43 | 10.60 |
| 6 | A | `true` | 388 | 11.53 | 15.25 | 0 | 10.22 | 8.42 | 10.60 |
| 7 | B | `false` | 386 | 11.52 | 15.76 | 0 | 10.07 | 8.09 | 10.58 |
| 8 | A | `true` | 387 | 11.52 | 15.58 | 0 | 10.41 | 8.62 | 10.78 |
| 9 | B | `false` | 386 | 11.65 | 14.33 | 0 | 9.57 | 8.08 | 10.78 |
