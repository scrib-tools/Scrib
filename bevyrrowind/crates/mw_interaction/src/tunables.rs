//! The adapter's tunables (CONTRIBUTING "No hardcoded tunables", tunables.md): declared here
//! (Bevy-free), registered and bound by the game shell (`IN32b`/`IN32c`), read by the pure code through
//! [`FurnitureParams`] (defs) and [`MeasureParams`] (the bake's measuring, `IN32b1`), defaults straight
//! from the declarations, so no value is written twice.
//!
//! Switches: `mw.rules.interaction.sit`, `.snuff`, `.break` and `.bash` so far; the other `mw.rules.interaction.*` switches
//! (interaction-adapter.md "Morrowind has none of this") land with their slices.

use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};

/// A gameplay length (net `Gameplay`, scope `Dev`, source `Guess`, metres): defs are built when
/// cells load, so a change applies to defs built after it.
const fn length(d: Def<f32>) -> Def<f32> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Respawn).unit(Unit::Meters)
}

/// `mw.rules.interaction.sit`: census furniture (seats, beds, tables, counters) gets pose slots.
/// Off = no def, so the furniture is inert as in vanilla (the Classic preset turns it off).
pub const SIT: Def<bool> = def!(bool "mw.rules.interaction.sit" = true)
    .help("Census furniture (seats, beds, tables, counters) can be sat, lain or leant on; off = inert as in vanilla (Classic)")
    .source(Source::Owner("modern first, classic behind a seam (CONTRIBUTING \"Design constraints\")"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Respawn);

/// `mw.rules.interaction.snuff`: fire lights can be snuffed and relit (`crate::light`, `IN19c`). Off =
/// no light verbs, inert as in vanilla (the Classic preset turns it off); the lights stay gameplay
/// lights for the AI.
pub const SNUFF: Def<bool> = def!(bool "mw.rules.interaction.snuff" = true)
    .help("Candles, lanterns and other fire lights can be snuffed and relit; off = inert as in vanilla (Classic)")
    .source(Source::Owner("modern first, classic behind a seam (CONTRIBUTING \"Design constraints\")"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Respawn);

/// `mw.rules.interaction.break`: crates, barrels, urns, sacks, pottery and glass break
/// (`crate::breakable`, `IN38a`). Off = no destructible def and no damage rows: nothing breaks, as in
/// vanilla (the Classic preset turns it off).
pub const BREAK: Def<bool> = def!(bool "mw.rules.interaction.break" = true)
    .help("Crates, barrels, urns, sacks, pottery and glass can be broken; off = unbreakable as in vanilla (Classic)")
    .source(Source::Owner("everything breakable breaks, pottery too (interaction-adapter.md \"Breakables\")"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Respawn);

/// A breakable's health or damage factor (net `Gameplay`, scope `Dev`, source `Guess`): defs are
/// built when cells load, so a change applies to defs built after it; the rows apply when the shell
/// refills its rules.
const fn breaking(d: Def<f32>) -> Def<f32> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Respawn)
}

/// A breakable class's health, hit points.
const fn break_hp(d: Def<f32>) -> Def<f32> {
    breaking(d.range(0.5, 500.0))
}

pub const BREAK_CRATE_HP: Def<f32> = break_hp(def!(float "mw.rules.interaction.break_crate_hp" = 15.0)
    .help("Health of a breakable crate (hit points, before the damage factors)"));
pub const BREAK_BARREL_HP: Def<f32> = break_hp(def!(float "mw.rules.interaction.break_barrel_hp" = 20.0)
    .help("Health of a breakable barrel (hit points): a few arrows at x0.25"));
pub const BREAK_URN_HP: Def<f32> = break_hp(def!(float "mw.rules.interaction.break_urn_hp" = 10.0)
    .help("Health of a clay urn, container or decorative (hit points)"));
pub const BREAK_SACK_HP: Def<f32> = break_hp(def!(float "mw.rules.interaction.break_sack_hp" = 8.0)
    .help("Health of a breakable sack (hit points)"));
pub const BREAK_POTTERY_HP: Def<f32> = break_hp(def!(float "mw.rules.interaction.break_pottery_hp" = 2.0)
    .help("Health of loose pottery (redware, pots, plates, cups; hit points)"));
pub const BREAK_GLASS_HP: Def<f32> = break_hp(def!(float "mw.rules.interaction.break_glass_hp" = 1.0)
    .help("Health of loose glass (bottles, flasks, glassware; hit points)"));

/// A damage kind's factor on breakables.
const fn break_factor(d: Def<f32>) -> Def<f32> {
    breaking(d.range(0.0, 4.0).unit(Unit::Ratio))
}

pub const BREAK_BLUNT: Def<f32> = break_factor(def!(float "mw.rules.interaction.break_blunt" = 1.0)
    .help("Blunt weapon damage factor on breakables (wood, clay, glass, cloth)"));
pub const BREAK_BLADE: Def<f32> = break_factor(def!(float "mw.rules.interaction.break_blade" = 0.5)
    .help("Blade damage factor on breakables"));
pub const BREAK_ARROW: Def<f32> = break_factor(def!(float "mw.rules.interaction.break_arrow" = 0.25)
    .help("Arrow and bolt damage factor on breakables (a barrel takes a few arrows)"));
pub const BREAK_HAND: Def<f32> = break_factor(def!(float "mw.rules.interaction.break_hand" = 0.25)
    .help("Hand-to-hand damage factor on breakables"));
pub const BREAK_FIRE_WOOD: Def<f32> = break_factor(def!(float "mw.rules.interaction.break_fire_wood" = 1.5)
    .help("Fire damage factor on wooden breakables (crates, barrels)"));

/// A spilled container's contents (`crate::breakable` "Spill", `IN38b3c`; interaction-destruction.md
/// "Spill"): read when a break releases, so a change applies to the next break.
const fn spilling(d: Def<f32>) -> Def<f32> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Live)
}

