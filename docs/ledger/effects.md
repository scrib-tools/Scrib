# Ledger: magic effects (spells, potions, casting clocks, triggers)

Format: `date | tried | result | verdict | commit or doc`. Newest first. Engine page: [rpg-and-scripting](../wiki/engine/rpg-and-scripting.md).

2026-12-23 | Casting clocks at rest: `run_casts` only for a `CastCommand` or a running clock, looping over the list `ActiveCasts` instead of everybody | headless, 500 characters: 100 ticks at rest 0 runs (was 100), a wind-up of 30 ticks 31 runs, then 0; 8,000 ticks of random lives (loads, deaths, silence, parked places, tables gone for a while) equal asking everybody. Milliseconds not measured | kept | `docs/briefs/lane-items/PERF-EFFECTS.md` 3
