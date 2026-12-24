//! The tunables the map core reads (map.md "Budgets and tunables"); the bake, compass and guide
//! rows wait for the slices that read them.

use sf_tunables::{AnyDef, Def, Lifetime, Net, RegisterError, Scope, Source, Tunables, Type, Unit, def};

/// Metadata every gameplay tunable of the core shares.
const fn gameplay<T: Type>(d: Def<T>, source: Source) -> Def<T> {
    d.source(source).scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Live)
}

/// Metadata every presentation tunable of the core shares.
const fn presentation<T: Type>(d: Def<T>) -> Def<T> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Presentation).lifetime(Lifetime::Live)
}

/// `map.reveal.cell_m`: [`MapParams::reveal_cell_m`], the default of a layer that sets none.
pub const REVEAL_CELL_M: Def<f32> = gameplay(
    def!(float "map.reveal.cell_m" = 64.0)
        .range(8.0, 4096.0)
        .unit(Unit::Meters)
        .help("Fog cell size when a layer sets none (memory and save size against edge detail; the fog draw softens edges)"),
    Source::Guess,
)
.lifetime(Lifetime::Restart);

/// `map.reveal.radius_m`: [`MapParams::reveal_radius_m`].
pub const REVEAL_RADIUS_M: Def<f32> = gameplay(
    def!(float "map.reveal.radius_m" = 120.0)
        .range(0.0, 2000.0)
        .unit(Unit::Meters)
        .help("Radius of the disc a walking player reveals (a preset sets it)"),
    Source::Guess,
);

/// `map.reveal.step_m`: [`MapParams::reveal_step_m`].
pub const REVEAL_STEP_M: Def<f32> = gameplay(
    def!(float "map.reveal.step_m" = 8.0)
        .range(1.0, 200.0)
        .unit(Unit::Meters)
        .help("A player must move this far from the last stamp before the fog is stamped again"),
    Source::Guess,
);

/// `map.place.discover_radius_m`: [`MapParams::discover_radius_m`].
pub const DISCOVER_RADIUS_M: Def<f32> = gameplay(
    def!(float "map.place.discover_radius_m" = 60.0)
        .range(0.0, 1000.0)
        .unit(Unit::Meters)
        .help("Proximity discovery radius of a `Near` place that sets none"),
    Source::Guess,
)
.lifetime(Lifetime::Restart);

/// `map.place.bucket_m`: [`MapParams::bucket_m`].
pub const BUCKET_M: Def<f32> = gameplay(
    def!(float "map.place.bucket_m" = 256.0)
        .range(32.0, 4096.0)
        .unit(Unit::Meters)
        .help("Edge of the uniform grid that finds the places near a player (a speed knob, never a result)"),
    Source::Guess,
)
.lifetime(Lifetime::Restart);

/// `map.pins.max`: [`MapParams::pins_max`].
pub const PINS_MAX: Def<u32> = gameplay(
    def!(count "map.pins.max" = 100)
        .range(0, 1000)
        .unit(Unit::Count)
        .help("Pins one player may place; over it a placement is refused"),
    Source::Reference("Elden Ring marker cap, map.md \"Budgets and tunables\""),
);

/// `map.pins.tracked_max`: [`MapParams::pins_tracked_max`].
pub const PINS_TRACKED_MAX: Def<u32> = gameplay(
    def!(count "map.pins.tracked_max" = 1)
        .range(0, 16)
        .unit(Unit::Count)
        .help("Pins one player may track at once"),
    Source::Reference("Skyrim one custom marker, map.md \"Budgets and tunables\""),
);

/// `map.coop.shared_reveal`: [`MapParams::shared_reveal`].
pub const SHARED_REVEAL: Def<bool> = gameplay(
    def!(bool "map.coop.shared_reveal" = false)
        .help("The host ORs every stamp, discovery and applied record into the whole party instead of the one player"),
    Source::Guess,
);

/// `map.cover.enabled`: [`MapParams::cover_enabled`].
// cost: none (shows or hides one layer of the map screen; nothing of it runs while the map is closed)
pub const COVER_ENABLED: Def<bool> = presentation(
    def!(bool "map.cover.enabled" = true)
        .help("The map covers the land nobody explored; off shows all of it and changes nothing of what was explored"),
);

/// `map.screen.max_magnify`: [`MapParams::max_magnify`].
pub const MAX_MAGNIFY: Def<f32> = presentation(
    def!(float "map.screen.max_magnify" = 4.0)
        .range(1.0, 16.0)
        .unit(Unit::Ratio)
        .help("How far past the finest baked tile the map screen may zoom in"),
);

/// `map.screen.label_gap_px`: [`MapParams::label_gap_px`].
pub const LABEL_GAP_PX: Def<f32> = presentation(
    def!(float "map.screen.label_gap_px" = 12.0)
        .range(0.0, 64.0)
        .unit(Unit::Pixels)
        .help("Free space kept between two map labels, in 1080p reference pixels"),
);

/// `map.screen.resident_tiles`: [`MapParams::resident_tiles`].
pub const RESIDENT_TILES: Def<u32> = presentation(
    def!(count "map.screen.resident_tiles" = 192)
        .range(32, 2048)
        .unit(Unit::Count)
        .help("Map tiles kept loaded while the map is open; the ones on screen always stay"),
);

/// `map.screen.open_span_m`: [`MapParams::open_span_m`].
pub const OPEN_SPAN_M: Def<f32> = presentation(
    def!(float "map.screen.open_span_m" = 2000.0)
        .range(50.0, 100_000.0)
        .unit(Unit::Meters)
        .help("How much of the world the map shows from left to right when it opens"),
);