pub const BREAK_SPILL_LOSS_KNEE: Def<f32> = spilling(def!(float "mw.rules.interaction.break_spill_loss_knee" = 0.5)
    .range(0.0, 4.0)
    .unit(Unit::Ratio)
    .help("Overkill (damage past zero / the breakable's health) below which a spill loses nothing: an ordinary smash"));
pub const BREAK_SPILL_LOSS_SPAN: Def<f32> = spilling(def!(float "mw.rules.interaction.break_spill_loss_span" = 2.0)
    .range(0.1, 8.0)
    .unit(Unit::Ratio)
    .help("Overkill past the knee over which a spill's loss ramps up to its maximum"));
pub const BREAK_SPILL_LOSS_MAX: Def<f32> = spilling(def!(float "mw.rules.interaction.break_spill_loss_max" = 0.9)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Largest share of each spilled stack destroyed by a vaporising hit (gold never breaks)"));
pub const BREAK_SPILL_HEALTH_PER_OVERKILL: Def<f32> =
    spilling(def!(float "mw.rules.interaction.break_spill_health_per_overkill" = 0.5)
        .range(0.0, 2.0)
        .unit(Unit::Ratio)
        .help("Share of a spilled weapon's or armour's full condition lost per unit of overkill"));
pub const BREAK_SPILL_HEALTH_MAX: Def<f32> = spilling(def!(float "mw.rules.interaction.break_spill_health_max" = 0.75)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Largest share of a spilled weapon's or armour's full condition one break takes"));
pub const BREAK_SPILL_RADIUS_M: Def<f32> = spilling(def!(float "mw.rules.interaction.break_spill_radius_m" = 0.25)
    .range(0.0, 1.0)
    .unit(Unit::Meters)
    .help("Radius around the broken container's origin its contents land in"));
pub const BREAK_SPILL_LIFT_M: Def<f32> = spilling(def!(float "mw.rules.interaction.break_spill_lift_m" = 0.3)
    .range(0.0, 1.0)
    .unit(Unit::Meters)
    .help("Height above the container's origin the first spilled stack starts falling from"));
pub const BREAK_SPILL_LAYER_M: Def<f32> = spilling(def!(float "mw.rules.interaction.break_spill_layer_m" = 0.05)
    .range(0.0, 0.3)
    .unit(Unit::Meters)
    .help("Extra height per spilled stack, so stacks do not start inside each other"));

/// `mw.rules.interaction.bash`: locked doors and containers can be bashed open by strength
/// (`crate::bash`, `IN37c`). Off = no `bash` verb on any def and no blows: vanilla (Classic). Lifetime
/// `Respawn`: the verb is read when a placement is indexed (interaction-adapter.md "Bashing").
pub const BASH: Def<bool> = def!(bool "mw.rules.interaction.bash" = true)
    .help("Locked doors and containers can be bashed open by strength; off = vanilla, only picks and spells (Classic)")
    .source(Source::Owner("modern first, classic behind a seam (CONTRIBUTING \"Design constraints\")"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Respawn);

/// `mw.rules.interaction.move_furniture` (IN6): the player can move furniture whose def has the `move` verb. Off until
/// its look passes.
pub const MOVE_FURNITURE: Def<bool> = def!(bool "mw.rules.interaction.move_furniture" = false)
    .help("The player can move chairs, benches and tables: light ones carried, heavy ones dragged; off = no Move action")
    .source(Source::Owner("off in the real game until validated (CONTRIBUTING \"Design constraints\")"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// How long a piece may take to come loose before the player's Move is given up.
pub const MOVE_WAIT_S: Def<f32> = def!(float "mw.interact.move_wait_s" = 0.5)
    .range(0.1, 3.0)
    .unit(Unit::Seconds)
    .help("A piece of furniture that is not loose this long after Move is left alone")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// A bash number (net `Gameplay`, scope `Dev`, source `Guess`, lifetime `Live`: the shell refills its
/// rules and the blow on a change).
const fn bashing(d: Def<f32>) -> Def<f32> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Live)
}

/// A blow kind's factor on locks.
const fn bash_factor(d: Def<f32>) -> Def<f32> {
    bashing(d.range(0.0, 4.0).unit(Unit::Ratio))
}

/// A material's damage threshold, force (the blow's own unit: strength-scaled weapon damage).
const fn bash_threshold(d: Def<f32>) -> Def<f32> {
    bashing(d.range(0.0, 100.0))
}

pub const BASH_BLUNT: Def<f32> = bash_factor(def!(float "mw.rules.interaction.bash_blunt" = 1.0)
    .help("Blunt weapon damage factor on a lock"));
pub const BASH_BLADE: Def<f32> = bash_factor(def!(float "mw.rules.interaction.bash_blade" = 0.5)
    .help("Blade, axe and spear damage factor on a lock"));
pub const BASH_HAND: Def<f32> = bash_factor(def!(float "mw.rules.interaction.bash_hand" = 1.0)
    .help("Bare-handed damage factor on a lock"));
pub const BASH_THRESHOLD_METAL: Def<f32> = bash_threshold(def!(float "mw.rules.interaction.bash_threshold_metal" = 10.0)
    .help("Force under which a blow does nothing to a metal door or chest (a dwemer door resists a blade)"));
pub const BASH_THRESHOLD_STONE: Def<f32> = bash_threshold(def!(float "mw.rules.interaction.bash_threshold_stone" = 15.0)
    .help("Force under which a blow does nothing to a stone door"));
pub const BASH_SELF_PER_FORCE: Def<f32> = bashing(def!(float "mw.rules.interaction.bash_self_per_force" = 0.25)
    .range(0.0, 2.0)
    .help("Health a bare-handed basher loses per unit of force (never below 1 health)"));
pub const BASH_CONTENTS_RISK_PER_FORCE: Def<f32> =
    bashing(def!(float "mw.rules.interaction.bash_contents_risk_per_force" = 0.005)
        .range(0.0, 0.1)
        .unit(Unit::Ratio)
        .help("Chance per unit of force that each fragile item (potions, glass, pottery) in a bashed container breaks"));
pub const BASH_CONTENTS_RISK_MAX: Def<f32> = bashing(def!(float "mw.rules.interaction.bash_contents_risk_max" = 0.2)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Largest chance one blow breaks each fragile item in a bashed container"));
pub const BASH_FIST_FORCE: Def<f32> = bashing(def!(float "mw.rules.interaction.bash_fist_force" = 4.0)
    .range(0.0, 20.0)
    .help("Force of a bare-handed blow before strength (a level-10 lock, 20 hp, in five punches at Strength 50)"));

/// `mw.interact.bench_seat_m`: the width one sitter takes on a bench.
pub const BENCH_SEAT_M: Def<f32> = length(def!(float "mw.interact.bench_seat_m" = 0.55)
    .range(0.4, 1.0)
    .help("Width one sitter takes on a seat: a seat this many times wider gets that many places"));

/// `mw.interact.approach_m`: where a user stands to start an enter clip, out from the furniture's edge.
pub const APPROACH_M: Def<f32> = length(def!(float "mw.interact.approach_m" = 0.3)
    .range(0.1, 1.0)
    .help("Approach point of a furniture slot's entrance, out from the furniture's edge"));

/// `mw.interact.edge_seat_inset_m`: a bed-edge seat's root, in from the bed's front edge.
pub const EDGE_SEAT_INSET_M: Def<f32> = length(def!(float "mw.interact.edge_seat_inset_m" = 0.2)
    .range(0.0, 0.5)
    .help("Root of the seat on a bed's edge, in from the front edge"));

/// `mw.interact.counter_spacing_m`: room one user takes along a table or counter edge.
pub const COUNTER_SPACING_M: Def<f32> = length(def!(float "mw.interact.counter_spacing_m" = 0.6)
    .range(0.4, 1.5)
    .help("Room one standing user takes along a table or counter edge"));

/// `mw.interact.counter_stand_m`: a table or counter station's root, out from the edge.
pub const COUNTER_STAND_M: Def<f32> = length(def!(float "mw.interact.counter_stand_m" = 0.3)
    .range(0.1, 0.6)
    .help("Root of a standing or leaning user at a table or counter, out from its edge"));

/// `mw.interact.floor_seat_band_m`: a seat whose top is lower than this above the floor is sat on
/// from the floor (clip family `seat.floor`, cross-legged or kneeling), whatever its shape.
pub const FLOOR_SEAT_BAND_M: Def<f32> = length(def!(float "mw.interact.floor_seat_band_m" = 0.3)
    .range(0.1, 0.5)
    .help("A seat whose top is lower than this above the floor is sat on from the floor (clip family seat.floor)"));

/// A bake-time measuring threshold (`IN32b1`, [`crate::measure()`]): net `Gameplay` (the defs feed
/// gameplay), scope `Dev`, source `Guess`, lifetime `Bake` (part of the bake key).
const fn measuring(d: Def<f32>) -> Def<f32> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Bake)
}

/// `mw.interact.measure.backrest_above_m`: geometry this far above a seat's top is backrest (or
/// arms), m.
pub const BACKREST_ABOVE_M: Def<f32> = measuring(def!(float "mw.interact.measure.backrest_above_m" = 0.2)
    .range(0.05, 0.5)
    .unit(Unit::Meters)
    .help("Geometry this far above a seat's top counts as its backrest (or arms) when the bake finds the seat's front"));

/// `mw.interact.measure.backrest_offset`: how far off-centre the backrest geometry must sit, as a
/// share of the half footprint, for its side to be the back.
pub const BACKREST_OFFSET: Def<f32> = measuring(def!(float "mw.interact.measure.backrest_offset" = 0.3)
    .range(0.1, 0.9)
    .unit(Unit::Ratio)
    .help("Backrest geometry this far off a seat's centre (share of the half footprint) makes that side the back; less = no backrest"));

/// `mw.interact.measure.upright_min_area`: least area of backrest or headboard geometry, as a
/// share of the footprint area, for it to count.
pub const UPRIGHT_MIN_AREA: Def<f32> = measuring(def!(float "mw.interact.measure.upright_min_area" = 0.1)
    .range(0.01, 1.0)
    .unit(Unit::Ratio)
    .help("Backrest or headboard geometry needs this much area (share of the footprint area) to count; less = the fallback side"));

/// `mw.interact.measure.bench_aspect`: a seat with no backrest this many times longer than deep is
/// a bench, used from a long side.
pub const BENCH_ASPECT: Def<f32> = measuring(def!(float "mw.interact.measure.bench_aspect" = 1.5)
    .range(1.1, 4.0)
    .unit(Unit::Ratio)
    .help("A backless seat this many times longer than deep is a bench and faces a long side; below it, a stool facing +Z"));

/// `mw.interact.measure.headboard_above_m`: geometry this far above a bed's top is a head- or
/// footboard, m.
pub const HEADBOARD_ABOVE_M: Def<f32> = measuring(def!(float "mw.interact.measure.headboard_above_m" = 0.15)
    .range(0.05, 0.6)
    .unit(Unit::Meters)
    .help("Geometry this far above a bed's top counts as a head- or footboard when the bake finds the head end"));

/// `mw.interact.measure.bed_end_share`: each end zone of a bed, as a share of its length.
pub const BED_END_SHARE: Def<f32> = measuring(def!(float "mw.interact.measure.bed_end_share" = 0.25)
    .range(0.1, 0.5)
    .unit(Unit::Ratio)
    .help("The head and foot zones of a bed, each this share of its length, where the boards are measured"));

/// `mw.interact.measure.head_share`: the head end's least share of the two ends' board area.
pub const HEAD_SHARE: Def<f32> = measuring(def!(float "mw.interact.measure.head_share" = 0.6)
    .range(0.5, 0.95)
    .unit(Unit::Ratio)
    .help("The end with at least this share of the two ends' board area is a bed's head; neither = the fallback (+ long axis)"));

/// A material's value (`crate::material`, `IN41a`; net `Gameplay`: fire and AI hearing read it,
/// scope `Dev`, source `Guess`, lifetime `Live`: the shell rewrites the material defs on a change).
/// Scale: `interact.fire.heat_per_s` 0.5/s at contact, `interact.noise.material_ref_m` 10 m.
const fn materials(d: Def<f32>) -> Def<f32> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Live)
}

