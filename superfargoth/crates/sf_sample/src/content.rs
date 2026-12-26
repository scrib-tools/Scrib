//! The sample's text files, read through the engine's mod pipeline: `base/` is a mod like any other.

use std::collections::BTreeMap;
use std::error::Error;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::Arc;

use bevy::window::WindowPlugin;
use sf_base::BaseFolder;
use sf_combat::projectile::{PROJECTILE_KIND, ProjectileSpec};
use sf_level::Level;
use sf_menu_bevy::loading::LoadingPictures;
use sf_mods::{ContentAdapter, LoadedProfile, ModId, ModRepository, NativeRecords, Profile, Severity, load_profile};
use sf_records::RecordDb;
use sf_rpg::rules::{RULE_RECORD, RuleDef};
use sf_tunables::presets::{Owner, TunableRecord};
use sf_ui::{Localizer, UiRegistry};
use sf_ui_css::{CONTENT_SOURCE, UiCssSourcePlugin};
use sf_vfs::{Vfs, VfsPath};
use sf_world_host_bevy::WorldFolder;

use crate::bench::Benchmark;
use crate::bodies::{BODY_KIND, Body};
use crate::foreign::leave_out;
use crate::flames::{EnginePictures, FLAME_KIND, Flame};
use crate::fight::{CREATURE_KIND, Creature, MoveFiles, PLAYER_KIND, PlayerFight};
use crate::items::{ITEM_KIND, Item, Items};
use crate::making::{TABLE_KIND, Table};
use crate::people::{PERSON_KIND, Person};
use crate::pool::{SWIMMER_KIND, Swimmer};
use crate::search::{CONTAINER_KIND, Container};
use crate::world;

/// The sample's own folder: `base/sample` beside the exe, else this crate's `base/`.
pub static BASE: BaseFolder = BaseFolder::new("sample", concat!(env!("CARGO_MANIFEST_DIR"), "/base"));

const MOD_ID: &str = "sample";
/// The language the sample's strings are written in, the last fallback.
const LOCALE: &str = "en";
/// Every file here is a moveset sheet.
const MOVESETS: &str = "combat/";
/// Every file here says how one with a moveset picks its moves.
const TACTICS: &str = "tactics/";
/// Every image here may stand on the loading screen; the sample brings none, a mod can.
const PICTURES: &str = "loading/";

/// Everything the sample reads from disk.
pub struct Content {
    /// Whose game it is: the id of the mod played over the sample, `None` for the sample itself. Saves are kept apart by it.
    pub game: Option<ModId>,
    /// What is odd in the files, but stops nothing; each line names the file or the record.
    pub warnings: Vec<String>,
    /// What the level asks for and the sample does not have, a line each; the game says it in its log at the start.
    pub left_out: Vec<String>,
    pub level: Level,
    /// The generated world that is played instead of a level of files; `level` then holds its start.
    pub world: Option<WorldFolder>,
    /// The game measures itself in this level and ends ([`Self::load_benchmark`]).
    pub benchmark: Option<Benchmark>,
    /// `sf.tunable` records: name, record, the mod that wrote it.
    pub tunables: Vec<(String, TunableRecord, Owner)>,
    /// Key bindings: context, action, devices (the profile tables of `sf_ui::Keymap`).
    pub controls: BTreeMap<String, toml::Table>,
    /// What the moves are made from (`combat/`, `tactics/`, `animation/`).
    pub moves: MoveFiles,
    /// Every record of the loaded mods; the kinds of usable object (`sf.interact.*`), the people and what they say, the jobs, the creatures and how the player fights are read from it.
    pub records: RecordDb,
    /// The kinds of item (`records/items.ron`).
    pub items: Items,
    /// The words the player reads (`l10n/<locale>/sample.ftl`).
    pub strings: Localizer,
    /// The HUD screen and the theme (`records/ui.ron`).
    pub screens: UiRegistry,
    /// What everybody in one game must have the same; `None` for a generated world.
    #[cfg(feature = "net")]
    pub(crate) stage: Option<sf_net::Stage>,
    vfs: Arc<Vfs>,
}

/// The end of a level's file: a level called by a word with it is that file, not one of the mods' levels.
const FILE: &str = ".ron"; // content: code (the level format's file ending)

