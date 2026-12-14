//! Inventory records (inventory.md "Data"): `inv.framing`, the camera shots of the character screen. A game's
//! framings (or a mod's) are files; the framework's default is a record in `base/framework/records/inventory.ron`.

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError};
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

/// How long the camera takes to blend into the character screen's framing and back (real time: the world is paused).
pub const CAMERA_BLEND_S: Def<f32> = def!(float "ui.inventory.camera_blend_s" = 0.3)
    .range(0.0, 1.0)
    .unit(Unit::Seconds)
    .help("Seconds the camera takes to blend to the character screen's framing of the player, and back")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The radius of the sphere cast that decides whether a framing's eye is clear.
pub const FRAMING_CLEARANCE_M: Def<f32> = def!(float "ui.inventory.framing_clearance_m" = 0.2)
    .range(0.05, 0.5)
    .unit(Unit::Meters)
    .help("Radius of the sphere cast that tests whether a character-screen framing's eye is clear of walls")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Every tunable this crate declares: the game catalog lists it, the screen's host registers it.
pub const TUNABLES: &[&dyn sf_tunables::AnyDef] = &[&CAMERA_BLEND_S, &FRAMING_CLEARANCE_M];

/// Record kind of [`FramingDef`].
pub const FRAMING_KIND: &str = "inv.framing";

/// Registers the inventory kinds with `db`.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<FramingDef>(FRAMING_KIND)
}

/// `inv.framing`: one shot of the player's body, in the body's space (x to its right, y up, z ahead of it). Shots are
/// tried by `order`; the first whose eye is clear wins, the last is the close shot that always fits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FramingDef {
    /// Eye, metres from the body's root.
    pub offset: [f32; 3],
    /// The point it looks at (a point beside the body puts the body off the screen's centre), metres from the root.
    pub aim: [f32; 3],
    /// Vertical field of view, degrees.
    pub fov_deg: f32,
    /// Lower first.
    #[serde(default)]
    pub order: i32,
}

/// The framings of `db`, in `order` (ties in record-id order).
#[must_use]
pub fn framings(db: &RecordDb) -> Vec<FramingDef> {
    let mut all: Vec<(i32, String, FramingDef)> = db.iter::<FramingDef>().map(|(id, f)| (f.order, id.as_str().to_owned(), f.clone())).collect();
    all.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    all.into_iter().map(|(_, _, f)| f).collect()
}