/// An impact's noise reach on a material at the reference speed, m (0 = silent).
const fn impact_reach(d: Def<f32>) -> Def<f32> {
    materials(d.range(0.0, 50.0).unit(Unit::Meters))
}

/// The heat at which a material ignites, ratio (heat grows `heat_per_s x (1 - d / r)` near a fire).
const fn ignite_heat(d: Def<f32>) -> Def<f32> {
    materials(d.range(0.05, 20.0).unit(Unit::Ratio))
}

/// How long a material burns before it is spent, s.
const fn fuel(d: Def<f32>) -> Def<f32> {
    materials(d.range(1.0, 1200.0).unit(Unit::Seconds))
}

pub const MATERIAL_WOOD_REACH_M: Def<f32> = impact_reach(def!(float "mw.interact.material.wood.impact_reach_m" = 10.0)
    .help("How far an impact on wood is heard (at the reference speed)"));
pub const MATERIAL_CLOTH_REACH_M: Def<f32> = impact_reach(def!(float "mw.interact.material.cloth.impact_reach_m" = 4.0)
    .help("How far an impact on cloth (rugs, bedrolls, sacks) is heard"));
pub const MATERIAL_STRAW_REACH_M: Def<f32> = impact_reach(def!(float "mw.interact.material.straw.impact_reach_m" = 3.0)
    .help("How far an impact on straw (hay, baskets) is heard"));
