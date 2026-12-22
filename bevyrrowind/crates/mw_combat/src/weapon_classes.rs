//! Weapon classes (C3d; combat-adapter.md "Weapon classes as data"): which moveset sheet and which draw and sheathe
//! clips a held weapon type plays, from the data file [`WEAPON_CLASSES_PATH`]. One more class is one more row.
//!
//! A type without a row takes the file's `default`; a file without one, missing or broken takes the shipped file's
//! ([`WeaponClasses::or_shipped`]). What is wrong with a file comes back as text for the host's log.

use std::collections::BTreeMap;

use serde::Deserialize;

/// The VFS path of the weapon class table. The game reads it through the VFS, so a mod's layer wins.
pub const WEAPON_CLASSES_PATH: &str = "combat/weapon_classes.ron";

/// The shipped table's text, for tests and viewers, and the fallback of a missing or broken one.
pub static WEAPON_CLASSES: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text(WEAPON_CLASSES_PATH));

/// The file's words for the held weapon types; `none`: bare hands.
// content: code (the file format's vocabulary, one word per `WEAP` type of the record format)
pub const WEAPON_TYPES: [&str; 15] = [
    "none", "short_blade_1h", "long_blade_1h", "long_blade_2h", "blunt_1h", "blunt_2h_close", "blunt_2h_wide", "spear", "axe_1h", "axe_2h", "bow",
    "crossbow", "thrown", "arrow", "bolt",
];

/// One class: the sheet and the clips its weapons play.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct WeaponClass {
    /// The weapon types it holds ([`WEAPON_TYPES`]; unused on the default row).
    #[serde(default)]
    pub types: Vec<String>,
    /// What it shoots, as weapon types: a class with any is a launcher (`mw.combat.ranged.enabled`; off, its weapons play
    /// the default row).
    #[serde(default)]
    pub ammo: Vec<String>,
    /// It shoots the held weapon itself, a piece at a time: a launcher that needs no [`Self::ammo`].
    #[serde(default)]
    pub own_ammo: bool,
    /// The sheet file's name in `combat/movesets/` ([`sheet_path`]).
    pub sheet: String,
    /// The draw clip's slot; its attach key puts the weapon in the hand.
    pub draw: String,
    /// The sheathe clip's slot; its detach key takes it away.
    pub sheathe: String,
}

impl WeaponClass {
    /// Its weapons shoot: ammunition, or themselves.
    #[must_use]
    pub fn launcher(&self) -> bool {
        self.own_ammo || !self.ammo.is_empty()
    }
}

/// The table.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct WeaponClasses {
    /// Every type without a row.
    #[serde(default)]
    pub default: Option<WeaponClass>,
    #[serde(default)]
    pub classes: BTreeMap<String, WeaponClass>,
}

/// The VFS path of the sheet a class names.
#[must_use]
pub fn sheet_path(sheet: &str) -> String {
    format!("combat/movesets/{sheet}.ron")
}

/// The VFS path of how an NPC fights with a sheet (`sf_combat::npc::Tactics`); optional: without one it fights by the default class.
#[must_use]
pub fn tactics_path(sheet: &str) -> String {
    format!("combat/tactics/{sheet}.ron")
}

impl WeaponClasses {
    /// The table in `text`.
    ///
    /// # Errors
    /// The RON doesn't parse.
    pub fn from_ron(text: &str) -> Result<Self, String> {
        let ron = ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME);
        ron.from_str(text).map_err(|e| format!("{WEAPON_CLASSES_PATH}: {e}"))
    }

    /// The shipped table.
    ///
    /// # Panics
    /// The shipped file doesn't parse (a test keeps it parsing).
    #[must_use]
    pub fn shipped() -> Self {
        Self::from_ron(&WEAPON_CLASSES).expect("the shipped weapon classes parse")
    }

    /// The table in `text`, completed by the shipped one (module docs), and what was wrong.
    #[must_use]
    pub fn or_shipped(text: Result<String, String>) -> (Self, Vec<String>) {
        let mut out = match text.and_then(|t| Self::from_ron(&t)) {
            Ok(t) => t,
            Err(e) => return (Self::shipped(), vec![format!("{e}; the shipped weapon classes play")]),
        };
        let mut issues = Vec::new();
        if out.default.is_none() {
            issues.push(format!("{WEAPON_CLASSES_PATH}: no default row; the shipped one plays"));
            out.default = Self::shipped().default;
        }
        for (name, class) in &out.classes {
            for t in class.types.iter().chain(&class.ammo).filter(|t| !WEAPON_TYPES.contains(&t.as_str())) {
                issues.push(format!("{WEAPON_CLASSES_PATH}: class {name}: no weapon type {t:?}"));
            }
        }
        (out, issues)
    }

    /// The default row, then the classes in order of name.
    pub fn rows(&self) -> impl Iterator<Item = &WeaponClass> {
        self.default.iter().chain(self.classes.values())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_file_names_only_known_types_and_a_sheet_of_its_own_for_launchers_alone() {
        let (t, issues) = WeaponClasses::or_shipped(Ok(WEAPON_CLASSES.clone()));
        assert_eq!(issues, Vec::<String>::new());
        assert_eq!(t, WeaponClasses::shipped());
        assert!(t.default.is_some());
        assert!(t.rows().all(|r| r.launcher() != (sheet_path(&r.sheet) == crate::SWORD_1H_PATH)), "a launcher has its own sheet, the rest the sword's");
        for (class, ammo) in [("bow", "arrow"), ("crossbow", "bolt")] {
            assert_eq!((&t.classes[class].types[..], &t.classes[class].ammo[..]), (&[class.to_owned()][..], &[ammo.to_owned()][..]));
        }
        assert_eq!(t.classes.iter().filter(|(_, c)| c.own_ammo).map(|(n, c)| (n.as_str(), c.types.join(" "), c.ammo.len())).collect::<Vec<_>>(), [("thrown", "thrown".to_owned(), 0)]);
    }

    #[test]
    fn a_missing_file_row_or_type_says_so_and_falls_back() {
        for broken in [Err("gone".to_owned()), Ok("(classes: ".to_owned())] {
            let (t, issues) = WeaponClasses::or_shipped(broken);
            assert_eq!((t, issues.len()), (WeaponClasses::shipped(), 1));
        }
        let text = r#"(classes: { "zorp": (types: ["bow", "blorb"], ammo: ["splot"], sheet: "zorp", draw: "Z@in", sheathe: "Z@out") })"#;
        let (t, issues) = WeaponClasses::or_shipped(Ok(text.into()));
        assert_eq!(issues.len(), 3, "{issues:?}");
        assert_eq!(t.default, WeaponClasses::shipped().default);
        assert_eq!(t.classes["zorp"].sheet, "zorp");
    }
}
