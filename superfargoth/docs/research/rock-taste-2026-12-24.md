# Rock and plant taste for generated worlds: research note (2026-12-24, read-only run)

Marks: **[S]** a source opened in this run. **[D]** derived or computed by me from the code or ledger. **[R]** recorded by an
earlier repo research doc, NOT reopened here. **Guess** = my starting value, no source. Nobody ran cargo or a bake for this note.
Paths: `SR` = superfargoth/crates/sf_worldgen/src/scatter_rocks.rs, `SS` = .../scatter_species.rs, `SC` = .../scatter.rs,
`WS` = .../world/scatter.rs, `SP` = superfargoth/base/framework/worldgen/worlds/skerry_sound.species.toml.

## 0. Limits of the web half (read first)

The session's network allowlist refused every article, talk and journal host tried: guerrilla-games.com, 80.lv,
wiki.frozenbyte.com, par.nsf.gov, esurf.copernicus.org, assets.erudit.tech, figshare.mq.edu.au, dmr.nd.gov. I stopped there.
Only raw.githubusercontent.com answered. So there is NO opened source here for Horizon, Far Cry 5, Tsushima, Witcher 3, Death
Stranding, art articles on primary/secondary/tertiary shapes, fall sorting measurements, erratics or shore boulders. Search
summaries for them exist but are not used as claims. To close the gap: allow those hosts, or read the pages by hand.
**No opened source gives a number for the gap between size classes. Every ratio below is a Guess.**

## 1. What the opened sources say

- [S] 0 A.D. (shipped RTS) places rocks as named groups in separate size classes, not one size law: "1-2 large + 1-3 medium at 0-2
  tiles" is one group, "1-3 medium" another, each with its own map count (16 medium-only, 8 large+medium, scaled by map area).
  https://raw.githubusercontent.com/0ad/0ad/master/binaries/data/mods/public/maps/random/mainland.js lines 153-167
- [S] The same game's later library has the same pair, with the medium stones' distance twice the large ones' (`0, offset` against
  `0, 2 * offset`), and a separate shore pass: groups of 1-3 medium rocks, and reeds + rocks, only on the water border
  (`stayClasses(water, 1), borderClasses(water, 4, 3)`).
  https://raw.githubusercontent.com/0ad/0ad/master/binaries/data/mods/public/maps/random/rmgen2/gaia.js lines 360-370, 548-552
- [S] Veloren (shipped voxel RPG) picks rock KIND and SIZE BAND by place: at sea level -3..2: 30 % pillars, else rocks of size 1-3;
  near the local water level: 1-4; inland (5 up, water distance known): 2 up to 20 - 10 x tree density, so woods get smaller rocks; hot and dry: sandstone.
  No rock within 6 of a path. Small stones are a separate scatter layer driven by `rockiness`.
  https://raw.githubusercontent.com/veloren/veloren/master/world/src/layer/rock.rs lines 31-70;
  https://raw.githubusercontent.com/veloren/veloren/master/world/src/layer/scatter.rs (`kind: Stones`, about 382-396)
- [S] Physical Geology (Panchuk/Earle, open textbook). Talus: "a fan-shaped deposit of fragments removed by frost wedging from the
  steep rocky slopes above". https://raw.githubusercontent.com/paleolimbot/physical-geology/master/08-weathering-sediment-and-soil.Rmd
- [S] Same book: breccias (angular clasts) form "where the particles are not transported a significant distance, such as in alluvial
  fans and talus slopes"; "Prolonged weathering and transport cause clasts to become smaller, rounder, and more well-sorted".
  So: sharp kinds under cliffs, round and smaller kinds where water moved them. .../master/09-sedimentary-rocks.Rmd
- [S] Same book, talus stands "at the angle of repose below high rock walls". .../master/15-mass-wasting.Rmd
- [S] Same book, till: lodgement till "Poorly sorted, clay to boulders ... large clasts not well rounded"; ablation till "large
  angular clasts"; clasts carried in ice "tend to become partly rounded by abrasion". So till = mixed, partly rounded: not all
  river cobbles, as SP has it now. .../master/17-glaciation.Rmd
- [R] Horizon: per layer density map, dither spaced by asset footprint, clearing/sparse/edge/inner forest. Fall sorting: big blocks
  tend to the toe, but a 2021 survey found it weak. `superfargoth/docs/research/scatter-ecology-2026-11-26.md` lines 28, 88-99.

