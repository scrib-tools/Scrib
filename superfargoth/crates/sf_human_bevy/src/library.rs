//! Which human models there are, and how they are drawn.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use bevy_ecs::prelude::*;
use bevy_log::warn;
use sf_human::fit::{BoundGarment, Garment, Wardrobe, bind};
use sf_human::{HumanLook, HumanModel, JointMap, ModelError, sample};

/// The model that is always there ([`sample::made_up`]).
pub const MADE_UP: &str = "made-up";

/// A model from the folder, read once by whichever build needs it first; or why it could not be.
type Slot = Arc<OnceLock<Result<Arc<HumanModel>, String>>>;

/// A garment tied to a model, by the names of both, made by whichever build needs it first.
type Tied = Arc<OnceLock<Result<Arc<BoundGarment>, String>>>;

/// The human models by name and how they are drawn. The host may add models, name the folder of the cooked ones and give the look it
/// read through its VFS; people that are shown are made again after each such change.
#[derive(Resource, Clone)]
pub struct HumanLibrary {
    look: Arc<HumanLook>,
    wardrobe: Arc<Wardrobe>,
    joints: Arc<JointMap>,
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
        Self { look: Arc::new(look), wardrobe: Arc::new(wardrobe), joints: Arc::new(joints), garments: HashMap::new(), tied: Arc::default(), given: HashMap::from([(MADE_UP.to_owned(), Arc::new(sample::made_up()))]), folder: None, read: Arc::default(), version: 0 }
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
    pub fn wardrobe(&self) -> &Arc<Wardrobe> {
        &self.wardrobe
    }

    /// In place of the framework's own, as the host read it through its VFS.
    pub fn set_wardrobe(&mut self, wardrobe: Wardrobe) {
        self.wardrobe = Arc::new(wardrobe);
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
            let garment = match self.garments.get(name) {
                Some(garment) => Arc::clone(garment),
                None => Arc::new(self.wardrobe.garment(model, name).ok_or_else(|| format!("no garment {name:?} for the human model {:?}", model.name))?.map_err(|e| e.to_string())?),
            };
            bind(model, &garment, &self.wardrobe.fit).map(Arc::new).map_err(|e| e.to_string())
        })
        .clone()
    }

    /// A model under its own name, in place of one that has it.
    pub fn insert(&mut self, model: HumanModel) -> Result<(), ModelError> {
        model.check()?;
        self.given.insert(model.name.clone(), Arc::new(model));
        self.tied = Arc::default();
        self.version += 1;
        Ok(())
    }

    /// Where `<name>.sfhuman` stands for every other model. What was read before is read again.
    pub fn set_folder(&mut self, folder: impl Into<PathBuf>) {
        self.folder = Some(folder.into());
        self.read = Arc::default();
        self.tied = Arc::default();
        self.version += 1;
    }

    /// The model called `name`, read from the folder when it must be (so off the frame). One that is not there: the made-up human, and why.
    pub(crate) fn model(&self, name: &str) -> (Arc<HumanModel>, Option<String>) {
        if let Some(model) = self.given.get(name) {
            return (Arc::clone(model), None);
        }
        let slot = Arc::clone(self.read.lock().unwrap_or_else(PoisonError::into_inner).entry(name.to_owned()).or_default());
        match slot.get_or_init(|| self.load(name)) {
            Ok(model) => (Arc::clone(model), None),
            Err(why) => {
                let stand_in = self.given.get(MADE_UP).cloned().unwrap_or_else(|| Arc::new(sample::made_up()));
                (stand_in, Some(format!("human model {name:?}: {why}; the made-up one is shown")))
            }
        }
    }

    fn load(&self, name: &str) -> Result<Arc<HumanModel>, String> {
        let folder = self.folder.as_ref().ok_or("no folder of human models is set")?;
        // A name from a level or a save stays inside the folder.
        let plain = Path::new(name).components().all(|c| matches!(c, Component::Normal(_)));
        if !plain || name.is_empty() || name.contains(['/', '\\']) {
            return Err("that is no name of a file".to_owned());
        }
        let path = folder.join(format!("{name}.sfhuman"));
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        HumanModel::from_bytes(&bytes).map(Arc::new).map_err(|e| format!("{}: {e}", path.display()))
    }
}