pub const MATERIAL_CLAY_REACH_M: Def<f32> = impact_reach(def!(float "mw.interact.material.clay.impact_reach_m" = 12.0)
    .help("How far an impact on clay (urns, pottery) is heard"));
pub const MATERIAL_GLASS_REACH_M: Def<f32> = impact_reach(def!(float "mw.interact.material.glass.impact_reach_m" = 14.0)
    .help("How far an impact on glass is heard"));
pub const MATERIAL_METAL_REACH_M: Def<f32> = impact_reach(def!(float "mw.interact.material.metal.impact_reach_m" = 16.0)
    .help("How far an impact on metal (Dwemer and iron furniture) is heard"));
pub const MATERIAL_STONE_REACH_M: Def<f32> = impact_reach(def!(float "mw.interact.material.stone.impact_reach_m" = 10.0)
    .help("How far an impact on stone is heard"));
pub const MATERIAL_GRASS_REACH_M: Def<f32> = impact_reach(def!(float "mw.interact.material.grass.impact_reach_m" = 0.0)
    .help("How far an impact on grass is heard (0 = silent)"));
pub const MATERIAL_WOOD_IGNITE: Def<f32> = ignite_heat(def!(float "mw.interact.material.wood.ignite_heat" = 3.0)
    .help("Heat at which wood ignites (6 s touching a fire, 12 s at half its spread radius)"));
pub const MATERIAL_CLOTH_IGNITE: Def<f32> = ignite_heat(def!(float "mw.interact.material.cloth.ignite_heat" = 1.0)
    .help("Heat at which cloth ignites"));
pub const MATERIAL_STRAW_IGNITE: Def<f32> = ignite_heat(def!(float "mw.interact.material.straw.ignite_heat" = 0.5)
    .help("Heat at which straw ignites (1 s touching a fire)"));
pub const MATERIAL_GRASS_IGNITE: Def<f32> = ignite_heat(def!(float "mw.interact.material.grass.ignite_heat" = 0.75)
    .help("Heat at which grass ignites"));
pub const MATERIAL_WOOD_FUEL_S: Def<f32> = fuel(def!(float "mw.interact.material.wood.fuel_s" = 120.0)
    .help("How long burning wood lasts before it is spent"));
pub const MATERIAL_CLOTH_FUEL_S: Def<f32> = fuel(def!(float "mw.interact.material.cloth.fuel_s" = 40.0)
    .help("How long burning cloth lasts before it is spent"));
pub const MATERIAL_STRAW_FUEL_S: Def<f32> = fuel(def!(float "mw.interact.material.straw.fuel_s" = 20.0)
    .help("How long burning straw lasts before it is spent"));
pub const MATERIAL_GRASS_FUEL_S: Def<f32> = fuel(def!(float "mw.interact.material.grass.fuel_s" = 15.0)
    .help("How long burning grass lasts before it is spent"));

/// A debris cut value (`crate::debris`, `IN1d`; net `Presentation`: debris is cosmetic, every client
/// cuts its own; lifetime `Respawn`: a set is cut once per base, at its first break, so a change
/// applies to sets cut after it).
const fn cutting(d: Def<f32>) -> Def<f32> {
    d.scope(Scope::Dev).net(Net::Presentation).lifetime(Lifetime::Respawn)
}

/// A breakable material's debris wall thickness, m.
const fn wall(d: Def<f32>) -> Def<f32> {
    cutting(d.source(Source::Guess).range(0.001, 0.2).unit(Unit::Meters))
}

/// A breakable material's density, kg/m^3 (no `Unit` for it: the name's `_kg_m3` says it).
const fn density(d: Def<f32>) -> Def<f32> {
    cutting(d.range(10.0, 10_000.0))
}

/// The solid densities table of the Engineering Toolbox website (wood, clay, glass, iron).
const DENSITY_SOURCE: Source = Source::Reference("Engineering ToolBox, densities of solids (softwood ~500, clay ~2000, glass ~2500, iron ~7850)");

