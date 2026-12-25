//! Which human models there are, and how they are drawn.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use bevy_ecs::prelude::*;
use bevy_log::warn;
use sf_human::faces::Likeness;
use sf_human::fit::{BoundGarment, Garment, GarmentFile, Wardrobe, bind};
use sf_human::measures::Sliders;
use sf_human::races::Races;
use sf_human::{HumanLook, HumanModel, HumanShape, JointMap, ModelError, Parts, sample};

/// The model that is always there ([`sample::made_up`]).
pub const MADE_UP: &str = "made-up";

/// A model as people are made of it: its parts named, its sliders in it.
#[derive(Clone)]
pub(crate) struct ReadyModel {
    pub model: Arc<HumanModel>,
    /// Of the file beside the model: what keeps a person among the people there are.
    pub sliders: Option<Arc<Sliders>>,
    /// Something of it is not as wished: for the log.
    pub told: Option<String>,
}

/// A model made ready once by whichever build needs it first; or why it could not be.
type Slot = Arc<OnceLock<Result<ReadyModel, String>>>;

/// A garment tied to a model, by the names of both, made by whichever build needs it first.
type Tied = Arc<OnceLock<Result<Arc<BoundGarment>, String>>>;

/// The human models by name and how they are drawn. The host may add models, name the folder of the cooked ones and give the look it
/// read through its VFS; people that are shown are made again after each such change.
#[derive(Resource, Clone)]
pub struct HumanLibrary {
    look: Arc<HumanLook>,
    wardrobe: Arc<Wardrobe>,
    joints: Arc<JointMap>,
    parts: Arc<Parts>,
    races: Arc<Races>,
    /// Garments a game hands over, before the wardrobe's.
    garments: HashMap<String, Arc<Garment>>,
    tied: Arc<Mutex<HashMap<(String, String), Tied>>>,
    given: HashMap<String, Arc<HumanModel>>,
    folder: Option<PathBuf>,
    read: Arc<Mutex<HashMap<String, Slot>>>,
    /// One more on every change.
    pub(crate) version: u32,
}

impl Default for HumanLibrary {
    /// The made-up human and the framework's own look from disk.
    fn default() -> Self {
        let look = HumanLook::framework().unwrap_or_else(|e| {
            warn!("the look of humans: {e}");
            HumanLook::default()
        });
        Self::new(look)
    }
}

impl HumanLibrary {
    /// The made-up human, drawn as `look` says.
    #[must_use]
    pub fn new(look: HumanLook) -> Self {
        let wardrobe = Wardrobe::framework().unwrap_or_else(|e| {
            warn!("the wardrobe of humans: {e}");
            Wardrobe::default()
        });
        let joints = JointMap::framework().unwrap_or_else(|e| {
            warn!("the joints of humans: {e}");
            JointMap::default()
        });
        let parts = Parts::framework().unwrap_or_else(|e| {
            warn!("the parts of humans: {e}");
            Parts::default()
        });
        let races = Races::framework().unwrap_or_else(|e| {
            warn!("the rule for peoples: {e}");
            Races::default()
        });
        Self { look: Arc::new(look), races: Arc::new(races), wardrobe: Arc::new(wardrobe), parts: Arc::new(parts), joints: Arc::new(joints), garments: HashMap::new(), tied: Arc::default(), given: HashMap::from([(MADE_UP.to_owned(), Arc::new(sample::made_up()))]), folder: None, read: Arc::default(), version: 0 }
    }

    #[must_use]
    pub fn look(&self) -> &Arc<HumanLook> {
        &self.look
    }

    pub fn set_look(&mut self, look: HumanLook) {
        self.look = Arc::new(look);
        self.version += 1;
    }

    /// Which joint of a model is which bone, for people a game's clips move.
    #[must_use]
    pub fn joints(&self) -> &Arc<JointMap> {
        &self.joints
    }

