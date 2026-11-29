# Ships like Sea of Thieves: control, motion, decks, hull water, sea look, net (research, 2026-11-29)

Research only (no code). Extends and corrects `docs/research/gameplay-2026-11-25/ships.md` ("R25"); do not redo it. Every
claim cites a source read in this run: a URL, or a file path with line. "T:n" = line n of the SIGGRAPH 2018 talk transcript
`D:\Gamedev\Godotwind\godotwind_ocean_lab_bdbd6f6\docs\reference\transcript_sea_of_thieves.md` (it is the talk *The Technical
Art of Sea of Thieves*, Nigel Ang et al., Rare, SIGGRAPH 2018; title page confirmed at
https://history.siggraph.org/wp-content/uploads/2022/09/2018-Talks-Ang_The-Technical-Art-of-Sea-of-Thieves.pdf, video
https://www.youtube.com/watch?v=y9BOz2dFZzs named in the transcript header). Clean room: public talks, articles, wikis and
docs only.

## Summary (ranked techniques to adopt)

1. **Stations set a few parameters; one physics body does the rest.** Cleats (sail length), pulleys (sail angle), wheel,
   capstan (anchor) -> a handful of numbers -> forces from wind and water on one dynamic hull. Rare says the ship is "one
   great big physics object containing lots of other little ones" (wccftech, S1). Our buoyancy is built; the vessel model
   and the station layer are not.
2. **Hide the sea inside the hull with volumes, test per fragment, mirror in the CPU query** (R25 section 5, still the best
   fit: AC4 depth "lid", HDRP excluder, Crest clip all have the high-wave or from-above limits in S8/S9/S10).
3. **Deck water as a tiny leaky heightfield sim on the ship (512x1024, two passes, 0.2 ms, one ship at a time)** driven by
   bow sensors; the same surface gives wet-deck look (T:90-113). Cheap, and it is exactly the owner's "fake water on the deck".
4. **Interior flood water is staged and decoupled from the outside sea** (players' observation, S6): a fake level per
   hole size, bailed by buckets. Do not simulate hydrodynamics inside the hull; a level per compartment is enough.
5. **Characters ride the deck as a moving reference frame and push no force on it** (we have the mover half: IN11c done; the
   deck presentation IN21 and the deck frame volume IN11c3b are open).
6. **Sea look = SSS on wave sides + Jacobian foam in a persistent blurred target + spray from the same foam signal, planar
   reflections only, no SSR** (T:60-83, T:40-41). The "light on the lip" is the SSS term, not a reflection trick.
7. **Wake/intersection foam from a camera-following render-target window, under 0.1 ms** (T:114-141).
8. **Deck-local nav by transposing a fixed navmesh onto the moving deck** (Thompson, S3); our IN22 is the same idea.

Corrections to R25 and to our specs are listed at the end ("Contradictions").

## 1. Ship control model

**SoT technique (sourced).**
- Ships: Sloop 2 crew / 1 mast / 2 cannons, Brigantine 3 / 2 / 4, Galleon 4 / 3 / 8; the sloop turns and works its anchor
  and helm more easily, the galleon "requires teamwork" and turns slower (https://seaofthieves.wiki.gg/wiki/Ships, S2).
- Stations: helm (golden handle marks neutral), capstan (anchor: "stops the ship when lowered. Raising takes time and
  manpower"), sail length cleats and sail angle pulleys per mast; "the anchor must be raised and the sails unfurled" to move
  (S2). Players "adjust the height of the sails, the rotation of the sails" through rigging (T:249-253, S1 transcript);
  masts fall when hit by cannonballs (same, T:~250).
- Parameters: sail length and angle "control speed depending on the direction of the wind" (S2). AI ships compute "the
  potential [speed] it can achieve based on wind direction" and the ship "handles its own sails and anchor"; steering needs
  a captain at the helm (https://www.gamedeveloper.com/design/how-megaladons-krakens-and-skeleton-ships-work-in-sea-of-thieves-part-3-of-4-, S3).
  AI crew man cannons and repair with planks, but cannot bail (S3).
- Community only (seen only in a search summary; forum returned 403): a fan model of sail force as cos(apparent wind vs sail)
  x cos(sail vs ship) x apparent wind speed squared x area
  (https://www.seaofthieves.com/community/forums/topic/99795/physics-based-sailing-mechanics-with-diagrams, S11). Treat as
  a shape to test, not as Rare's model.
- Ladders: "on the sides and main mast of every Ship. Used to climb on board and up and down the Crow's Nest"; the harpoon
  can "pull players or treasure onto the ship" (S2).
- Cannons are physics-driven projectiles: the ship's velocity adds to the shot and roll matters (wiki/fan, S12; weak).

**Other references.** Valheim: no Iron Gate source found; mod authors report the best thrust at a favourable wind about
60 degrees off the bow, symmetric sails, a no-go wedge of about 90 degrees ahead (S13, community). Stormworks' wiki: open
(non-enclosed) volumes below the waterline fill at once (S14).

**What Scrib has.** Nothing vessel-shaped: no `sf_vessel`, no `vessels.md` (no such spec file in
`superfargoth/docs/specs/`; grep for rudder/sail/vessel in `superfargoth/crates` returns nothing). `sf_wind` exists (wind
state). Seats and levers are specced: `interaction.md:81,147,191` (ladder = edge chain), `docs/roadmaps/interaction.md:141`
(IN34 levers). Ships are "frozen (owner 2026-11-25)" in `docs/roadmaps/travel.md:33`; the owner's new request lifts that.

**Gap / candidate rows.**
- G1.1 `vessels.md` spec: controls as a data table of named parameters (`sail_len[i]`, `sail_angle[i]`, `rudder`, `anchor`),
  force model, crew roles, size classes (data, not named ships) -> new spec (SHP-0 in R25).
- G1.2 `sf_vessel` Bevy-free force model: sail thrust from apparent wind (`sf_wind` minus ship velocity), keel lateral
  resistance, rudder lift vs speed, anchor drag + bow pivot -> crate `sf_vessel` (R25 SHP-6).
- G1.3 Stations as interaction points: wheel, cleat, pulley, capstan, with a crew-count multiplier on the capstan (more
  crew = faster) -> `sf_interaction(_bevy)` + `sf_vessel_bevy` (R25 SHP-8). Capstan rule per S2 and windowscentral
  (https://www.windowscentral.com/sea-thieves-ship-guide, S4).
- G1.4 Ladders on a vessel hull with the deck frame: ladder slot already specced (IN43); add "board from water" entrance
  at the waterline (see topic 3).

## 2. Ship motion and physics feel

**SoT technique (sourced).** The only public statements: "the ship is one great big physics object containing lots of other
little ones", physics updates "one of the most expensive things we do" (S1, a Rare engineering Q&A as relayed by wccftech,
speaker unnamed). The game was CPU- and memory-bound, so Rare moved work to the GPU (T:36-46). Wave heave and roll aim the
cannons (Fandom article quoting Rare engineer "Lucas", via search summary, https://www.fandom.com/articles/sea-of-thieves-water,
402 on fetch, so weak). Reviewers noted no character clipping while the ship rocks (Engadget, via search summary, S15).
Treasure on one side tilts the boat, per fans (S16, forum request thread; not official). **No public Rare source says how the
hull floats** (buoyancy points vs hull sampling); do not claim either. Fans say sinking ships may vanish, flip, or sink at an
angle (S6, one player's piece). Hull damage: holes below the waterline flood the bottom until the ship sinks; larger holes
let in more and take longer to patch; each ship has a hull level below and one above the waterline; above-waterline holes
do not flood unless the water is high enough, a high wave, or a Cursed Ballastball (https://seaofthieves.wiki.gg/wiki/Hull, S5).

**Other references.**
- Kerner (Avalanche, JC3): clip hull triangles at the waterline, hydrostatic force per triangle, under 1 ms per boat;
  hydrostatics alone "makes the boat bob up and down like a spring" (Part 1, S7). Part 2 adds the three forces that make a
  boat: viscous (ITTC 1957 line), pressure drag ("feels like the boat is in mud" if too high), and slamming (stop the motion
  in one frame for violent entries, blended by a transition function) (Part 2, S7b). Note: R25 attributed these to Part 1;
  they are Part 2.
- UE5 `UBuoyancyComponent`: spherical pontoons, vertical and second-order damping, linear and quadratic drag, angular
  drag, max buoyant force, debug draw `r.Water.DebugBuoyancy 1` (S17).
- AC4: buoyancy probes sample the ship's water-entry speed to size and time splash particles; a small displacement mask
  pushes water down under the hull (anonymous developer quoted at S8, secondhand).

**What Scrib has.** **Built**: pontoon buoyancy. `sf_water::buoyancy` (BY-1), `sf_physics::pontoons` (BY-2), `push_at` (BY-3,
`sf_physics/src/push.rs:22`), `sf_buoyancy_bevy` `Floater` (BY-4, `lib.rs:215`), corpses/items floating (BY-6/7), `EnteredWater`
(BY-8), cost for 32 crates x 8 pontoons measured (BY-9) (`docs/ledger/water.md:5-14`). R25 said 3.7 was not built; that is
out of date. **Specced, not built**: Kerner hull, per-query minimum wavelength (`water.md:141-143` still drops short
cascades), the ship force model, damage/sinking.

**Gap / candidate rows.**
- G2.1 Per-query minimum wavelength in the CPU twin so a 3 m rowboat sees cascades 1-2 -> `sf_water` (R25 SHP-4).
- G2.2 Hero-hull buoyancy (Kerner triangles + viscous, pressure drag, slamming from Part 2) as a per-body flag -> `sf_water`
  (R25 SHP-5); pontoons (built) stay for rowboats and debris.
- G2.3 Hull collision with rocks/other ships: ordinary rapier contacts on a low-poly physics hull; a "hull hit" message
  with impulse feeds damage -> `sf_physics_bevy` + `sf_vessel`. No SoT source on details; design from rapier (S18 Cargo.toml:131).
- G2.4 Damage model: holes as data (position, size, above/below the waterline), flood rate by size, plank repair time by
  size (S5 gives only the relations) -> `sf_vessel`.
- G2.5 Dev overlay drawing the CPU water surface and pontoons over the render (UE has one, S17; R25 asked for the same).

## 3. Characters on a moving deck

**SoT technique (sourced).** Public record is thin: a reviewer remarked that characters did not clip while the ship rocked
(S15, weak). The deck-local crew navmesh is "baked deep into the ocean" and not moved; "each coordinate on the navigation
mesh is transposed from the ocean floor onto the ships deck and hull", following the ship's rotation (S3). Rare gave no talk
on the character-on-ship movement model. The SIGGRAPH talk shows the bow sensors and the deck surface, not movement (T:90-113).
Climbing aboard: ladders on the sides (S2); the harpoon pulls players on (S2). The wiki page does not describe boarding
from the water otherwise (S2).

**Other references.** UE CMC: a character on another actor uses `ReplicatedBasedMovement` and the server adjusts relative
to the base (S19, thin). Star Citizen's "physics grids" for multicrew ships exist (title and intro only; the Comm-Link text
did not load, S20): read before citing details. Our spec already compares rapier KCC, Jolt `CharacterVirtual` and UE
(`interaction-vehicles.md:39-52`).

**What Scrib has.** **Built (IN11a-IN11c2g, IN20)**: ground hit carries body, point velocity, angular velocity and base pose
(`sf_controller/src/probe.rs:69`); `Locomotion::ride_base` carries the rider; swept vertical rides; crush; mass-threshold pushes;
`DeckBody` bodies take no character force (`interaction-vehicles.md:79`, `:85-131`, roadmap `travel.md:118-129`).
**Specced, not built**: pitching/rolling full-rotation ride (IN11c3a), deck frame volume + rebase (IN11c3b), deck presentation
(IN21), seat links (IN7), passenger state (IN24), deck-local nav (IN22), swim climb-out (SW-10 is the *ledge* mantle only,
`swimming.md:163-173`; no ship ladder from water). Fly/Swim never ride (`interaction-vehicles.md` IN11c2e), so a swimmer is
world-fixed, which is right.

**Gap / candidate rows.**
- G3.1 Build IN11c3a/b and IN21 first; they are the jitter-free deck and the camera. Already rowed; raise priority.
- G3.2 **Boarding from water**: a `boarding` entrance (ladder slot at the hull side, below the waterline) usable from
  `Swim`, handing to `Docked` -> `sf_interaction`, `sf_controller` (swim-to-ladder); plus a ship-local "overboard" respawn rule
  (jump off, tread water, climb back). New row under IN43/SW-10.
- G3.3 Ship-local frame while the ship moves fast: the deck frame volume must include the open sky above the deck, so jumps
  from the rigging land (IN11c3b covers volume + margin `move.base.frame_margin_m`).
- G3.4 Cannon/aim: camera and aim use the ship-local frame, plus ship velocity added to projectiles -> `sf_action`/`sf_camera`.

## 4. Water inside the hull

**SoT technique (sourced).** *Hiding the sea inside the hull*: no public Rare source (R25 says the same; nothing new found).
*Interior water when holed*: below-waterline holes flood the lower deck and the ship sinks when enough water is in (S5);
rain and Chest-of-Sorrow tears also add water, bailed by bucket (search summaries, S21). Water bailed out must be thrown
overboard; thrown on deck it collects again (S21). A player's observation: interior water "changes in stages rather than
continuously", is "pretty arbitrary" next to the ocean, and interior and exterior levels only match when the ship sinks (S6;
opinion piece, not Rare). Rare's *deck* water is a real sim: a height field representing the deck (512x1024) with a two-pass
shallow-water step, "assuming the deck is leaky" so volume need not be conserved; pass 1 outflow biased by the deck normal
so water rolls with the rocking, pass 2 inflow; water in the blue channel, wetness in green, both decaying; a normal map and
spec/gloss/diffuse blend from it; triggered by bow sensors when the ship crashes into waves; 0.2 ms per ship, one ship at a
time (T:90-113, S1 transcript).

**Other references.** AC4 (depth-only "lid" drawn into the depth buffer, fails when waves rise above the lid; stencil needs
a flat water level) (https://simonschreibt.de/gat/black-flag-waterplane/, S8). HDRP excluder: a mesh child of the boat that
"marks pixels on screen that should not receive a water surface", from above only (S9). Crest: clip data 0-1, holes >0.5, from
SDF primitives or the vessel's convex hull; "Portals & Volumes" also clip the underwater volume (S10). Subnautica reportedly
uses a signed distance field to clip water inside the pod (S8, a commenter). Minecraft's old hidden-belly boats flooded
"until they got too low" (S8, a commenter). Stormworks: open volumes flood instantly (S14).

**What Scrib has.** **Nothing built**: no exclusion volume anywhere in `sf_water*` (grep for exclusion returns no files).
Specced in R25 section 5 only. Pool-type water bodies exist (`water-bodies.md`, spec) and `sf_water` has a body BVH
(`water.md:599`). Underwater medium and waterline are built (`water-underwater.md`).

**Gap / candidate rows** (R25 SHP-1..3, SHP-9, SHP-10 stay valid; additions):
- G4.1 **Exclusion volumes**: ship-space convex volumes in the CPU `WaterQuery` and per-fragment discard in the water shader
  (works at any wave height, from inside, for rowboats; the AC4/HDRP/Crest failure modes in S8/S9/S10 are exactly the
  cases this avoids) -> `sf_water`, `sf_water_bevy`.
- G4.2 **Compartment flood model** (new, simpler than R25's body model): per vessel, N compartments with a scalar water
  volume; hole flow in by size and head, bucket out by fixed volume, rain adds, added mass at the compartment centroid;
  published to G4.1 as the interior level. SoT's interior is staged, not physical (S6), so skip free-surface sloshing in v1
  -> `sf_vessel`.
- G4.3 **Deck water sim** as an option (T:90-113): a small leaky heightfield per near ship, 0.2 ms; also the in-hull
  puddle surface. A WESL compute pass in `sf_water_bevy`; one ship at a time as Rare does.
- G4.4 Bucket interaction (fill from the sea or interior level, throw overboard, throw on deck = returns) as a carry+use
  item -> `sf_interaction` + `sf_vessel` (IN16/IN34 area).
- G4.5 Sinking: when flood fraction passes a threshold the ship's buoyancy mass grows and it goes down; loot and
  barrels become free floaters (SoT loot floats and later sinks again, S6; our items already float, BY-6).

## 5. Loose objects on the deck

**SoT technique (sourced).** No public Rare source on how deck objects are held. Wiki: each ship has barrel types
(cannonball, food, plank) (https://seaofthieves.wiki.gg/wiki/Barrels, via search summary, S12); loot is lighter than water
and floats, barrels first, and un-collected loot starts sinking again (S6). Cannonballs are physics objects whose path
depends on ship velocity and roll (S12). Whether barrels slide is not stated anywhere I found. The only Rare quote is the
chest remark: a more realistic chest was tried but costs "precious CPU cycles" (S1).

**Other references.** Our own design, R25 section 4 ("deck-resting": a dynamic body that has rested on a vessel becomes
kinematically attached at a ship-local pose, released on hit, tilt past the friction angle, or pick-up), plus UE's based
movement for characters (S19) and, for physics grids, Star Citizen (S20, details unread).

**What Scrib has.** Held item = "kinematic in holder space" (`net.md:127`). `DeckBody` layer bit (`interaction-vehicles.md:79`).
Dynamic pushes by mass (IN11c2d). **No deck-resting rule built or specced outside R25.**

**Gap / candidate rows.**
- G5.1 Deck-resting loose objects (R25 SHP-7): `sf_physics` attach on rest, release on hit/tilt/pick-up; base-relative saves
  and replication come with IN24.
- G5.2 Heavy cargo shifts the centre of mass (fans, S16): derive vessel COM and mass from attached objects' masses
  (deck-resting bodies still count) -> `sf_vessel`.
- G5.3 Containers (chests) on deck as deck-resting bodies, not kinematic, until dragged or hit.

## 6. Ocean rendering

**SoT technique (sourced), all from the talk (T:n, S1).**
- Tessendorf FFT; not physically based shading; stylisation limited to foam; SSS boosted beyond realistic (T:54-60).
- SSS: the choppiness vertex offsets give a mask for the wave sides; light x view dot product gives the SSS term (T:65-67).
- Foam: Jacobian determinant, injected where it goes negative into a tiling render target, biased down to get more foam, then
  progressively blurred frame by frame so sharp crests soften; blended from a high-frequency texture at the crest to a
  low-frequency one (T:68-80).
- Spray: "the same [crest signal] where we generate foam to generate some particles off the top of the waves" (T:80-83).
  Storm = bigger amplitude and more bias (T:80-83).
- Reflections: no SSR, planar reflections for the ocean (T:40-41). Cost: the surface draw near 8 ms on Xbox One when the
  sea fills the screen (T:84-89).
- Wake and intersection foam: render the mesh to a second target, compare its depth with scene depth, additively blend with
  the previous frame and blur; a window that travels with the player; under 0.1 ms (T:114-141).
- Ropes: solved as catenary curves from start, end and length, not simulated (T:245-326).
- Sync: MCV states Rare needed water "synchronised for each player" so everyone sees the same waves in naval battles
  (https://mcvuk.com/?p=61071, S22). That is MCV's narration, not a Rare quote (R25 treated it as a quote).

**Other references.** HDRP: height or displacement scattering and a "direct light tip" term (`WaterSystem-Properties`, quoted
in R25 section 6, S23, not re-read here). bevy-aqua: Gerstner and FFT waves, depth-aware transmission, foam, GPU surface
queries; targets Bevy 0.19 (S24, not confirmed for 0.20).

**What Scrib has.** Built: whitecap Jacobian foam, shore/breaker foam (SF-1), contact foam, SSPR reflections
(`water_material.wesl:12-14,290-294`), underwater medium/caustics/lens (`sf_water_bevy/src/{medium,caustics,lens}.rs`), rain
rings (`rain.rs`). Crest light is only a height boost (R25: `water_material.wesl:360-361`; I did not find a crest SSS term).
No spray: `WaterSplash` appears in no crate (grep). No wake window, no iWave ripples (specced, `water.md:73`).

**Gap / candidate rows** (storm-sea lane owns the whole-ocean ones; ships only add hull ones):
- G6.1 Crest SSS term (choppiness mask x light/view phase x sun, shadowed) -> `sf_water_bevy` (storm lane).
- G6.2 Persistent progressively blurred foam target with crest-to-body texture blend -> storm lane.
- G6.3 Spray emitter from the foam/Jacobian signal; GPU billboards in a camera window -> storm lane; hull splashes from
  bow sensors (G2/G4) reuse it (R25 SHP-11).
- G6.4 Wake window: depth-intersection plus hull-waterline foam into a travelling target; shared with the R3 emitter path.
- G6.5 No SSR is needed: SoT shipped planar-only (T:40-41) and we have SSPR; do not spend a row on SSR (confirms R25 section 6).

## 7. Networking of ships

**SoT technique (sourced).** No Rare statement on ship authority or prediction was found in this run (searches returned only
a player's forum guess that the server simulates and clients show a predicted state, S25, unofficial). Wave sync: MCV's
statement above (S22). Physics runs on a budget: "one of the most expensive things we do" (S1). Hence all of what follows is
our own design.

**Other references.** UE CMC `ReplicatedBasedMovement` for based characters (S19). Our own rules: host-authoritative with
client prediction of the own character only; "held item = predicted with its holder (kinematic in holder space)"
(`net.md:31-41,125-127`); the ocean "pure function of (seed, spectrum inputs, time)" (`water.md:145`) and buoyancy
"waves a function of the twin time, the same on host and clients; floaters are host-authoritative dynamic bodies"
(`buoyancy.md:178-182`).

**What Scrib has.** Rules and the determinism contract (above). Vessel state, passenger base-relative replication (IN24) and
the net crate (N2) are not built.

**Gap / candidate rows.**
- G7.1 Ship = one host-authoritative dynamic body; clients snapshot-interpolate its pose; the local player predicts only the
  own character in the deck frame (character pose is base-local, so a ship snapshot never snaps the rider) -> `sf_net` + IN24.
- G7.2 Station inputs as commands with tick ids (wheel angle, sail len/angle, anchor), host applies; the controls are state,
  not events, for late joiners -> `sf_vessel_bevy`.
- G7.3 Deterministic wave clock shared: the host's time base in the snapshot (water.md:145); a test that host and client CPU
  twins agree within 1 cm at one tick.
- G7.4 Flood compartment volumes and holes replicate as small state; deck sim and spray are presentation, never replicated.

## 8. Other references (one or two per topic, sourced)

- Controls/wind: Valheim mod docs (S13, community). Stormworks wiki on flooding (S14). Not enough from Skull and Bones, Sailwind,
  Atlas: the searches returned nothing usable; I did not use them.
- Physics: Kerner Parts 1-2 (S7, S7b); UE Buoyancy (S17).
- Deck: UE CMC (S19); Rare's own deck sim (T:90-113).
- Hull masking: AC4 (S8), HDRP (S9), Crest (S10).
- AI crew on deck: Thompson (S3).

## 9. Reuse check (Bevy 0.20 and crates; we are GPL-3.0-or-later)

- **Bevy:** no ocean, buoyancy or vessel in the engine (R25 section 3; Bevy SSR is deferred-only, `bevy_pbr/src/ssr/mod.rs:54-80`
  per R25, not re-read here). Nothing to reuse natively.
- **bevy-tnua 0.33.2** (2026-11-06) depends on `bevy ^0.20`, MIT or Apache-2.0, "moving platforms" and "rotating platforms"
  listed (https://docs.rs/crate/bevy-tnua/latest, S26). It is a floating (dynamic) controller, tied to avian or rapier
  backends; we have our own kinematic mover on rapier with base ride and pitching-deck rules (IN11), so it would be a second
  controller model. Not adopted; useful as a cross-check of behaviours only.
- **avian:** `avian3d 0.7.0`, no buoyancy (our BY-R, `docs/ledger/water.md:14`); no avian in the workspace (rapier3d 0.36.1,
  root `Cargo.toml:131` per R25). Not adopted.
- **Ocean crates:** `bevy-aqua` (Bevy 0.19 per its pages, GPU surface queries, foam, Gerstner and FFT, S24) and `bevy_fft`
  v0.1.0 (S24). Licences not checked in this run; both would duplicate `sf_water`'s built FFT, twin and queries. `bevy_water`
  stops at Bevy 0.17 (S24). Decision: own `sf_water`.
- **Spray:** `bevy_hanabi` 0.20.0 (R25, MIT/Apache) remains the candidate; not re-verified here.
- **Buoyancy crates:** none maintained (`docs/ledger/water.md:14`).

## Candidate build order (by system)

**Vehicles / interaction** (rows exist unless marked new)
1. IN11c3a, IN11c3b, IN21 (deck ride and presentation) - the jitter-free deck and camera.
2. IN7 seat links, IN43 ladder slots; **new V-LAD** ladder entrance from `Swim` at the hull side (boarding from water).
3. SHP-0 `vessels.md` spec (controls as data, force model, compartments, deck-resting, net).
4. SHP-8 stations (wheel, cleats, pulleys, capstan with crew multiplier), IN34 levers as the base.
5. IN22 deck-local nav; AI crew stations (they man cannons, not bail, S3).
6. IN24 passenger state; **new V-BKT** bucket item (fill, throw overboard).

**Buoyancy / physics**
1. SHP-4 min-wavelength queries (rowboats), G2.1.
2. SHP-6 `sf_vessel` forces (sail thrust from apparent wind, keel, rudder, anchor); exact tests on symmetry, anchor, no-wind.
3. SHP-5 Kerner hull + Part 2 forces for hero hulls; dev surface overlay (G2.5).
4. SHP-9 holes, compartment flood, sinking (G2.4, G4.2, G4.5).
5. SHP-7 deck-resting loose objects (+ COM from cargo, G5.2).

**Water rendering**
1. SHP-1/2/3 exclusion volumes (CPU query, shader discard, hull cook).
2. SHP-10 interior pool surface; optional deck heightfield sim (G4.3).
3. Storm lane: crest SSS, persistent foam, spray emitter (G6.1-6.3); then hull splashes and wake window (SHP-11, G6.4).

**Net**
1. Vessel as one host-authoritative body with snapshot interpolation and base-relative passenger replication (IN24).
2. Station commands with tick ids; shared wave clock test (G7.2, G7.3).
3. Compartment/hole replication (G7.4).

## Contradictions and corrections

- R25 section 3 and section 8 say buoyancy 3.7 is not built; it is (BY-1..9, `docs/ledger/water.md:5-14`).
- R25 gives viscous, pressure drag and slamming to Kerner's Part 1; Part 1 covers hydrostatics only, the rest is Part 2 (S7, S7b).
- R25 quotes MCV for wave sync; the sentence is MCV's narration, not a Rare statement (S22).
- R25 section 5 models flooded hulls as a local pool body with a physical flood model; the only public evidence on SoT (a
  player's piece, S6) is of a staged interior level decoupled from the sea. Prefer the compartment scalar in G4.2.
- `travel.md:33` says ships are frozen; the owner has now asked for them, so SHP-0 can start.
- `water.md:141-143` drops short cascades for the CPU twin; true for ships of 30 m, not for rowboats (R25; G2.1).
- No public Rare source exists for ship physics, hull masking, loose-object handling or netcode. Do not cite SoT for those.

## Sources

S1 transcript `D:\Gamedev\Godotwind\godotwind_ocean_lab_bdbd6f6\docs\reference\transcript_sea_of_thieves.md`; talk PDF
https://history.siggraph.org/wp-content/uploads/2022/09/2018-Talks-Ang_The-Technical-Art-of-Sea-of-Thieves.pdf; video
https://www.youtube.com/watch?v=y9BOz2dFZzs; wccftech Rare Q&A https://wccftech.com/rare-big-ambitions-ai-sea-of-thieves/
S2 https://seaofthieves.wiki.gg/wiki/Ships
S3 https://www.gamedeveloper.com/design/how-megaladons-krakens-and-skeleton-ships-work-in-sea-of-thieves-part-3-of-4-
S4 https://www.windowscentral.com/sea-thieves-ship-guide (search summary only)
S5 https://seaofthieves.wiki.gg/wiki/Hull
S6 https://spuf.org/2023/07/21/the-sea-in-sea-of-thieves/
S7 https://www.gamedeveloper.com/programming/water-interaction-model-for-boats-in-video-games ; S7b the same URL with `-part-2`
S8 https://simonschreibt.de/gat/black-flag-waterplane/
S9 https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@15.0/manual/WaterSystem-waterexcluder.html
S10 https://crest.readthedocs.io/en/stable/user/clipping.html
S11 https://www.seaofthieves.com/community/forums/topic/99795/physics-based-sailing-mechanics-with-diagrams (search summary; 403)
S12 https://seaofthieves.wiki.gg/wiki/Cannon , https://seaofthieves.wiki.gg/wiki/Barrels (search summaries)
S13 Valheim community: https://thunderstore.io/c/valheim/p/P377Y/Smooth_Sailing/ , https://thunderstore.io/c/valheim/p/SirRomey/HelmWind/ (search summaries)
S14 https://stormworks.fandom.com/wiki/Gameplay/Mechanics/Buoyancy (search summary)
S15 https://www.engadget.com/2018-02-13-sea-of-thieves-preview.html (search summary); https://www.fandom.com/articles/sea-of-thieves-water (402)
S16 https://www.seaofthieves.com/community/forums/topic/76055/ship-physics (search summary)
S17 https://dev.epicgames.com/documentation/en-us/unreal-engine/water-buoyancy-component-in-unreal-engine
S18 `D:\Gamedev\Bevyrrowind\Cargo.toml`; R25 `docs/research/gameplay-2026-11-25/ships.md`
S19 https://dev.epicgames.com/documentation/en-us/unreal-engine/understanding-networked-movement-in-the-character-movement-component-for-unreal-engine
S20 https://starcitizen.tools/Comm-Link:BTS_-_Multicrew_%26_Physics_Grids (intro only)
S21 https://seaofthieves.wiki.gg/wiki/Buckets , https://pcgamesn.com/sea-of-thieves/sea-of-thieves-exploit-chest-of-sorrow (search summaries)
S22 https://mcvuk.com/?p=61071
S23 HDRP water properties https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@14.0/manual/WaterSystem-Properties.html (via R25, not re-read)
S24 https://lib.rs/crates/bevy-aqua ; https://docs.rs/bevy_fft/latest/bevy_fft/ ; https://crates.io/keywords/ocean (search summaries)
S25 https://www.seaofthieves.com/community/forums/topic/143089/still-love-the-game-but-please-fix-it (search summary, unofficial)
S26 https://docs.rs/crate/bevy-tnua/latest
Our files: `superfargoth/docs/specs/{interaction-vehicles,interaction,buoyancy,water,water-underwater,swimming,net}.md`,
`docs/roadmaps/{travel,interaction}.md`, `docs/ledger/water.md`, `superfargoth/crates/sf_controller/src/probe.rs:69`,
`superfargoth/crates/sf_physics/src/push.rs:22`, `superfargoth/crates/sf_buoyancy_bevy/src/lib.rs:215`,
`superfargoth/crates/sf_water_bevy/src/shaders/water_material.wesl`, `docs/wishlist/06-physics.md:80-93`.