/// `mw.interact.debris.piece_m`: the length a debris strip aims for along a face's longer side.
pub const DEBRIS_PIECE_M: Def<f32> = cutting(def!(float "mw.interact.debris.piece_m" = 0.25)
    .source(Source::Guess)
    .range(0.05, 2.0)
    .unit(Unit::Meters)
    .help("Debris of a broken object: length a strip aims for along each face's longer side"));
/// `mw.interact.debris.pieces_max`: at most this many pieces per broken object.
pub const DEBRIS_PIECES_MAX: Def<u32> = def!(count "mw.interact.debris.pieces_max" = 8)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Respawn)
    .range(6, 64)
    .unit(Unit::Count)
    .help("Debris of a broken object: at most this many pieces (never fewer than one per face)");
/// `mw.interact.debris.gap_m`: inset of each piece on its cut and joint sides, so none touch at spawn.
pub const DEBRIS_GAP_M: Def<f32> = cutting(def!(float "mw.interact.debris.gap_m" = 0.005)
    .source(Source::Guess)
    .range(0.0005, 0.05)
    .unit(Unit::Meters)
    .help("Debris of a broken object: inset of each piece on its cut sides, so no two touch at spawn"));
pub const MATERIAL_WOOD_WALL_M: Def<f32> = wall(def!(float "mw.interact.material.wood.wall_m" = 0.03)
    .help("Debris: thickness of a broken wooden crate's or barrel's planks"));
pub const MATERIAL_CLAY_WALL_M: Def<f32> = wall(def!(float "mw.interact.material.clay.wall_m" = 0.012)
    .help("Debris: thickness of a broken urn's or pot's shards"));
pub const MATERIAL_GLASS_WALL_M: Def<f32> = wall(def!(float "mw.interact.material.glass.wall_m" = 0.005)
    .help("Debris: thickness of broken glass shards"));
pub const MATERIAL_CLOTH_WALL_M: Def<f32> = wall(def!(float "mw.interact.material.cloth.wall_m" = 0.004)
    .help("Debris: thickness of a torn sack's scraps"));
pub const MATERIAL_METAL_WALL_M: Def<f32> = wall(def!(float "mw.interact.material.metal.wall_m" = 0.004)
    .help("Debris: thickness of a broken barrel's hoops"));
pub const MATERIAL_WOOD_DENSITY: Def<f32> = density(def!(float "mw.interact.material.wood.density_kg_m3" = 500.0)
    .source(DENSITY_SOURCE)
    .help("Debris mass: density of wood, kg/m^3"));
pub const MATERIAL_CLAY_DENSITY: Def<f32> = density(def!(float "mw.interact.material.clay.density_kg_m3" = 2000.0)
    .source(DENSITY_SOURCE)
    .help("Debris mass: density of fired clay, kg/m^3"));
pub const MATERIAL_GLASS_DENSITY: Def<f32> = density(def!(float "mw.interact.material.glass.density_kg_m3" = 2500.0)
    .source(DENSITY_SOURCE)
    .help("Debris mass: density of glass, kg/m^3"));
pub const MATERIAL_CLOTH_DENSITY: Def<f32> = density(def!(float "mw.interact.material.cloth.density_kg_m3" = 300.0)
    .source(Source::Guess)
    .help("Debris mass: density of woven cloth with its air (not the fibre's ~1500), kg/m^3"));
pub const MATERIAL_METAL_DENSITY: Def<f32> = density(def!(float "mw.interact.material.metal.density_kg_m3" = 7850.0)
    .source(DENSITY_SOURCE)
    .help("Debris mass: density of iron, kg/m^3"));

/// A breakable material's flat debris colour, sRGB 0-1: the pieces of an object whose own surface
/// was not captured (no live visuals, no bounds yet).
const fn debris_rgb(d: Def<[f32; 3]>) -> Def<[f32; 3]> {
    d.source(Source::Guess)
        .scope(Scope::Dev)
        .net(Net::Presentation)
        .lifetime(Lifetime::Respawn)
        .range([0.0, 0.0, 0.0], [1.0, 1.0, 1.0])
        .unit(Unit::Ratio)
}
pub const MATERIAL_WOOD_DEBRIS_RGB: Def<[f32; 3]> = debris_rgb(def!(float3 "mw.interact.material.wood.debris_rgb" = [0.52, 0.38, 0.24])
    .help("Debris: flat sRGB colour of wood pieces when the object's own surface was not captured"));
pub const MATERIAL_CLAY_DEBRIS_RGB: Def<[f32; 3]> = debris_rgb(def!(float3 "mw.interact.material.clay.debris_rgb" = [0.62, 0.42, 0.30])
    .help("Debris: flat sRGB colour of clay shards when the object's own surface was not captured"));
pub const MATERIAL_GLASS_DEBRIS_RGB: Def<[f32; 3]> = debris_rgb(def!(float3 "mw.interact.material.glass.debris_rgb" = [0.55, 0.66, 0.60])
    .help("Debris: flat sRGB colour of glass shards when the object's own surface was not captured"));
pub const MATERIAL_CLOTH_DEBRIS_RGB: Def<[f32; 3]> = debris_rgb(def!(float3 "mw.interact.material.cloth.debris_rgb" = [0.60, 0.54, 0.42])
    .help("Debris: flat sRGB colour of sack scraps when the object's own surface was not captured"));
pub const MATERIAL_METAL_DEBRIS_RGB: Def<[f32; 3]> = debris_rgb(def!(float3 "mw.interact.material.metal.debris_rgb" = [0.20, 0.19, 0.18])
    .help("Debris: flat sRGB colour of hoops"));