    /// In place of the framework's own, as the host read it through its VFS.
    pub fn set_joints(&mut self, joints: JointMap) {
        self.joints = Arc::new(joints);
        self.version += 1;
    }

    #[must_use]
    pub fn races(&self) -> &Arc<Races> {
        &self.races
    }

    /// The peoples there are, from the host's records.
    pub fn set_races(&mut self, races: Races) {
        // A pull is a shape of the models.
        if self.races.pulls != races.pulls {
            self.read = Arc::default();
            self.tied = Arc::default();
        }
        self.races = Arc::new(races);
        self.version += 1;
    }

    #[must_use]
    pub fn wardrobe(&self) -> &Arc<Wardrobe> {
        &self.wardrobe
    }

    /// In place of the framework's own, as the host read it through its VFS.
    pub fn set_wardrobe(&mut self, wardrobe: Wardrobe) {
        self.wardrobe = Arc::new(wardrobe);
        self.tied = Arc::default();
        self.version += 1;
    }

    /// Which joints make which part of a body, in place of the framework's own, as the host read it through its VFS.
    pub fn set_parts(&mut self, parts: Parts) {
        self.parts = Arc::new(parts);
        self.read = Arc::default();
        self.tied = Arc::default();
        self.version += 1;
    }

    /// A garment under its own name, before one of the wardrobe that has it.
    pub fn insert_garment(&mut self, garment: Garment) {
        self.garments.insert(garment.name.clone(), Arc::new(garment));
        self.tied = Arc::default();
        self.version += 1;
    }

    /// The garment called `name`, tied to `model` once (off the frame); or why it cannot be worn.
    pub(crate) fn garment(&self, model: &HumanModel, name: &str) -> Result<Arc<BoundGarment>, String> {
        let slot = Arc::clone(self.tied.lock().unwrap_or_else(PoisonError::into_inner).entry((model.name.clone(), name.to_owned())).or_default());
        slot.get_or_init(|| {
            let garment = match self.garments.get(name).cloned().map_or_else(|| self.garment_file(model, name), |g| Ok(Some(g)))? {
                Some(garment) => garment,
                None => Arc::new(self.wardrobe.garment(model, name).ok_or_else(|| format!("no garment {name:?} for the human model {:?}", model.name))?.map_err(|e| e.to_string())?),
            };
            bind(model, &garment, &self.wardrobe.fit).map(Arc::new).map_err(|e| e.to_string())
        })
        .clone()
    }