/// Which level is asked for.
#[derive(Clone, Copy)]
enum Asked<'a> {
    Level(&'a str),
    Benchmark(&'a str),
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
        sf_ai::memory::FactKinds::register(db).expect("no other adapter registers the kinds of deed");
        db.register_serde::<sf_ai::CalloutDef>(sf_ai::CALLOUT_KIND).expect("no other adapter registers the call-outs");
        db.register_serde::<Item>(ITEM_KIND).expect("no other adapter registers the item kind");
        db.register_serde::<Person>(PERSON_KIND).expect("no other adapter registers the person kind");
        db.register_serde::<Body>(BODY_KIND).expect("no other adapter registers the body kind");
        db.register_serde::<Creature>(CREATURE_KIND).expect("no other adapter registers the creature kind");
        db.register_serde::<Swimmer>(SWIMMER_KIND).expect("no other adapter registers the swimmer kind");
        db.register_serde::<Container>(CONTAINER_KIND).expect("no other adapter registers the container kind");
        db.register_serde::<ProjectileSpec>(PROJECTILE_KIND).expect("no other adapter registers how things fly");
        db.register_serde::<Table>(TABLE_KIND).expect("no other adapter registers the table kind");
        sf_fx_bevy::sf_fx::register_kinds(db).expect("no other adapter registers the effects");
        db.register_serde::<Flame>(FLAME_KIND).expect("no other adapter registers the flame kind");
        sf_crafting::register_kinds(db).expect("no other adapter registers the kinds of making");
        sf_effects::item::register_kinds(db).expect("no other adapter registers what items do");
        sf_rpg::loot::register_kinds(db).expect("no other adapter registers the loot lists");
        db.register_serde::<PlayerFight>(PLAYER_KIND).expect("no other adapter registers the player kind");
        db.register_serde::<RuleDef>(RULE_RECORD).expect("no other adapter registers the dialogue rules");
        sf_rpg::tracked::register_kinds(db).expect("no other adapter registers the quests' steps");
        sf_ui::register_kinds(db).expect("no other adapter registers the UI kinds");
    }
}

fn text(vfs: &Vfs, path: &str) -> Result<String, Box<dyn Error>> {
    let bytes = vfs.read(&VfsPath::new(path)?).map_err(|e| if e.kind() == ErrorKind::NotFound { format!("{path}: no such file") } else { format!("{path}: {e}") })?;
    Ok(String::from_utf8(bytes).map_err(|e| format!("{path}: {e}"))?)
}

/// What the loader has to say that is at least as bad as `least`, the worst first.
fn issues(loaded: &LoadedProfile, least: Severity) -> Vec<String> {
    let mut all: Vec<_> = loaded.report.issues.iter().filter(|i| i.severity() >= least).collect();
    all.sort_by_key(|i| std::cmp::Reverse(i.severity()));
    all.iter().map(ToString::to_string).collect()
}

impl Content {
    /// Whether several can play it together: levels, not generated worlds so far.
    #[cfg(feature = "net")]
    #[must_use]
    pub fn can_be_shared(&self) -> bool {
        self.stage.is_some()
    }

    /// Loads the level `levels/<level>.ron` and the files beside it.
    ///
    /// A `level` that ends in `.ron` is a file anywhere, such as another game's: absolute, or from the folder the program runs
    /// in. What it asks for and the sample lacks is left out ([`Self::left_out`]).
    ///
    /// A `level` that is the folder of a generated world (`scrib-worldgen world`), found the same way, opens that ([`Self::world`]).
    ///
    /// # Errors
    /// A file is missing or wrong; the message names it.
    pub fn load(level: &str) -> Result<Self, Box<dyn Error>> {
        Self::over(None, Asked::Level(level))
    }

    /// Loads the mod in `folder` (its `mod.toml`) over the sample: a file of the same path replaces the sample's, records and
    /// words come on top. A `level` that ends in `.ron` is a file, as in [`Self::load`], but from `folder`.
    ///
    /// # Errors
    /// As [`Self::load`]; also when `folder` holds no mod.
    pub fn load_mod(folder: &Path, level: &str) -> Result<Self, Box<dyn Error>> {
        Self::over(Some(folder), Asked::Level(level))
    }

    /// Loads the benchmark `benchmarks/<name>.ron` and its level, with the mod in `folder` over the sample if there is one.
    /// Its level can be a file too, absolute or from `folder`, without a mod from the sample's own folder.
    ///
    /// # Errors
    /// As [`Self::load_mod`]; also when there is no such benchmark: the message says which there are.
    pub fn load_benchmark(folder: Option<&Path>, name: &str) -> Result<Self, Box<dyn Error>> {
        Self::over(folder, Asked::Benchmark(name))
    }

