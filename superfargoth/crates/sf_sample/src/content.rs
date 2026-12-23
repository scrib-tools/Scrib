//! The sample's text files, read through the engine's mod pipeline: `base/` is a mod like any other.

use std::collections::BTreeMap;
use std::error::Error;
use std::sync::Arc;

use sf_base::BaseFolder;
use sf_level::Level;
use sf_mods::{ContentAdapter, ModId, ModRepository, NativeRecords, Profile, load_profile};
use sf_records::RecordDb;
use sf_rpg::rules::{RULE_RECORD, RuleDef};
use sf_tunables::presets::TunableRecord;
use sf_ui::{Localizer, UiRegistry};
use sf_ui_css::UiCssSourcePlugin;
use sf_vfs::{Vfs, VfsPath};

use crate::fight::{CREATURE_KIND, Creature, MoveFiles, PLAYER_KIND, PlayerFight};
use crate::items::{ITEM_KIND, Item, Items};
use crate::people::{PERSON_KIND, Person};

/// The sample's own folder: `base/sample` beside the exe, else this crate's `base/`.
pub static BASE: BaseFolder = BaseFolder::new("sample", concat!(env!("CARGO_MANIFEST_DIR"), "/base"));

const MOD_ID: &str = "sample";
/// The language the sample's strings are written in, the last fallback.
const LOCALE: &str = "en";
/// Every file here is a moveset sheet.
const MOVESETS: &str = "combat/";
/// Every file here says how one with a moveset picks its moves.
const TACTICS: &str = "tactics/";

/// Everything the sample reads from disk.
pub struct Content {
    pub level: Level,
    /// `sf.tunable` records: name, record, the mod that wrote it.
    pub tunables: Vec<(String, TunableRecord, String)>,
    /// Key bindings: context, action, devices (the profile tables of `sf_ui::Keymap`).
    pub controls: BTreeMap<String, toml::Table>,
    /// What the moves are made from (`combat/`, `tactics/`, `animation/`).
    pub moves: MoveFiles,
    /// Every record of the loaded mods; the kinds of usable object (`sf.interact.*`), the people and what they say, the creatures and how the player fights are read from it.
    pub records: RecordDb,
    /// The kinds of item (`records/items.ron`).
    pub items: Items,
    /// The words the player reads (`l10n/<locale>/sample.ftl`).
    pub strings: Localizer,
    /// The HUD screen and the theme (`records/ui.ron`).
    pub screens: UiRegistry,
    vfs: Arc<Vfs>,
}

/// The record kinds the sample's files use.
struct Kinds;

impl ContentAdapter for Kinds {
    fn name(&self) -> &'static str {
        "sample-kinds"
    }

    fn register_kinds(&self, db: &mut RecordDb) {
        sf_tunables_bevy::presets::register_kinds(db).expect("no other adapter registers the tunable kinds");
        sf_interaction_bevy::sf_interaction::data::register_kinds(db).expect("no other adapter registers the interaction kinds");
        db.register_serde::<Item>(ITEM_KIND).expect("no other adapter registers the item kind");
        db.register_serde::<Person>(PERSON_KIND).expect("no other adapter registers the person kind");
        db.register_serde::<Creature>(CREATURE_KIND).expect("no other adapter registers the creature kind");
        db.register_serde::<PlayerFight>(PLAYER_KIND).expect("no other adapter registers the player kind");
        db.register_serde::<RuleDef>(RULE_RECORD).expect("no other adapter registers the dialogue rules");
        sf_ui::register_kinds(db).expect("no other adapter registers the UI kinds");
    }
}

fn text(vfs: &Vfs, path: &str) -> Result<String, Box<dyn Error>> {
    let bytes = vfs.read(&VfsPath::new(path)?).map_err(|e| format!("{path}: {e}"))?;
    Ok(String::from_utf8(bytes).map_err(|e| format!("{path}: {e}"))?)
}

impl Content {
    /// Loads the level `levels/<level>.ron` and the files beside it.
    ///
    /// # Errors
    /// A file is missing or wrong; the message names it.
    pub fn load(level: &str) -> Result<Self, Box<dyn Error>> {
        let mut repo = ModRepository::new();
        repo.add_folder(BASE.dir()?);
        let adapters: [&dyn ContentAdapter; 2] = [&NativeRecords, &Kinds];
        let profile = Profile::new(MOD_ID, [ModId::new(MOD_ID)?]);
        let loaded = load_profile(&repo, &profile, &adapters, &semver::Version::new(0, 1, 0));
        if loaded.report.has_errors() {
            return Err(loaded.render_report(None, usize::MAX).into());
        }
        let path = format!("levels/{level}.ron");
        let level = Level::parse(&text(&loaded.vfs, &path)?).map_err(|e| format!("{path}: {e}"))?;
        let folder = |folder: &str| -> Result<BTreeMap<String, String>, Box<dyn Error>> {
            loaded.vfs.paths().map(VfsPath::as_str).filter(|p| p.starts_with(folder)).map(|p| Ok((p.to_owned(), text(&loaded.vfs, p)?))).collect()
        };
        let moves = MoveFiles {
            slots: ron::from_str(&text(&loaded.vfs, "animation/slots.ron")?).map_err(|e| format!("animation/slots.ron: {e}"))?,
            sheets: folder(MOVESETS)?,
            tactics: folder(TACTICS)?,
            weapon: text(&loaded.vfs, "animation/weapon.ron")?,
            body: text(&loaded.vfs, "animation/body.ron")?,
        };
        let locale = LOCALE.parse().map_err(|e| format!("locale {LOCALE}: {e}"))?;
        let (strings, issues) = Localizer::from_profile(&loaded, &[], &locale, false);
        if !issues.is_empty() {
            return Err(format!("l10n: {issues:?}").into());
        }
        let (screens, conflicts) = UiRegistry::build(&loaded.records);
        if !conflicts.is_empty() {
            return Err(format!("ui records: {conflicts:?}").into());
        }
        Ok(Self {
            level,
            strings,
            screens,
            vfs: Arc::clone(&loaded.vfs),
            tunables: sf_tunables_bevy::presets::mod_values(&loaded.records),
            controls: toml::from_str(&text(&loaded.vfs, "controls.toml")?).map_err(|e| format!("controls.toml: {e}"))?,
            moves,
            items: items(&loaded.records),
            records: loaded.records,
        })
    }

    /// The sample's files as the mods leave them.
    #[must_use]
    pub fn vfs(&self) -> &Vfs {
        &self.vfs
    }

    /// Where the HUD's stylesheet is read from. Add it before Bevy's asset plugin.
    #[must_use]
    pub fn styles(&self) -> UiCssSourcePlugin {
        UiCssSourcePlugin::new(sf_vfs::bevy::asset_source(Arc::clone(&self.vfs)))
    }
}

/// The items `records` define.
#[must_use]
pub fn items(records: &RecordDb) -> Items {
    Items(records.iter::<Item>().map(|(id, item)| (id.clone(), item.clone())).collect())
}
