//! What a herd does next: `wildlife/minds.ron` planned by `sf_ai`.

use std::collections::BTreeMap;

use serde::Deserialize;
use sf_ai::htn::{Library, MethodDef, Operators, TaskDef, decompose};
use sf_ai::{BitKey, StateKeys, WorldState};
use sf_records::RecordId;

use crate::kinds::{FileError, WildlifeFile};

/// The shipped minds, under `superfargoth/base/`.
// tunables: const (file name)
pub const SHIPPED: &str = "framework/wildlife/minds.ron";

/// What the planner knows of a herd.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // the planner's conditions, each its own bit
pub struct Needs {
    pub afraid: bool,
    pub prey: bool,
    pub thirsty: bool,
    pub asleep: bool,
}

/// What a herd is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Flee,
    Chase,
    Drink,
    Rest,
    Wander,
}

/// The operators a mind's tasks may name.
const OPERATORS: [(&str, Act); 5] =
    [("flee", Act::Flee), ("chase", Act::Chase), ("drink", Act::Drink), ("rest", Act::Rest), ("wander", Act::Wander)];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MindFile {
    tasks: BTreeMap<String, TaskDef>,
    methods: BTreeMap<String, MethodDef>,
}

/// The loaded minds.
pub struct Minds {
    library: Library,
    keys: StateKeys,
    /// `afraid`, `prey`, `thirsty`, `asleep`.
    bits: [BitKey; 4],
}

impl Minds {
    /// Reads a minds file; an unknown bit, operator or task is an error that names it.
    pub fn parse(text: &str) -> Result<Self, String> {
        let file: MindFile = ron::from_str(text).map_err(|e| format!("minds: {e}"))?;
        let mut keys = StateKeys::new();
        let mut bit = |name| keys.add_bit(name).map_err(|e| format!("minds: {e}"));
        let bits = [bit("afraid")?, bit("prey")?, bit("thirsty")?, bit("asleep")?];
        let mut operators = Operators::new();
        for (name, _) in OPERATORS {
            operators.add(name);
        }
        let tasks = file.tasks.iter().map(|(n, d)| (RecordId::new(n), d));
        let methods = file.methods.iter().map(|(n, d)| (RecordId::new(n), d));
        let library = Library::from_defs(tasks, methods, &keys, &operators).map_err(|e| format!("minds: {e}"))?;
        Ok(Self { library, keys, bits })
    }

    /// The minds the framework ships.
    pub fn shipped() -> Result<Self, String> {
        Self::parse(&sf_base::FRAMEWORK.read(SHIPPED).map_err(|e| format!("{SHIPPED}: {e}"))?)
    }

    /// Every kind of `file` has a mind here.
    pub fn check(&self, file: &WildlifeFile) -> Result<(), FileError> {
        match file.kinds.iter().find(|k| self.library.task_id(&k.mind).is_none()) {
            Some(k) => Err(FileError::Invalid(format!("{}: no mind \"{}\"", k.name, k.mind))),
            None => Ok(()),
        }
    }

    /// The first step of the plan of `mind`; a mind without an answer rests.
    #[must_use]
    pub fn decide(&self, mind: &str, needs: Needs) -> Act {
        let mut state = WorldState::new(&self.keys);
        for (key, on) in self.bits.into_iter().zip([needs.afraid, needs.prey, needs.thirsty, needs.asleep]) {
            state.set_bit(key, on);
        }
        self.library
            .task_id(mind)
            .and_then(|root| decompose(&state, root, &self.library, None).ok())
            .and_then(|plan| plan.steps.first().map(|s| self.library.operators().name(s.operator).to_owned()))
            .and_then(|name| OPERATORS.iter().find(|(n, _)| *n == name).map(|(_, act)| *act))
            .unwrap_or(Act::Rest)
    }
}
