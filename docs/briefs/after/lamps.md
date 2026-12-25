# Lamp shadows only where one sees them: state (branch `claude/after-lamps`, lane gaps)

**The row:** `NEXT.md` "lamps" on `claude/orders`. CI never ran.
**`main` with batch 18 (238dcb31e) is merged in** (2026-12-25; one conflict, `Cargo.lock`, cleared). Green on it: all of `sf_sky`, `sf_lamp_place_bevy`; `shadow`, `lamp`, `level::`, `render::`, `catalog` of `sf_sky_bevy`,
`mw_exterior_bevy`, `mw_environment_bevy`, `mw_devtools_bevy`; clippy of all but the last; the three censuses. A trial merge with `claude/ui` ae91bbeca and later has no conflict (not compiled).

**Slice 1 built, off** (`shadow.lamp.day_gate.by_sight`; spec `superfargoth/docs/specs/local-shadows.md` 3.8): the day gate existed and is on, but it took every lamp for a
white one and left the sky's light out, so strong warm lamps kept shadow maps at noon (BG-120). By sight it counts both and ranks lamps by how far their shadows are seen. Night
and rooms without a sky pick as before. The light of a lamp never changes. New gauge and log field `local_shadows/gated`.

**Try it:** `bevyrrowind scene level-shadow-lab-lamp-day` (noon), Tab switches new and old (check SH-54). In a town by day: `ab shadow.lamp.day_gate.by_sight true,false`.

**Nobody has seen it, no milliseconds measured.** Made-up lamps only. Run: the named tests of `sf_sky`, `sf_sky_bevy`, all of `sf_lamp_place_bevy`, `level::` (lab and level files) of
`mw_exterior_bevy`, `render::` of `mw_environment_bevy`, the tunables catalog; clippy on these and `mw_devtools_bevy`; hakari, both censuses. Not run: the app's own scene list tests,
`cargo deny`, clippy with `dev`, and whether the street light of `level-shadow-lab-lamp-day` is strong enough for its two arms to differ (its record needs the install).

**For the laptop:** `balmora_walk` at noon, both arms: `local_shadows/lights` and `gated` (was 7 lamps). Are those 7 such lamps? List their radius and colour: not checked, needs the install.

**Slice 2 built, off with the same switch** (`sf_lamp_place_bevy`, spec 3.8 "Where the lamp hangs"): rays tell how much sun and sky reach what a lamp lights, and how
near the next surface is. A lamp under a roof keeps its shadow at noon. **Try it:** `bevyrrowind scene level-lamp-porch`, Tab (check SH-55). The cost of the rays (up to 40 per
lamp every 2 s, two lamps a frame at most) is not measured. A lantern whose own collision shell surrounds the lamp gives a nearest surface under 2 m: the old 2 m rule holds there.

**The row is built; next is the owner's look.** A next run may check point 2 below, else takes a free row of `NEXT.md`.

**Left of the row**
1. Slice (c) of the row, still casters kept per lamp: **already built** by local shadows v2 (static atlas; a clean face draws nothing). Do not build it again.
2. BG-11, lamps of equal weight swap: `pick_shadowed` breaks ties by query order and a holder counts 1.25 times. Look at whether it still happens at the budget's edge before changing it.
   BG-74 (no short reach without a shadow) stays as the owner decided. BG-4 waits for its look (SH-38).

**Lines to add when merged.** BG-120: "fix built, off (`shadow.lamp.day_gate.by_sight`): the gate ignored a lamp's colour and the sky's light; a lamp under a roof was compared with the open sun; looks SH-54, SH-55, count on `balmora_walk` open".
CHANGELOG: "Lamps by day: a switch leaves out the lamp shadows the sun drowns (`shadow.lamp.day_gate.by_sight`, off; scenes `level-shadow-lab-lamp-day`, `level-lamp-porch`)."
ROADMAP 1.23 (b): "[~] built, off, looks SH-54, SH-55 and measurement open".

**Machine:** `libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev`; the first Bevy build took 12 minutes on 4 cores, the level tests 14 more.
