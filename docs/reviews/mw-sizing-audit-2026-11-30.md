# Framework decisions sized by the Morrowind showcase (audit 2026-11-30)

Rule: CONTRIBUTING "Design constraints", first bullet (owner 2026-11-30). One row per finding: `file:line | quote | what it caps or skips | fix | severity`.

# Morrowind-sizing audit (read-only, 2026-11-30)
Paths relative to D:\Gamedev\Bevyrrowind\superfargoth\docs\specs\ unless noted. textures.md skipped. Sorted: skips a feature, sizes a value, wording-only.

| file:line | quoted phrase | what it caps or skips | proposed engine-first rewording or fix | severity |
|---|---|---|---|---|
| industry-audit.md:148 | "**n/a now**: Morrowind interiors are small separate worldspaces" | Skips portals/PVS for interiors (row 31, P2) because showcase interiors are small | "Missing: large interiors (Oblivion/Skyrim-class, previs) need room bounds/portals; M8 portals" and rank by engine need | skips a feature |
→ fixed (industry-audit.md:148)
| static-scene.md:532-535 (and scene-runtime-plan.md:862) | "a few hundred statics each against the 46-55k this design exists to remove ... across hundreds of worldspaces" | Interiors left out of the static scene, default off, justified by Morrowind interior size/count | Judge by engine cases (a large dungeon/interior can hold tens of thousands); keep off only on a measured chain-churn reason | skips a feature |
→ fixed (static-scene.md:532, scene-runtime-plan.md:862)
| rig-profile.md:322 | "Not needed for current content; revisit when a content pack ships clip-less creatures." | Defers `ProceduralGait` (procedural stepping) because Morrowind creatures have clips | "Deferred: not built yet; needed by any pack with clip-less rigs" and give it a slice ID | skips a feature |
→ fixed (rig-profile.md:322; no slice ID invented)
| services.md:210 | "a later \"realistic\" option; no game uses it yet" | Defers `Inventory`-as-purse because no shipped content uses it | "Later option; scheduled with the services roadmap" (drop the "no game uses it" reason) | skips a feature |
→ fixed (services.md:210)
| first-person.md:225 | "(2 % at a 3 m light, Morrowind lamps 2-7 m). A fix needs the whole PBR fragment copied" | Accepts missed lights at the arm because Morrowind lamp radii are large; fix not built | Size the miss for lights of any radius (a 1 m candle) and decide on that | skips a feature |
→ fixed (first-person.md:225)
| worldgen-hydrology.md:277 | "kept towns of the first pack never stand in water" | No building-on-water slice; scope set by first pack's towns (owner 2026-11-26) | Reword: "not built yet; any universe with stilt towns needs it (culture data in vendored MU)" | skips a feature |
→ fixed (worldgen-hydrology.md:277)
| audio.md (wiki/engine/audio.md:45) | "Interior AmbienceLayers beds for the modern preset are a follow-up; vanilla interiors rely on sound activators" | Interior ambience beds deferred with vanilla's sound-activator idiom as the reason | State the missing engine feature (interior beds) and drop "vanilla interiors rely on" | skips a feature |
→ fixed (docs/wiki/engine/audio.md:45)
| far-field.md:61-62 and :342 | "a 6 km world never selects L3" / "Vvardenfell is ~5 km across: L3 never selects" | L2/L3 selection and tint are unvalidated (ROADMAP 1.8) because the showcase never reaches them | Say L2/L3 are untested until a world over 2 km view needs them; schedule a synthetic large-world test | sizes a value |
→ fixed (far-field.md:18, :62, :342)
| far-field.md:18, :51-54, :200; streaming.md:68 | "L0-L3 (128 m cell to 4 km)"; "Grid { shift: -1 } = 128 m cells" | The HLOD ladder and streaming cell edge (128 m, 1 km, 4 km) look derived from Morrowind's 117 m cell (verify) while world-coordinates.md uses a 256 m grid | If derived from Morrowind, make the partition shift and ladder per-worldspace tunables with their own source note | sizes a value |
→ fixed, partly (far-field.md:18, streaming.md:68): derivation from Morrowind unverified; marked showcase-calibrated Guess, per-worldspace
| far-field.md:213-214 | "(256² atlas, enough for a 10 m tree at `d1`)" | Impostor atlas 8x8 x 32 px sized to Morrowind tree height | Size from a stated tree-height range (e.g. 5-40 m) and the projected px at `d1`; atlas edge as a tunable | sizes a value |
→ fixed (far-field.md:217)
| nav.md:338-340 | "Vvardenfell <= 10k nodes, 20k edges, 60k points ... vanilla PGRDs measured 8.8k / 17.7k / 38k" | Route-graph budgets set from Morrowind pathgrid sizes (10x world is the only other tier) | Budget per km² of walkable area, scaled to the world, with Morrowind as one measured data point | sizes a value |
→ fixed (nav.md:338)
| bake.md:23, 164, 311 | "full profile (vanilla + expansions) targets <= 3 min, ceiling 5 min" | First-bake budget and per-artifact targets calibrated to Morrowind + 2 expansions | Define the budget per content volume (min per N models/km²) and state Morrowind as the reference run | sizes a value |
→ fixed (bake.md:23)
| save.md:232 | "100-hour Morrowind-scale save <= 8 MiB on disk ... ~30k overlay changes" | Save-size budget sized from Morrowind play and `.ess` files | "100-hour save in a world of N placements"; derive overlay count from the engine's placement density | sizes a value |
→ fixed (save.md:232)
| scripting.md:372 | "typical load (vanilla content-pack scripts in a city + 10 native mods) <= 1.0 ms" | Script frame budget measured against vanilla MWScript load | Name a generic load (N active scripts, M events/s); vanilla city is one fixture | sizes a value |
→ fixed (scripting.md:372)
| mods.md:151 | "Gate: steps 1-4 + 6-7 <= 1 s for the vanilla profile + 20 small mods" | Mod-load time gate scaled to the vanilla profile size | Gate per record/file count (e.g. 1 s per 500k records) with vanilla as a fixture | sizes a value |
→ fixed (mods.md:151)
| dialogue-rules.md:175 | "a Morrowind topic bucket averages ~10 rules (23 693 INFOs / 2 358 DIAL ...)" | Query latency targets (<50 us greeting, <5 us topic) derived from Morrowind bucket size | Target for a bucket of 1k rules at worst case; Morrowind as measured sample | sizes a value |
→ fixed (dialogue-rules.md:177)
| video.md:55 | "all Morrowind files decode, <= ~4 ms/frame at 640x480" | Video decoder gate set at Morrowind's Bink resolution | Gate at 1080p (and 4K stretch) per ms/frame; Morrowind files are the fixture | sizes a value |
→ fixed (video.md:55)
| combat.md:260 | "Morrowind ships no buildup at first. 3 and 2 are capacities (consts)" | Status-buildup type capacity (3 / 2) with "Morrowind ships none" as the context | Say why 3 and 2 (engine reason) or make them tunables; drop the Morrowind remark | sizes a value |
→ fixed (combat.md:260)
| quests.md:10 | "The flat stage store stays (Morrowind needs it, it is free)" | Keeps the flat stage store for Morrowind's sake | "Kept as the simplest form; generic layer on top" | wording-only |
→ fixed (quests.md:10)
| surface-weather.md:24 | "Morrowind needs rain wetness everywhere, ash around Red Mountain, snow on Solstheim." | Scope of v1 climates phrased by showcase needs | "Engine needs rain, ash and snow as data-driven climates; the showcase uses all three" | wording-only |
→ fixed (surface-weather.md:26)
| static-scene.md:522 | "Bindless limits on the 4060 Laptop with Morrowind + mod texture counts" | Bindless limit check scoped to Morrowind's texture count | "with a 10x texture-count stress set" | wording-only |
→ fixed (static-scene.md:522)
| stats-as-built.md:29 | "pools take `Mul` modifiers like values (no content needs it today; one formula)" | Justifies a feature by content demand (feature is built, so only the phrasing) | "pools take `Mul` modifiers like values" | wording-only |
→ fixed (stats-as-built.md:29)
| terrain.md:108 | "Edge: the host's maximum (Morrowind 2048²) but never past the largest source" | Layer array edge named by a Morrowind example | "the host's maximum (adapter-set; Morrowind uses 2048²)" | wording-only |
→ fixed (terrain.md:108)
