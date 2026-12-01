//! The TES3 record kinds and their serde codecs.
//!
//! [`tes3_kinds!`] is the one list of record kinds (type, four-letter tag);
//! `mw_records` builds its loader from it and registers the kinds;
//! [`add_serde_codecs`] then gives every kind its serde codec: native record
//! files can define and patch them, and their fingerprint is blake3 of their
//! postcard bytes.
//!
//! Why a crate of its own (`docs/ledger/build.md`, 2026-12-01): a serde kind
//! instantiates every TES3 type's (de)serializer against `ron` (five map
//! accesses per struct visitor), the `Value` tree and postcard; that cold code
//! was ~90 % of `mw_records`' LLVM IR (2.5 M lines) and most of its build
//! time. Here it compiles at the opt-level the root `Cargo.toml` gives this
//! crate (0 in dev). Only serde code is generic here: the record stores are
//! instantiated by `mw_records`, which registers the kinds. At opt-level 0
//! and 1 crates share monomorphized generics, so a dependent at those levels
//! would run what this crate instantiated (drop glue of the records)
//! unoptimized: `mw_records` builds at 2 in dev (apply of the vanilla files
//! measured +60 ms at 1, unchanged at 2).

/// Calls `$callback! { simple { Type => "TAG", .. } special { Type => "TAG", .. } }`
/// with every TES3 record kind, in format order. Simple kinds replace earlier
/// definitions; special kinds (cells, land, path grids, dialogue responses)
/// have their own merge rules in `mw_records`.
#[macro_export]
macro_rules! tes3_kinds {
    ($callback:ident) => {
        $callback! {
            simple {
                GameSetting => "GMST", GlobalVariable => "GLOB", Class => "CLAS", Faction => "FACT",
                Race => "RACE", Sound => "SOUN", SoundGen => "SNDG", Skill => "SKIL", MagicEffect => "MGEF",
                Script => "SCPT", Region => "REGN", Birthsign => "BSGN", StartScript => "SSCR",
                LandscapeTexture => "LTEX", Spell => "SPEL", Static => "STAT", Door => "DOOR",
                MiscItem => "MISC", Weapon => "WEAP", Container => "CONT", Creature => "CREA",
                Bodypart => "BODY", Light => "LIGH", Enchanting => "ENCH", Npc => "NPC_", Armor => "ARMO",
                Clothing => "CLOT", RepairItem => "REPA", Activator => "ACTI", Apparatus => "APPA",
                Lockpick => "LOCK", Probe => "PROB", Ingredient => "INGR", Book => "BOOK", Alchemy => "ALCH",
                LeveledItem => "LEVI", LeveledCreature => "LEVC", Dialogue => "DIAL",
            }
            special {
                Cell => "CELL", Landscape => "LAND", PathGrid => "PGRD", DialogueInfo => "INFO",
            }
        }
    };
}

macro_rules! register_all {
    (
        simple { $($variant:ident => $tag:literal),* $(,)? }
        special { $($svariant:ident => $stag:literal),* $(,)? }
    ) => {
        /// Adds the serde codec of every TES3 record kind. The kinds must be
        /// registered first (`mw_records::register_kinds` does both): the
        /// crate that calls `RecordDb::register` instantiates the record
        /// stores, and that must stay the optimized, hot one.
        pub fn add_serde_codecs(db: &mut sf_records::RecordDb) -> Result<(), sf_records::RecordError> {
            $(db.add_serde_codec::<tes3::esp::$variant>($tag)?;)*
            $(db.add_serde_codec::<tes3::esp::$svariant>($stag)?;)*
            Ok(())
        }
    };
}

tes3_kinds!(register_all);
