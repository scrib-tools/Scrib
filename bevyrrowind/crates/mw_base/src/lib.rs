//! The game's base content (`bevyrrowind/docs/specs/base-content.md`): `bevyrrowind/base/` in a checkout, `base/game`
//! beside a shipped exe. The builtin mod mounts it over [`sf_base::FRAMEWORK`] (`mw_mods`); game code reads it through
//! the VFS, tests and viewers through [`GAME`]`.text(path)`.

pub use sf_base::BaseFolder;

/// `bevyrrowind/base/`.
pub static GAME: BaseFolder = BaseFolder::new("game", concat!(env!("CARGO_MANIFEST_DIR"), "/../../base"));