/// Every material tunable and the [`crate::material::MaterialParams`] value it sets (the shell binds
/// them in a loop; `MaterialParams::default` reads the declarations through it).
pub const MATERIAL_FIELDS: [(&Def<f32>, crate::material::MaterialField); 16] = {
    use crate::material::{Material as M, MaterialField as F};
    [
        (&MATERIAL_WOOD_REACH_M, F::Reach(M::Wood)),
        (&MATERIAL_CLOTH_REACH_M, F::Reach(M::Cloth)),
        (&MATERIAL_STRAW_REACH_M, F::Reach(M::Straw)),
        (&MATERIAL_CLAY_REACH_M, F::Reach(M::Clay)),
        (&MATERIAL_GLASS_REACH_M, F::Reach(M::Glass)),
        (&MATERIAL_METAL_REACH_M, F::Reach(M::Metal)),
        (&MATERIAL_STONE_REACH_M, F::Reach(M::Stone)),
        (&MATERIAL_GRASS_REACH_M, F::Reach(M::Grass)),
        (&MATERIAL_WOOD_IGNITE, F::Ignite(M::Wood)),
        (&MATERIAL_CLOTH_IGNITE, F::Ignite(M::Cloth)),
        (&MATERIAL_STRAW_IGNITE, F::Ignite(M::Straw)),
        (&MATERIAL_GRASS_IGNITE, F::Ignite(M::Grass)),
        (&MATERIAL_WOOD_FUEL_S, F::Fuel(M::Wood)),
        (&MATERIAL_CLOTH_FUEL_S, F::Fuel(M::Cloth)),
        (&MATERIAL_STRAW_FUEL_S, F::Fuel(M::Straw)),
        (&MATERIAL_GRASS_FUEL_S, F::Fuel(M::Grass)),
    ]
};

/// The crate's tunables, for the shell to register.
pub const TUNABLES: &[&dyn AnyDef] = &[
    &SIT,
    &SNUFF,
    &MOVE_FURNITURE,
    &MOVE_WAIT_S,
    &BREAK,
    &BREAK_CRATE_HP,
    &BREAK_BARREL_HP,
    &BREAK_URN_HP,
    &BREAK_SACK_HP,
    &BREAK_POTTERY_HP,
    &BREAK_GLASS_HP,
    &BREAK_BLUNT,
    &BREAK_BLADE,
    &BREAK_ARROW,
    &BREAK_HAND,
    &BREAK_FIRE_WOOD,
    &BREAK_SPILL_LOSS_KNEE,
    &BREAK_SPILL_LOSS_SPAN,
    &BREAK_SPILL_LOSS_MAX,
    &BREAK_SPILL_HEALTH_PER_OVERKILL,
    &BREAK_SPILL_HEALTH_MAX,
    &BREAK_SPILL_RADIUS_M,
    &BREAK_SPILL_LIFT_M,
    &BREAK_SPILL_LAYER_M,
    &BASH,
    &BASH_BLUNT,
    &BASH_BLADE,
    &BASH_HAND,
    &BASH_THRESHOLD_METAL,
    &BASH_THRESHOLD_STONE,
    &BASH_SELF_PER_FORCE,
    &BASH_CONTENTS_RISK_PER_FORCE,
    &BASH_CONTENTS_RISK_MAX,
    &BASH_FIST_FORCE,
    &BENCH_SEAT_M,
    &APPROACH_M,
    &EDGE_SEAT_INSET_M,
    &COUNTER_SPACING_M,
    &COUNTER_STAND_M,
    &FLOOR_SEAT_BAND_M,
    &BACKREST_ABOVE_M,
    &BACKREST_OFFSET,
    &UPRIGHT_MIN_AREA,
    &BENCH_ASPECT,
    &HEADBOARD_ABOVE_M,
    &BED_END_SHARE,
    &HEAD_SHARE,
    &MATERIAL_WOOD_REACH_M,
    &MATERIAL_CLOTH_REACH_M,
    &MATERIAL_STRAW_REACH_M,
    &MATERIAL_CLAY_REACH_M,
    &MATERIAL_GLASS_REACH_M,
    &MATERIAL_METAL_REACH_M,
    &MATERIAL_STONE_REACH_M,
    &MATERIAL_GRASS_REACH_M,
    &MATERIAL_WOOD_IGNITE,
    &MATERIAL_CLOTH_IGNITE,
    &MATERIAL_STRAW_IGNITE,
    &MATERIAL_GRASS_IGNITE,
    &MATERIAL_WOOD_FUEL_S,
    &MATERIAL_CLOTH_FUEL_S,
    &MATERIAL_STRAW_FUEL_S,
    &MATERIAL_GRASS_FUEL_S,
    &DEBRIS_PIECE_M,
    &DEBRIS_PIECES_MAX,
    &DEBRIS_GAP_M,
    &MATERIAL_WOOD_WALL_M,
    &MATERIAL_CLAY_WALL_M,
    &MATERIAL_GLASS_WALL_M,
    &MATERIAL_CLOTH_WALL_M,
    &MATERIAL_METAL_WALL_M,
    &MATERIAL_WOOD_DENSITY,
    &MATERIAL_CLAY_DENSITY,
    &MATERIAL_GLASS_DENSITY,
    &MATERIAL_CLOTH_DENSITY,
    &MATERIAL_METAL_DENSITY,
    &MATERIAL_WOOD_DEBRIS_RGB,
    &MATERIAL_CLAY_DEBRIS_RGB,
    &MATERIAL_GLASS_DEBRIS_RGB,
    &MATERIAL_CLOTH_DEBRIS_RGB,
    &MATERIAL_METAL_DEBRIS_RGB,
];

