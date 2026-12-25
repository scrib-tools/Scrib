//! What legs do to the water they go through: every frame the host lists the feet near water ([`WadingFeet`]), and here each is
//! followed by the rules of its record ([`sf_fx::Wade`]) and asks for its effects. Presentation only. Needs no renderer: who draws
//! answers the requests.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_app::{App, Plugin, PostUpdate};
use bevy_ecs::prelude::*;
use bevy_math::{DVec3, Vec3};
use bevy_time::Time;
use sf_coords::WorldPos;
use sf_fx::{FxPlace, FxRequest, PlayFx, Wade, WadingLimb};
use sf_fx_bevy::FxSystems;

/// One foot as it is drawn now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WadingFoot {
    /// The same one next frame.
    pub key: u64,
    /// World place of its lowest point.
    pub at: DVec3,
    /// Height of the water there; `None`: no water.
    pub surface: Option<f64>,
    /// How large its body is against a person's: its splashes are as much larger.
    pub girth: f32,
}

/// The feet of this frame. The host fills it before [`WadingSystems::Step`], which takes the list and leaves it empty. A foot that is
/// not listed is forgotten.
#[derive(Resource, Clone, Debug, Default)]
pub struct WadingFeet {
    pub rules: Option<Arc<Wade>>,
    pub feet: Vec<WadingFoot>,
}

/// The feet that are followed.
#[derive(Resource, Debug, Default)]
pub struct Wading(HashMap<u64, WadingLimb>);

impl Wading {
    /// Whether this foot has something left to do away from the water (it drips): the host goes on listing it.
    #[must_use]
    pub fn busy(&self, key: u64) -> bool {
        self.0.get(&key).is_some_and(|limb| !limb.idle())
    }

    /// How many feet are followed.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WadingSystems {
    /// Follows the feet, in `PostUpdate`; what they ask for plays in the same frame.
    Step,
}

/// Splashes of legs, for a host that lists the feet.
pub struct WadingPlugin;

impl Plugin for WadingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WadingFeet>().init_resource::<Wading>().add_message::<FxRequest>().add_systems(
            PostUpdate,
            step.in_set(WadingSystems::Step).before(FxSystems::Run).run_if(|feet: Res<WadingFeet>, wading: Res<Wading>| !feet.feet.is_empty() || !wading.is_empty()),
        );
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn step(time: Res<Time>, mut feet: ResMut<WadingFeet>, mut wading: ResMut<Wading>, mut out: MessageWriter<FxRequest>) {
    let list = std::mem::take(&mut feet.feet);
    let Some(rules) = feet.rules.clone() else {
        wading.0.clear();
        return;
    };
    let mut before = std::mem::take(&mut wading.0);
    for foot in list {
        let mut limb = before.remove(&foot.key).unwrap_or_default();
        if let Some(cue) = limb.step(&rules, foot.at.to_array(), foot.surface, time.delta_secs()) {
            let place = FxPlace::World(WorldPos::from_f64(DVec3::from_array(cue.at)));
            out.write(PlayFx { size: cue.size * foot.girth, dir: Vec3::from_array(cue.dir), ..PlayFx::new(cue.effect.clone(), place) }.into());
        }
        wading.0.insert(foot.key, limb);
    }
}

#[cfg(test)]
#[path = "wading_tests.rs"]
mod tests;
