//! Which human models there are, and how they are drawn.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use bevy_ecs::prelude::*;
use bevy_log::warn;
use sf_human::{HumanLook, HumanModel, ModelError, sample};

/// The model that is always there ([`sample::made_up`]).
pub const MADE_UP: &str = "made-up";

/// A model from the folder, read once by whichever build needs it first; or why it could not be.
type Slot = Arc<OnceLock<Result<Arc<HumanModel>, String>>>;

/// The human models by name and how they are drawn. The host may add models, name the folder of the cooked ones and give the look it
/// read through its VFS; people that are shown are made again after each such change.
#[derive(Resource, Clone)]
pub struct HumanLibrary {
    look: Arc<HumanLook>,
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
        Self { look: Arc::new(look), given: HashMap::from([(MADE_UP.to_owned(), Arc::new(sample::made_up()))]), folder: None, read: Arc::default(), version: 0 }
    }

    #[must_use]
    pub fn look(&self) -> &Arc<HumanLook> {
        &self.look
    }

    pub fn set_look(&mut self, look: HumanLook) {
        self.look = Arc::new(look);
        self.version += 1;
    }

    /// A model under its own name, in place of one that has it.
    pub fn insert(&mut self, model: HumanModel) -> Result<(), ModelError> {
        model.check()?;
        self.given.insert(model.name.clone(), Arc::new(model));
        self.version += 1;
        Ok(())
    }

    /// Where `<name>.sfhuman` stands for every other model. What was read before is read again.
    pub fn set_folder(&mut self, folder: impl Into<PathBuf>) {
        self.folder = Some(folder.into());
        self.read = Arc::default();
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