/// `map.screen.pan_step`: [`MapParams::pan_step`].
pub const PAN_STEP: Def<f32> = presentation(
    def!(float "map.screen.pan_step" = 0.12)
        .range(0.01, 1.0)
        .unit(Unit::Ratio)
        .help("How far one press of a direction moves the map, as a share of the screen's height"),
);

/// `map.screen.zoom_step`: [`MapParams::zoom_step`].
pub const ZOOM_STEP: Def<f32> = presentation(
    def!(float "map.screen.zoom_step" = 1.25)
        .range(1.01, 4.0)
        .unit(Unit::Ratio)
        .help("How much one wheel notch or press zooms the map"),
);

/// `map.screen.mark_px`: [`MapParams::mark_px`].
pub const MARK_PX: Def<f32> = presentation(
    def!(float "map.screen.mark_px" = 28.0)
        .range(8.0, 128.0)
        .unit(Unit::Pixels)
        .help("Size of the player's arrow and of the target's mark, in 1080p reference pixels"),
);

/// `map.hand.enabled`: [`MapParams::in_hand`].
pub const HAND_ENABLED: Def<bool> = presentation(
    def!(bool "map.hand.enabled" = false)
        .help("The map opens on a sheet in the player's hands, where a body can hold one; off: over the whole screen"),
);

/// The map core's tunables (`map.*`), for the game catalog and the plugin that registers them.
pub const TUNABLES: &[&dyn AnyDef] = &[
    &REVEAL_CELL_M,
    &REVEAL_RADIUS_M,
    &REVEAL_STEP_M,
    &DISCOVER_RADIUS_M,
    &BUCKET_M,
    &PINS_MAX,
    &PINS_TRACKED_MAX,
    &SHARED_REVEAL,
    &COVER_ENABLED,
    &MAX_MAGNIFY,
    &LABEL_GAP_PX,
    &RESIDENT_TILES,
    &OPEN_SPAN_M,
    &PAN_STEP,
    &ZOOM_STEP,
    &MARK_PX,
    &HAND_ENABLED,
];

/// The values the core reads, rebuilt from the [`Tunables`] store.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapParams {
    pub reveal_cell_m: f32,
    pub reveal_radius_m: f32,
    pub reveal_step_m: f32,
    pub discover_radius_m: f32,
    pub bucket_m: f32,
    pub pins_max: u32,
    pub pins_tracked_max: u32,
    pub shared_reveal: bool,
    pub cover_enabled: bool,
    pub max_magnify: f32,
    pub label_gap_px: f32,
    pub resident_tiles: u32,
    pub open_span_m: f32,
    pub pan_step: f32,
    pub zoom_step: f32,
    pub mark_px: f32,
    pub in_hand: bool,
}

impl Default for MapParams {
    fn default() -> Self {
        Self {
            reveal_cell_m: REVEAL_CELL_M.default_value(),
            reveal_radius_m: REVEAL_RADIUS_M.default_value(),
            reveal_step_m: REVEAL_STEP_M.default_value(),
            discover_radius_m: DISCOVER_RADIUS_M.default_value(),
            bucket_m: BUCKET_M.default_value(),
            pins_max: PINS_MAX.default_value(),
            pins_tracked_max: PINS_TRACKED_MAX.default_value(),
            shared_reveal: SHARED_REVEAL.default_value(),
            cover_enabled: COVER_ENABLED.default_value(),
            max_magnify: MAX_MAGNIFY.default_value(),
            label_gap_px: LABEL_GAP_PX.default_value(),
            resident_tiles: RESIDENT_TILES.default_value(),
            open_span_m: OPEN_SPAN_M.default_value(),
            pan_step: PAN_STEP.default_value(),
            zoom_step: ZOOM_STEP.default_value(),
            mark_px: MARK_PX.default_value(),
            in_hand: HAND_ENABLED.default_value(),
        }
    }
}

impl MapParams {
    /// Registers [`TUNABLES`] (once; the owning plugin calls it).
    pub fn register(store: &mut Tunables) -> Result<(), RegisterError> {
        store.register_all(TUNABLES).map(drop)
    }

    /// Reads the effective values; an unregistered name is an error.
    pub fn from_store(store: &Tunables) -> Result<Self, RegisterError> {
        let f = |d: &Def<f32>| -> Result<f32, RegisterError> { Ok(store.read(store.id_of(d)?)) };
        let n = |d: &Def<u32>| -> Result<u32, RegisterError> { Ok(store.read(store.id_of(d)?)) };
        Ok(Self {
            reveal_cell_m: f(&REVEAL_CELL_M)?,
            reveal_radius_m: f(&REVEAL_RADIUS_M)?,
            reveal_step_m: f(&REVEAL_STEP_M)?,
            discover_radius_m: f(&DISCOVER_RADIUS_M)?,
            bucket_m: f(&BUCKET_M)?,
            pins_max: n(&PINS_MAX)?,
            pins_tracked_max: n(&PINS_TRACKED_MAX)?,
            shared_reveal: store.read(store.id_of(&SHARED_REVEAL)?),
            cover_enabled: store.read(store.id_of(&COVER_ENABLED)?),
            max_magnify: f(&MAX_MAGNIFY)?,
            label_gap_px: f(&LABEL_GAP_PX)?,
            resident_tiles: n(&RESIDENT_TILES)?,
            open_span_m: f(&OPEN_SPAN_M)?,
            pan_step: f(&PAN_STEP)?,
            zoom_step: f(&ZOOM_STEP)?,
            mark_px: f(&MARK_PX)?,
            in_hand: store.read(store.id_of(&HAND_ENABLED)?),
        })
    }
}
