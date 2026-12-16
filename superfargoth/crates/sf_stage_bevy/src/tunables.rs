//! The stage's values (`stage.*`), all live. `Guess` until the owner has looked.

use sf_tunables::{AnyDef, Def, Source, Tunables, Type, Unit, def};

/// A factor on a light of the light set.
const fn lamp(def: Def<f32>) -> Def<f32> {
    def.range(0.0, 4.0).unit(Unit::Ratio).help("Strength of this light of the stage, times the light set's own").source(Source::Guess)
}
pub const KEY: Def<f32> = lamp(def!(float "stage.light.key" = 1.0));
pub const FILL: Def<f32> = lamp(def!(float "stage.light.fill" = 1.0));
pub const RIM: Def<f32> = lamp(def!(float "stage.light.rim" = 1.0));
pub const EXPOSURE: Def<f32> = def!(float "stage.light.exposure" = 0.0)
    .range(-4.0, 4.0)
    .help("How much brighter the body on the stage is than its light set says, in stops; the world's exposure is not touched")
    .source(Source::Guess);
pub const FADE: Def<f32> = def!(float "stage.fade_s" = 0.25)
    .range(0.0, 1.0)
    .unit(Unit::Seconds)
    .help("Seconds in which the body comes in")
    .source(Source::Guess);
pub const GLOW: Def<f32> = def!(float "stage.glow.strength" = 0.35)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("The soft glow behind the body, at its middle (0 = none)")
    .source(Source::Guess);
pub const GLOW_RADIUS: Def<f32> = def!(float "stage.glow.radius" = 0.45)
    .range(0.05, 1.5)
    .unit(Unit::Ratio)
    .help("How far the glow behind the body reaches, in screen heights")
    .source(Source::Guess);
pub const GLOW_EASE: Def<f32> = def!(float "stage.glow.ease_s" = 0.2)
    .range(0.0, 2.0)
    .unit(Unit::Seconds)
    .help("Seconds the glow behind the body takes to another strength (0 = at once)")
    .source(Source::Guess);
pub const SUPERSAMPLE: Def<f32> = def!(float "stage.supersample" = 2.0)
    .range(1.0, 2.0)
    .unit(Unit::Ratio)
    .help("The body is drawn this many times larger than shown, for clean edges; cost and memory grow with its square")
    .source(Source::Guess);
pub const SETTLE: Def<u32> = def!(count "stage.settle_frames" = 0)
    .range(0, 30)
    .help("Further frames the changed body must be drawable before it replaces the old picture (the first already shows it whole)")
    .source(Source::Measured("docs/ledger/ui.md 2026-12-16"));
pub const WAIT: Def<f32> = def!(float "stage.wait_s" = 5.0)
    .range(0.0, 20.0)
    .unit(Unit::Seconds)
    .help("Longest wait for a changed body's materials and sharp textures before it is shown as it is (shaders compiled for the first time on a busy machine take over two seconds; a change keeps the old picture so long)")
    .source(Source::Guess);
pub const DIM: Def<f32> = def!(float "stage.backdrop.dim" = 0.75)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("How dark the place behind the body is, once the body is shown (0 = the place as it is)")
    .source(Source::Guess);

/// For the game's catalog.
pub const TUNABLES: &[&dyn AnyDef] = &[&KEY, &FILL, &RIM, &EXPOSURE, &FADE, &GLOW, &GLOW_RADIUS, &GLOW_EASE, &SUPERSAMPLE, &SETTLE, &WAIT, &DIM];

/// The values in force.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rules {
    /// Key, fill, rim.
    pub lamps: [f32; 3],
    pub exposure: f32,
    pub fade_s: f32,
    pub glow: f32,
    pub glow_radius: f32,
    pub glow_ease_s: f32,
    pub supersample: f32,
    pub settle_frames: u32,
    pub wait_s: f64,
    pub dim: f32,
}

impl Rules {
    pub fn new(store: Option<&Tunables>) -> Self {
        Self {
            lamps: [read(store, &KEY), read(store, &FILL), read(store, &RIM)],
            exposure: read(store, &EXPOSURE),
            fade_s: read(store, &FADE),
            glow: read(store, &GLOW),
            glow_radius: read(store, &GLOW_RADIUS),
            glow_ease_s: read(store, &GLOW_EASE),
            supersample: read(store, &SUPERSAMPLE),
            settle_frames: read(store, &SETTLE),
            wait_s: f64::from(read(store, &WAIT)),
            dim: read(store, &DIM),
        }
    }
}

/// A def's value in the store, or its default when there is none.
fn read<T: Type + Sync + Copy>(store: Option<&Tunables>, def: &Def<T>) -> T
where
    for<'a> T::Read<'a>: Into<T>,
{
    store.and_then(|s| Some(s.read(s.id_of(def).ok()?).into())).unwrap_or_else(|| def.default_value())
}
