//! Emitter classes on blended far proxies (`docs/specs/emitters.md` E1c): the bake keeps each classed group's class
//! name and full-strength colour (`sf_lod::cluster::blend_emitter`); the host sets each class's live terms in
//! [`FarEmitterTerms`] (switch, sliders, records), and the shared blend materials follow it
//! (`runtime::update_materials`). A class with no terms there draws exactly as an unclassed group.

use std::collections::HashMap;
use std::sync::{LazyLock, PoisonError, RwLock};

use bevy_ecs::prelude::*;
use sf_emitters::Terms;

/// An interned emitter class name, so material keys stay `Copy` and hashable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EmitterClassId(u32);

/// Interned class names, by id. Few classes exist (content data), so the list stays small.
static NAMES: LazyLock<RwLock<Vec<String>>> = LazyLock::new(Default::default);

impl EmitterClassId {
    /// The id of `name` (the same id for the same name, process-wide).
    pub fn intern(name: &str) -> Self {
        if let Some(i) = NAMES.read().unwrap_or_else(PoisonError::into_inner).iter().position(|n| n == name) {
            return Self(index(i));
        }
        let mut names = NAMES.write().unwrap_or_else(PoisonError::into_inner);
        let i = names.iter().position(|n| n == name).unwrap_or_else(|| {
            names.push(name.to_owned());
            names.len() - 1
        });
        Self(index(i))
    }

    /// The class name.
    pub fn name(self) -> String {
        NAMES.read().unwrap_or_else(PoisonError::into_inner).get(self.0 as usize).cloned().unwrap_or_default()
    }
}

fn index(i: usize) -> u32 {
    u32::try_from(i).expect("fewer than 2^32 emitter classes")
}

/// A blended proxy surface's emitter: its class and full-strength linear colour (the authored emissive's hue
/// through the texture average).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FarEmitter {
    pub class: EmitterClassId,
    pub colour: [f32; 3],
}

/// The live terms of each emitter class, by name, set by the host (its switch, sliders and records). Empty, or a
/// class missing: the classic far emissive ([`crate::FarFieldSettings::emissive_nits`]).
#[derive(Resource, Default, Clone, Debug, PartialEq)]
pub struct FarEmitterTerms(pub HashMap<String, Terms>);

impl FarEmitterTerms {
    /// The terms of `class`, if the host set any.
    pub fn of(&self, class: EmitterClassId) -> Option<Terms> {
        if self.0.is_empty() {
            return None;
        }
        self.0.get(&class.name()).copied()
    }
}