/// The values [`crate::defs::def_for`] reads, as plain fields (the shell binds them from
/// [`TUNABLES`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FurnitureParams {
    /// [`SIT`].
    pub sit: bool,
    /// [`BENCH_SEAT_M`], m.
    pub bench_seat_m: f32,
    /// [`APPROACH_M`], m.
    pub approach_m: f32,
    /// [`EDGE_SEAT_INSET_M`], m.
    pub edge_seat_inset_m: f32,
    /// [`COUNTER_SPACING_M`], m.
    pub counter_spacing_m: f32,
    /// [`COUNTER_STAND_M`], m.
    pub counter_stand_m: f32,
    /// [`FLOOR_SEAT_BAND_M`], m.
    pub floor_seat_band_m: f32,
}

impl Default for FurnitureParams {
    fn default() -> Self {
        Self {
            sit: SIT.default_value(),
            bench_seat_m: BENCH_SEAT_M.default_value(),
            approach_m: APPROACH_M.default_value(),
            edge_seat_inset_m: EDGE_SEAT_INSET_M.default_value(),
            counter_spacing_m: COUNTER_SPACING_M.default_value(),
            counter_stand_m: COUNTER_STAND_M.default_value(),
            floor_seat_band_m: FLOOR_SEAT_BAND_M.default_value(),
        }
    }
}

/// The thresholds [`crate::measure()`] reads, as plain fields (the bake uses the defaults; a dev
/// override applies at the next bake).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeasureParams {
    /// [`BACKREST_ABOVE_M`], m.
    pub backrest_above_m: f32,
    /// [`BACKREST_OFFSET`], share of the half footprint.
    pub backrest_offset: f32,
    /// [`UPRIGHT_MIN_AREA`], share of the footprint area.
    pub upright_min_area: f32,
    /// [`BENCH_ASPECT`], length over depth.
    pub bench_aspect: f32,
    /// [`HEADBOARD_ABOVE_M`], m.
    pub headboard_above_m: f32,
    /// [`BED_END_SHARE`], share of the length.
    pub bed_end_share: f32,
    /// [`HEAD_SHARE`], share of the two ends' board area.
    pub head_share: f32,
}

impl Default for MeasureParams {
    fn default() -> Self {
        Self {
            backrest_above_m: BACKREST_ABOVE_M.default_value(),
            backrest_offset: BACKREST_OFFSET.default_value(),
            upright_min_area: UPRIGHT_MIN_AREA.default_value(),
            bench_aspect: BENCH_ASPECT.default_value(),
            headboard_above_m: HEADBOARD_ABOVE_M.default_value(),
            bed_end_share: BED_END_SHARE.default_value(),
            head_share: HEAD_SHARE.default_value(),
        }
    }
}

/// The values [`crate::breakable`] reads, as plain fields (the shell binds them from [`TUNABLES`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BreakParams {
    /// [`BREAK`].
    pub enabled: bool,
    /// [`BREAK_CRATE_HP`].
    pub crate_hp: f32,
    /// [`BREAK_BARREL_HP`].
    pub barrel_hp: f32,
    /// [`BREAK_URN_HP`].
    pub urn_hp: f32,
    /// [`BREAK_SACK_HP`].
    pub sack_hp: f32,
    /// [`BREAK_POTTERY_HP`].
    pub pottery_hp: f32,
    /// [`BREAK_GLASS_HP`].
    pub glass_hp: f32,
    /// [`BREAK_BLUNT`].
    pub blunt: f32,
    /// [`BREAK_BLADE`].
    pub blade: f32,
    /// [`BREAK_ARROW`].
    pub arrow: f32,
    /// [`BREAK_HAND`].
    pub hand: f32,
    /// [`BREAK_FIRE_WOOD`].
    pub fire_wood: f32,
    /// The spill's loss, condition and scatter.
    pub spill: SpillParams,
}

/// The spill's values (`crate::breakable` "Spill"), part of [`BreakParams`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpillParams {
    /// [`BREAK_SPILL_LOSS_KNEE`].
    pub loss_knee: f32,
    /// [`BREAK_SPILL_LOSS_SPAN`].
    pub loss_span: f32,
    /// [`BREAK_SPILL_LOSS_MAX`].
    pub loss_max: f32,
    /// [`BREAK_SPILL_HEALTH_PER_OVERKILL`].
    pub health_per_overkill: f32,
    /// [`BREAK_SPILL_HEALTH_MAX`].
    pub health_max: f32,
    /// [`BREAK_SPILL_RADIUS_M`].
    pub radius_m: f32,
    /// [`BREAK_SPILL_LIFT_M`].
    pub lift_m: f32,
    /// [`BREAK_SPILL_LAYER_M`].
    pub layer_m: f32,
}

impl Default for SpillParams {
    fn default() -> Self {
        Self {
            loss_knee: BREAK_SPILL_LOSS_KNEE.default_value(),
            loss_span: BREAK_SPILL_LOSS_SPAN.default_value(),
            loss_max: BREAK_SPILL_LOSS_MAX.default_value(),
            health_per_overkill: BREAK_SPILL_HEALTH_PER_OVERKILL.default_value(),
            health_max: BREAK_SPILL_HEALTH_MAX.default_value(),
            radius_m: BREAK_SPILL_RADIUS_M.default_value(),
            lift_m: BREAK_SPILL_LIFT_M.default_value(),
            layer_m: BREAK_SPILL_LAYER_M.default_value(),
        }
    }
}

/// Reads one health.
pub type HealthOf = fn(&BreakParams) -> f32;

/// The health tunables a `mw.break.class` may name, and the value each one sets.
pub const BREAK_HEALTHS: [(&Def<f32>, HealthOf); 6] = [
    (&BREAK_CRATE_HP, |p| p.crate_hp),
    (&BREAK_BARREL_HP, |p| p.barrel_hp),
    (&BREAK_URN_HP, |p| p.urn_hp),
    (&BREAK_SACK_HP, |p| p.sack_hp),
    (&BREAK_POTTERY_HP, |p| p.pottery_hp),
    (&BREAK_GLASS_HP, |p| p.glass_hp),
];