    /// The garment made for this model as a file; none when there is no such file. One of another body is refused: it would sit beside the skin.
    fn garment_file(&self, model: &HumanModel, name: &str) -> Result<Option<Arc<Garment>>, String> {
        let Some(folder) = self.folder.as_ref().filter(|_| is_file_name(name) && is_file_name(&model.name)) else { return Ok(None) };
        let path = folder.join(&model.name).join(format!("{name}.sfgarment"));
        let at = |e: String| format!("{}: {e}", path.display());
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(at(e.to_string())),
        };
        let file = GarmentFile::from_bytes(&bytes).map_err(|e| at(e.to_string()))?;
        if !file.fits(model) {
            return Err(at(format!("made for another body ({:?}), make the garment again", file.model)));
        }
        // A person names it as the file is called.
        Ok(Some(Arc::new(Garment { name: name.to_owned(), ..file.garment })))
    }

    /// A model under its own name, in place of one that has it.
    pub fn insert(&mut self, model: HumanModel) -> Result<(), ModelError> {
        model.check()?;
        // The others stay read. A map of its own: a build that still runs has the old one.
        let mut read = self.read.lock().unwrap_or_else(PoisonError::into_inner).clone();
        read.remove(&model.name);
        self.read = Arc::new(Mutex::new(read));
        self.given.insert(model.name.clone(), Arc::new(model));
        self.tied = Arc::default();
        self.version += 1;
        Ok(())
    }

    /// Where `<name>.sfhuman` stands for every other model, `<name>.sliders.ron` with its fitted sliders beside it, and the garments made for it
    /// as `<name>/<garment>.sfgarment`, before those of the wardrobe. What was read before is read again.
    pub fn set_folder(&mut self, folder: impl Into<PathBuf>) {
        self.folder = Some(folder.into());
        self.read = Arc::default();
        self.tied = Arc::default();
        self.version += 1;
    }

    /// The model called `name`, read from the folder when it must be (so off the frame). One that is not there: the made-up human, and why.
    pub(crate) fn model(&self, name: &str) -> ReadyModel {
        self.ready(name).unwrap_or_else(|why| {
            let told = Some(format!("human model {name:?}: {why}; the made-up one is shown"));
            let stand_in = self.ready(MADE_UP).unwrap_or_else(|_| ReadyModel { model: Arc::new(sample::made_up()), sliders: None, told: None });
            ReadyModel { told, ..stand_in }
        })
    }

    fn ready(&self, name: &str) -> Result<ReadyModel, String> {
        let slot = Arc::clone(self.read.lock().unwrap_or_else(PoisonError::into_inner).entry(name.to_owned()).or_default());
        slot.get_or_init(|| {
            let (mut model, sliders) = if let Some(given) = self.given.get(name) {
                (HumanModel::clone(given), Ok(None))
            } else {
                let path = self.path(name)?;
                let mut model = load(&path)?;
                let sliders = load_sliders(&path.with_extension("sliders.ron"), &mut model);
                (model, sliders)
            };
            model.add_parts(&self.parts);
            // Better a person whose sliders do nothing than none.
            let (sliders, told) = sliders.map_or_else(|why| (None, Some(why)), |s| (s.map(Arc::new), None));
            // After the sliders, which are fitted to the model as it came.
            let left_out = model.add_pulls(&self.races.pulls);
            let told = told.into_iter().chain(left_out.iter().map(ToString::to_string)).reduce(|a, b| format!("{a}; {b}"));
            Ok(ReadyModel { model: Arc::new(model), sliders, told })
        })
        .clone()
    }

    /// The face found for an old head called `name` (`faces/<name>.face.ron` beside the models), as weights of the model it was found for.
    ///
    /// # Errors
    /// No such file, or it is none; the reason in words.
    pub fn face(&self, name: &str) -> Result<HumanShape, String> {
        let path = self.file(name, "faces", "face.ron")?;
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Likeness::from_text(&text).map(|found| found.shown()).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The file of the model called `name`.
    fn path(&self, name: &str) -> Result<PathBuf, String> {
        self.file(name, "", "sfhuman")
    }

    fn file(&self, name: &str, below: &str, ending: &str) -> Result<PathBuf, String> {
        let folder = self.folder.as_ref().ok_or("no folder of human models is set")?;
        // A name from a level or a save stays inside the folder.
        if !is_file_name(name) {
            return Err("that is no name of a file".to_owned());
        }
        Ok(folder.join(below).join(format!("{name}.{ending}")))
    }
}

fn is_file_name(name: &str) -> bool {
    let plain = Path::new(name).components().all(|c| matches!(c, Component::Normal(_)));
    plain && !name.is_empty() && !name.contains(['/', '\\'])
}

fn load(path: &Path) -> Result<HumanModel, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    HumanModel::from_bytes(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// Gives the model the sliders fitted to it (`docs/specs/human-measures.md`); none when nobody fitted any. Those of another body would turn
/// its shapes at random, so they are refused.
fn load_sliders(path: &Path, model: &mut HumanModel) -> Result<Option<Sliders>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let sliders = Sliders::from_text(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if sliders.fits(model) == Some(false) {
        return Err(format!("{}: made for another body, fit the sliders again", path.display()));
    }
    // All of them or none: a copy takes them first.
    let mut with = model.clone();
    sliders.add_to(&mut with).map_err(|e| format!("{}: {e}", path.display()))?;
    *model = with;
    Ok(Some(sliders))
}