## 2. How a rock is decided today

1. **Size.** One continuous truncated Pareto law, D = 2 (SR:72, 216-222), over the context's row [size_min, size_max]. No classes,
   no gap by construction. [D] quantiles of the law before competition, p10/p50/p90/p99 m:
   talus 0.4-14: 0.42/0.57/1.26/3.85 (0.9 % over 4 m); field 0.3-3.5: 0.32/0.42/0.92/2.28; outcrop parent 4-18: 4.2/5.5/10.5/16.5;
   debris of a 14 m parent: 1.05/1.39/2.79/4.9. So the mass is one look, small stones, with a smooth tail.
2. **Position and grouping**, three streams (`RockContext`, SS:412-422):
   - Talus (SR:320-395): sources on mapped cliffs or slope >= 50 deg, 40/ha x `rockfall`, Poisson 4 blocks each. Every block draws
     its own size, run-out (mean 15 m x (s/s_min)^0.4) and direction (+-20 deg): a spray, not a group. Dropped above 45 deg
     slope or above the 27.5 deg shadow line. Sorting is weak: rank correlation 0.12 at beta 0.4, 0.21 at 1 (ledger line 70).
   - Outcrop (SR:400-450): 2 parents/ha anywhere in units with `outcrop` entries (no slope or place test), parent >= 4 m, Poisson 8
     debris cut at 0.4 x parent, Gaussian offset sigma 6 m from the parent's CENTRE, the same for a 4 m and an 18 m parent.
   - Field (SR:456-498): clumps of Poisson 5, sigma 2 m, all drawn from one law: no leading stone. Density per unit and regime.
3. **Competition** (SC `rock_winners` ~926-934): all three contexts together, conflict under 0.9 (r_i + r_j), bigger wins. [D] this eats the
   debris nearest a big parent because the offset ignores its size: about 8 % lost at 4 m, 22 % at 8 m, 49 % at 14 m, 66 % at 18 m. The
   biggest rocks are the barest, the opposite of the wish.
4. **Kind.** `pick` (SR:593-636): the unit AT THE PARENT, context, climate regime, then a weighted draw per rock. Not size, not slope,
   not shore, not neighbours: a parent and its debris can be different kinds.
5. **Pose.** Sink 0.35 (small) to 0.15 (large) of the short axis; tilt up to 15 deg (SR:619-634, SS:165-171).
6. **Look.** `rock_textures.toml` has an empty `[class]`, so every class gets `tx_rock_wg_01` x the class tint (0.5-1)
   (bevyrrowind/crates/mw_exterior_bevy/src/rock_materials.rs:104-129). Gneiss, slate and till are the same colour. A texture per unit
   is not possible yet (RG-9k). This alone hides much of any new choice of kind.

## 3. The budget cut

- `budget_cut_load` (SC ~1657): canopy cap per tile, then everything within `full_radius_m` (1000 m) of the start is kept, then ONE remainder
  `max(0, budget - inside)` is shared by the four groups in proportion to their counts outside.
- Order in a group: entry = hashed rank / max(size, 0.1)^`size_priority` (1), smallest entries kept (SC ~1498-1564). Small rocks go first,
  but by chance, and **each rock has its own rank** (offspring is in the hash, SC ~1513): parents lose debris, debris loses parents.
- [D] Skerry at the default budget (ledger 166-167): 28 rocks/ha on about 5,090 ha = about 142k baked, 7.6k kept, about 5 %. Kept
  total 199.6k = the budget. 1 km round the start holds at most 8.8k rocks at 28/ha, so **nearly all kept rocks are near the start and
  the far slopes are almost bare**. The big rocks that should make the distance readable are the ones missing.
- **Counted or logged? Not in the generated-world path.** `WorldScatter::place` (WS:504-509) drops `FocusCut.inside` and the full counts;
  `world_walk.rs:54-59` prints kept counts and "left out for want of a library", never the cut. `ScatterStats` (WS:226) is before the cut.
  The Morrowind path does it: `flora::place` returns full counts (flora.rs:985-1011), `full_radius_line` (flora.rs:1369) logs.

## 4. What the data can already say (no code)

`[params]` accepts every `scatter.rock.*` name (SS:81-85), each as `{ v, unit, min, max, source }`. All values Guess.