    fn over(folder: Option<&Path>, asked: Asked) -> Result<Self, Box<dyn Error>> {
        let mut repo = ModRepository::new();
        repo.add_folder(BASE.dir()?);
        let base = repo.manifests().len();
        let mut enabled = vec![ModId::new(MOD_ID)?];
        if let Some(folder) = folder {
            if !folder.is_dir() {
                return Err(format!("{}: no such folder", folder.display()).into());
            }
            repo.add_folder(folder);
            let Some(added) = repo.manifests().get(base) else {
                let why: Vec<_> = repo.issues.iter().map(|i| i.kind.to_string()).collect();
                return Err(why.join("\n").into());
            };
            enabled.push(added.id.clone());
        }
        let game = enabled.get(1).cloned();
        let adapters: [&dyn ContentAdapter; 2] = [&NativeRecords, &Kinds];
        let loaded = load_profile(&repo, &Profile::new(MOD_ID, enabled), &adapters, &semver::Version::new(0, 1, 0));
        if loaded.report.has_errors() {
            return Err(issues(&loaded, Severity::Warning).join("\n").into());
        }
        let benchmark = if let Asked::Benchmark(name) = asked { Some(Benchmark::read(&loaded.vfs, name)?) } else { None };
        let level = match (asked, &benchmark) {
            (_, Some(benchmark)) => &benchmark.level,
            (Asked::Level(name) | Asked::Benchmark(name), None) => name,
        };
        let from = match (folder, asked) {
            (Some(folder), _) => folder,
            (None, Asked::Benchmark(_)) => BASE.dir()?,
            (None, Asked::Level(_)) => Path::new(""),
        };
        let place = from.join(level);
        let named = !level.ends_with(FILE);
        let (mut level, world, words) = if named && world::is(&place) {
            let (level, world) = world::open(&place)?;
            (level, Some(world), None)
        } else {
            let (path, words) = if named {
                let path = format!("levels/{level}.ron");
                let words = text(&loaded.vfs, &path)?;
                (path, words)
            } else {
                let words = std::fs::read_to_string(&place).map_err(|e| if e.kind() == ErrorKind::NotFound { format!("{}: no such file", place.display()) } else { format!("{}: {e}", place.display()) })?;
                (place.display().to_string(), words)
            };
            (Level::parse(&words).map_err(|e| format!("{path}: {e}"))?, None, Some(words))
        };
        #[cfg(not(feature = "net"))]
        drop(words);
        #[cfg(feature = "net")]
        let stage = words.map(|words| crate::net::stage(&loaded, &level, &words)).transpose()?;
        let left_out = leave_out(&mut level, &loaded.records, named);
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
        let (strings, wrong) = Localizer::from_profile(&loaded, &[], &locale, false);
        if !wrong.is_empty() {
            let lines: Vec<_> = wrong.iter().map(|i| format!("{} [{}]: {}", i.path, i.mod_id, i.message)).collect();
            return Err(lines.join("\n").into());
        }
        let (screens, conflicts) = UiRegistry::build(&loaded.records);
        if !conflicts.is_empty() {
            return Err(format!("ui records: {conflicts:?}").into());
        }
        Ok(Self {
            game,
            warnings: issues(&loaded, Severity::Warning),
            left_out,
            level,
            world,
            benchmark,
            strings,
            screens,
            #[cfg(feature = "net")]
            stage,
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

    /// The window the game opens in. Set it on Bevy's `DefaultPlugins`. Its close button is the game's, which saves first
    /// (`sf_menu_bevy::leave`); a benchmark's window closes at once.
    #[must_use]
    pub fn window(&self) -> WindowPlugin {
        self.benchmark.as_ref().map_or_else(|| WindowPlugin { close_when_requested: false, ..WindowPlugin::default() }, Benchmark::window)
    }

    /// The loading screen's pictures.
    pub(crate) fn pictures(&self) -> LoadingPictures {
        LoadingPictures::new(Arc::clone(&self.vfs), PICTURES).from_source(CONTENT_SOURCE)
    }

    /// Where the HUD's stylesheet and the pictures of effects are read from. Add it before Bevy's asset plugin.
    #[must_use]
    pub fn styles(&self) -> (UiCssSourcePlugin, EnginePictures) {
        (UiCssSourcePlugin::new(sf_vfs::bevy::asset_source(Arc::clone(&self.vfs))), EnginePictures)
    }
}

/// The items `records` define.
#[must_use]
pub fn items(records: &RecordDb) -> Items {
    Items(records.iter::<Item>().map(|(id, item)| (id.clone(), item.clone())).collect())
}
