//! The `map.bake.*` tunables (map.md "Budgets and tunables") and the values the steps read.

use sf_tunables::{AnyDef, Def, Lifetime, Net, RegisterError, Scope, Source, Tunables, Unit, def};

/// `map.bake.m_per_px`: the finest resolution of a layer that sets none.
pub const M_PER_PX: Def<f32> = def!(float "map.bake.m_per_px" = 8.0)
    .range(0.5, 128.0)
    .unit(Unit::Meters)
    .help("Finest map tile resolution, metres per pixel, of a layer that sets none (54 MiB at 50 km)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Restart);

/// `map.bake.max_mib`: the cap the pyramid is coarsened under.
pub const MAX_MIB: Def<f32> = def!(float "map.bake.max_mib" = 96.0)
    .range(8.0, 1024.0)
    .help("Most MiB of baked map tiles per layer, in MiB; over it the bake doubles metres per pixel until under and logs it")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Restart);

/// `map.bake.relief_exaggeration`: a style that sets none.
pub const RELIEF_EXAGGERATION: Def<f32> = def!(float "map.bake.relief_exaggeration" = 2.0)
    .range(0.5, 10.0)
    .unit(Unit::Ratio)
    .help("Vertical exaggeration of the hillshade of a style that sets none")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Restart);

/// The bake's tunables, for the game catalog and the plugin that registers them.
pub const TUNABLES: &[&dyn AnyDef] = &[&M_PER_PX, &MAX_MIB, &RELIEF_EXAGGERATION];

/// The values the steps read (part of every step's planned parameters, so a change re-bakes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BakeParams {
    pub m_per_px: f32,
    pub max_mib: f32,
    pub relief_exaggeration: f32,
    /// `map.reveal.cell_m`: the fog grid the region raster matches when a layer sets no cell size.
    pub reveal_cell_m: f32,
}

impl Default for BakeParams {
    fn default() -> Self {
        Self {
            m_per_px: M_PER_PX.default_value(),
            max_mib: MAX_MIB.default_value(),
            relief_exaggeration: RELIEF_EXAGGERATION.default_value(),
            reveal_cell_m: sf_map::REVEAL_CELL_M.default_value(),
        }
    }
}

impl BakeParams {
    /// Registers [`TUNABLES`] (once; the owning plugin calls it).
    pub fn register(store: &mut Tunables) -> Result<(), RegisterError> {
        store.register_all(TUNABLES).map(drop)
    }

    /// Reads the effective values; an unregistered name is an error (`map.reveal.cell_m` comes from
    /// `sf_map::MapParams::register`).
    pub fn from_store(store: &Tunables) -> Result<Self, RegisterError> {
        let f = |d: &Def<f32>| -> Result<f32, RegisterError> { Ok(store.read(store.id_of(d)?)) };
        Ok(Self {
            m_per_px: f(&M_PER_PX)?,
            max_mib: f(&MAX_MIB)?,
            relief_exaggeration: f(&RELIEF_EXAGGERATION)?,
            reveal_cell_m: f(&sf_map::REVEAL_CELL_M)?,
        })
    }

    pub(crate) fn bytes(&self) -> Vec<u8> {
        [self.m_per_px, self.max_mib, self.relief_exaggeration, self.reveal_cell_m]
            .iter()
            .flat_map(|v| v.to_bits().to_le_bytes())
            .collect()
    }
}