| Where in SP | Now | Start | Why |
|---|---|---|---|
| `[rocks.outcrop] size_min_m` | 1 | 0.4 | debris may be small |
| `scatter.rock.outcrop_parent_min_m` | 4 | 6 | parents are landmarks |
| `scatter.rock.outcrop_parent_per_ha` | 2 | 0.6 | few |
| `scatter.rock.child_size_ratio` | 0.4 | 0.12 | debris <= 0.12 x parent: a gap of 8x or more |
| `scatter.rock.child_mean` | 8 | 14 | a visible skirt |
| `[rocks.field] size_max_m` | 3.5 | 0.8 | loose stones stop filling the gap |
| `[rocks.talus] size_min_m` | 0.4 | 0.8 | the cliff foot reads as blocks |
| `scatter.rock.sort_beta` | 0.4 | 0.8 | big blocks further out (a tendency only) |
| till `field` | cobbles 4 : block 1 | `block` 2, `cobble` 2, `river_cobble` 1 | partly rounded, mixed [S] |
| frost slate `talus`/`field` | platy/slab | keep | already right |

This gives TWO clear sizes for outcrops. It cannot give the middle class, a skirt that fits its parent, sizes per unit, or shore rocks.

## 5. Rock classes: shape and use (superfargoth/base/framework/rockgen/classes.toml)

| Class | Shape | Suits |
|---|---|---|
| `block` | 3 joint sets, rounded edges | gneiss parents, till; gentle ground |
| `chipped` | as block, 24 deep spalls | gneiss middle stones, temperate |
| `cobble` / `river_cobble` | no flat faces, round / disc 0.75 x 0.4 | shore, stream, till |
| `soft_block` | well rounded, few spalls, pits | weak rock; NOT gneiss |
| `talus` | sharp, 3 joint sets, 7 spalls | gneiss under cliffs |
| `frost_block` | talus, 14 spalls, looser joints | high cold ground, all hard units |
| `jagged` | 40 small facets, tint 0.8 | greenstone, all steep places |
| `slab` | sharp plate 0.7 x 0.14 | slate talus and steep ground |
| `platy` | weathered flag 0.8 x 0.25, one joint set | slate debris and field |
| `bedded` | square block, 4 ledges | slate parents |
| `columnar`, `entablature`, `column_segment`, `beach_column`, `scoria`, `bomb`, `crust_plate`, `spatter`, `tafoni`, `ventifact` | volcanic or arid | not for this world |

Missing: a wave-rounded slate (flat AND rounded: `river_cobble` is the nearest) and an ice-smoothed gneiss boulder (`cobble` at 2-5 m does).

## 6. Missing mechanisms, smallest general form

Order = value for the look. All optional; a file without them must bake as today, byte for byte (tests pin digests; BG-399 already fails on Linux).