impl Default for BreakParams {
    fn default() -> Self {
        Self {
            enabled: BREAK.default_value(),
            crate_hp: BREAK_CRATE_HP.default_value(),
            barrel_hp: BREAK_BARREL_HP.default_value(),
            urn_hp: BREAK_URN_HP.default_value(),
            sack_hp: BREAK_SACK_HP.default_value(),
            pottery_hp: BREAK_POTTERY_HP.default_value(),
            glass_hp: BREAK_GLASS_HP.default_value(),
            blunt: BREAK_BLUNT.default_value(),
            blade: BREAK_BLADE.default_value(),
            arrow: BREAK_ARROW.default_value(),
            hand: BREAK_HAND.default_value(),
            fire_wood: BREAK_FIRE_WOOD.default_value(),
            spill: SpillParams::default(),
        }
    }
}

/// The values [`crate::bash`] reads, as plain fields (the shell binds them from [`TUNABLES`], `IN37c`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BashParams {
    /// [`BASH`].
    pub enabled: bool,
    /// [`BASH_BLUNT`].
    pub blunt: f32,
    /// [`BASH_BLADE`].
    pub blade: f32,
    /// [`BASH_HAND`].
    pub hand: f32,
    /// [`BASH_THRESHOLD_METAL`], force.
    pub threshold_metal: f32,
    /// [`BASH_THRESHOLD_STONE`], force.
    pub threshold_stone: f32,
    /// [`BASH_SELF_PER_FORCE`], health per force.
    pub self_per_force: f32,
    /// [`BASH_CONTENTS_RISK_PER_FORCE`].
    pub contents_risk_per_force: f32,
    /// [`BASH_CONTENTS_RISK_MAX`].
    pub contents_risk_max: f32,
    /// [`BASH_FIST_FORCE`], force before strength.
    pub fist_force: f32,
}

impl Default for BashParams {
    fn default() -> Self {
        Self {
            enabled: BASH.default_value(),
            blunt: BASH_BLUNT.default_value(),
            blade: BASH_BLADE.default_value(),
            hand: BASH_HAND.default_value(),
            threshold_metal: BASH_THRESHOLD_METAL.default_value(),
            threshold_stone: BASH_THRESHOLD_STONE.default_value(),
            self_per_force: BASH_SELF_PER_FORCE.default_value(),
            contents_risk_per_force: BASH_CONTENTS_RISK_PER_FORCE.default_value(),
            contents_risk_max: BASH_CONTENTS_RISK_MAX.default_value(),
            fist_force: BASH_FIST_FORCE.default_value(),
        }
    }
}

/// One breakable material's debris values, part of [`DebrisParams`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShellMaterial {
    /// `mw.interact.material.<m>.wall_m`.
    pub wall_m: f32,
    /// `mw.interact.material.<m>.density_kg_m3`.
    pub density_kg_m3: f32,
    /// `mw.interact.material.<m>.debris_rgb`: the flat colour (the `IN1d2` fallback).
    pub rgb: [f32; 3],
}

/// The values [`crate::debris::shell_pieces`] reads, as plain fields (the shell binds them from
/// [`TUNABLES`], `IN1d2`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DebrisParams {
    /// [`DEBRIS_PIECE_M`].
    pub piece_m: f32,
    /// [`DEBRIS_PIECES_MAX`].
    pub pieces_max: u32,
    /// [`DEBRIS_GAP_M`].
    pub gap_m: f32,
    /// [`MATERIAL_WOOD_WALL_M`], [`MATERIAL_WOOD_DENSITY`].
    pub wood: ShellMaterial,
    /// [`MATERIAL_CLAY_WALL_M`], [`MATERIAL_CLAY_DENSITY`].
    pub clay: ShellMaterial,
    /// [`MATERIAL_GLASS_WALL_M`], [`MATERIAL_GLASS_DENSITY`].
    pub glass: ShellMaterial,
    /// [`MATERIAL_CLOTH_WALL_M`], [`MATERIAL_CLOTH_DENSITY`].
    pub cloth: ShellMaterial,
    /// [`MATERIAL_METAL_WALL_M`], [`MATERIAL_METAL_DENSITY`].
    pub metal: ShellMaterial,
}

impl DebrisParams {
    /// The values of pieces of `of`.
    #[must_use]
    pub const fn material(&self, of: crate::break_class::PieceOf) -> ShellMaterial {
        use crate::break_class::PieceOf as P;
        match of {
            P::Wood => self.wood,
            P::Clay => self.clay,
            P::Glass => self.glass,
            P::Cloth => self.cloth,
            P::Metal => self.metal,
        }
    }
}

impl Default for DebrisParams {
    fn default() -> Self {
        let m = |wall: &Def<f32>, density: &Def<f32>, rgb: &Def<[f32; 3]>| ShellMaterial {
            wall_m: wall.default_value(),
            density_kg_m3: density.default_value(),
            rgb: rgb.default_value(),
        };
        Self {
            piece_m: DEBRIS_PIECE_M.default_value(),
            pieces_max: DEBRIS_PIECES_MAX.default_value(),
            gap_m: DEBRIS_GAP_M.default_value(),
            wood: m(&MATERIAL_WOOD_WALL_M, &MATERIAL_WOOD_DENSITY, &MATERIAL_WOOD_DEBRIS_RGB),
            clay: m(&MATERIAL_CLAY_WALL_M, &MATERIAL_CLAY_DENSITY, &MATERIAL_CLAY_DEBRIS_RGB),
            glass: m(&MATERIAL_GLASS_WALL_M, &MATERIAL_GLASS_DENSITY, &MATERIAL_GLASS_DEBRIS_RGB),
            cloth: m(&MATERIAL_CLOTH_WALL_M, &MATERIAL_CLOTH_DENSITY, &MATERIAL_CLOTH_DEBRIS_RGB),
            metal: m(&MATERIAL_METAL_WALL_M, &MATERIAL_METAL_DENSITY, &MATERIAL_METAL_DEBRIS_RGB),
        }
    }
}