**M1. Size tiers in a group** (the owner's main wish). `[[rocks.<context>.tier]]`, first tier = the parent:
```toml
[[rocks.outcrop.tier]]            # parent
size_m = [6, 14]
count_mean = 1
[[rocks.outcrop.tier]]            # middle, leaning on it
size_m = [1.4, 2.6]
count_mean = 4
ring = [0.0, 0.5]                 # from the parent's EDGE, in parent radii
[[rocks.outcrop.tier]]            # debris at the foot
size_m = [0.3, 0.6]
count_mean = 16
ring = [0.0, 1.0]
downslope = 0.6                   # 0 all round, 1 only below the parent
```
Field: [1.2, 2.0] x1, [0.3, 0.5] x6, ring [0, 2]. Talus: [5, 9], [1.3, 2.2], [0.35, 0.55] with weights 1:6:20, one direction and
run-out per source so a fall lies together. Rule for the reader: refuse tiers whose sizes overlap; warn when
`min(bigger) / max(smaller) < 2` (Guess; all values in this note give 2.2 or more). Code: SS `RawRockRow`/`RockRow` (:426, :584), the three candidate
functions, and `parent_reach_m` (SR:304), which must cover parent radius x (1 + ring), or tiles stop matching.
Offsets from the edge also cure the eaten debris (section 2.3).

**M2. Size per rock unit.** `[rock_units.X] size_scale` (ratio, 0.3-3, default 1) on every tier or row. Start: gneiss 1.3,
greenstone 1.0, slate 0.6, till 0.8. `size_max_m()` (SR:311) must take the largest scale (competition halo).

**M3. Kind by place.** Optional hats on a class entry, multiplying its weight at the rock's own point, in the plants' form:
`{ kind = "class", class = "cobble", weight = 6, hat_water_distance_m = [0, 0, 15, 40] }`, also `hat_slope_deg`, `hat_altitude_m`.
And `size_m = [min, max]` on an entry, so debris and parents can differ. If every hat is 0, use plain weights (else the rock vanishes: `pick` returns None).
`RockGround` (SR:172) needs `water_distance_m`; take the minimum of the field raster (sea only) and `WaterMask` (scatter_fields.rs:130-132). Two implementers: WS:181 and mw `flora_rocks.rs`.
Start: shore, all units: `cobble` 6, `river_cobble` 4 (slate: `river_cobble` 8), full to 15 m, none past 40 m; `talus`/`jagged`/`frost_block`: [15, 40, inf, inf] form.

**M4. Shore density.** A fourth context `shore`: field stream with `hat_water_distance_m` on the row and `shore_per_ha` per unit
(start gneiss 120, greenstone 100, slate 80, till 200; hat [0, 0, 12, 30]; tiers [1.0, 1.8] x1, [0.3, 0.45] x8). Add it LAST in the
enum (its number is in the hash and the product). Do M3 first: it may be enough.

**M5. Parents where rock shows.** Outcrop parents have no place test. `hat_slope_deg` on `[rocks.outcrop]`, start [8, 18, 90, 91], so
flat meadows stay open and slopes and knolls carry the big rocks.

**M6. Cut whole groups, keep landmarks, say what was cut.** (a) rank by (tile, context, parent) and divide by the parent's size, so a
group stays or goes together; (b) `keep = true` on a tier: never cut (0.6/ha x 5,090 ha = about 3k rocks at most [D]); (c) return
baked / kept / inside per group from `WorldScatter::place` and print them in `world_walk.rs`'s line. (c) is tiny and worth doing first.

**M7. A dominant plant.** Canopy share is `su_s / sum su` (spec "Design" 4), so overlapping species always mix evenly. Add `scatter.dominance`
(ratio, 1-16, default 1): share = (w_s su_s)^p / sum, and a species column `rank` (w_s, 0-1, default 1; needed because two species
both at suitability 1 stay 50:50 at any p). Start p = 4. Shares still sum to 1, so stem targets hold. Bakes will change the calibration.

## 7. Plants in data now

There are 5 canopy, 3 understorey and 4 ground rows, but the conifers and broadleaves share classes and wide hats, and only cone, ellipsoid
and tuft exist as stand-ins. `berry_shrub`, `tall_shrub`, `tussock_grass` and `shore_reed` have no `look` and take their layer's default.

| Habitat | Dominant | Change |
|---|---|---|
| Wet slopes | `tall_conifer` | classes = temperate rainforest only |
| High, cold | `narrow_conifer` | classes = taiga, tundra; temperature [-3, -1, 3, 4] |
| Mild low ground | `round_broadleaf` | classes = temperate forest only; slope [0, 0, 22, 28] |
| Dry, open | `pale_broadleaf` | classes = grassland, woodland; moisture [0.3, 0.4, 0.6, 0.7] |
| Water's edge | `shore_broadleaf` | water distance [0, 0, 20, 35] |

Lower `background_fraction` to 0.05 in canopy rows (strays blur the limits). Give the four rows a `look`: `berry_shrub` low dark red-green
ellipsoid, `tall_shrub` yellow-green ellipsoid with `crown_from` 0.15, `tussock_grass` straw tuft, `shore_reed` tall pale tuft. Colours carry more
than shape at a distance. I did not check how much of Skerry each climate class covers: the bake's summary prints it, read it before
narrowing classes (a class left with no canopy species gets no trees). `shipped_species_files_hold` wants >= 3 canopy species and an
`outcrop` list exactly where the geology unit says so (world/tests_scatter.rs:164-189).

## 8. Order for the builder

1. M6c (log the cut) and the data of sections 4 and 7: one bake, one look by the owner. 2. M1 + M2. 3. M3, M5. 4. M6a/b. 5. M7, M4 if still needed.
Rock textures per class are Morrowind data (`rock_textures.toml`), separate from the engine work, but without them kinds differ by shape only.
Not verified: any of the starting values, the bake time with tiers (more candidates per parent), and how it looks.
