//! The grip lab (`view level:grip-lab`, scene `level-grip-lab`; `docs/specs/test-levels.md` "Grip lab", `OU5a`,
//! owner check IN-OU-grip): one prop of each object-use class on a table, the chair and the stool beside it, and one
//! NPC. The first in-game run of the holding code with no use clips: the player grabs each prop in third person
//! (Carry, the `IN35` `HeldProp` path: it rides the hand on its guessed grip), and the owner tunes the grips by
//! editing `bevyrrowind/base/records/object_use.ron` while the lab runs.
//!
//! Controls: the scene kit (`levels/grip-lab.kit.ron`, Ctrl+Backspace; quick keys Alt+5 and Alt+6, free in the
//! game's bindings). The kit's toast confirms every press and two things the lab does on its own:
//! - **Fetch** (`fetch`, Alt+5): the lab's NPC fetches the bucket and gives it to the player (`AI31` errand
//!   `ErrandTarget::Give`, `IN45`'s one-link hand-over); its end shows as `bucket errand: <result>`.
//! - **Reload** (`reload`, Alt+6) says what the last object-use rebuild loaded. Every rebuild (`OU1`: a dev build
//!   reloads the base mod's record files from disk on save) shows `object_use.ron reloaded: N uses, K issues`.
//!
//! The props are the level's `placed` records (loose items: physics pivots with their `ItemBase`, never furniture
//! statics, so BG-208's precombined statics are not in play); the chair and the stool are furniture placements.

use bevy::prelude::*;
use mw_game_core::player::PlayerBody;
use mw_walkers_bevy::errand::{ErrandDone, ErrandTarget, StartErrand};
use mw_walkers_bevy::walkers::Walker;
use sf_interaction_bevy::{ObjectUseChanged, ObjectUseData};
use sf_physics_bevy::ItemBase;
use sf_scenekit_bevy::{KitAppExt, KitToast};

use crate::level::actors::LevelActor;

/// The level's name: the lab's actions run in it.
pub const LEVEL: &str = "grip-lab";
/// The record the fetch button sends the NPC for (the level's `bucket`).
pub const BUCKET: &str = "misc_com_bucket_01";
/// The kit's action ids.
pub const ACTIONS: [&str; 2] = ["fetch", "reload"];

/// The bucket errand the lab started (its holder), for the toast at its end.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GripLab {
    pub errand: Option<Entity>,
}

/// Adds the lab's actions and toasts to a level run.
pub fn add(app: &mut App) {
    app.init_resource::<GripLab>()
        .add_message::<StartErrand>()
        .add_message::<ErrandDone>()
        .add_message::<ObjectUseChanged>()
        .add_systems(Update, (reloaded, errand_done));
    app.kit_action("fetch", |world, _| fetch(world));
    app.kit_action("reload", |world, _| summary(world));
}

/// What the object-use table holds now: `N uses, K issues` (no table: none).
#[must_use]
pub fn summary(world: &World) -> String {
    match world.get_resource::<ObjectUseData>() {
        Some(d) => format!("object_use.ron: {} uses, {} issues", d.table().uses.len(), d.issues().len()),
        None => "object_use.ron: not loaded".to_owned(),
    }
}

/// `fetch`: the level's walker NPC fetches the bucket and gives it to the player body.
fn fetch(world: &mut World) -> String {
    let Some(player) = world.query_filtered::<Entity, With<PlayerBody>>().iter(world).next() else {
        return "no player body".to_owned();
    };
    let bucket = world.query::<(Entity, &ItemBase)>().iter(world).find(|(_, b)| b.base.id.as_str().eq_ignore_ascii_case(BUCKET)).map(|(e, _)| e);
    let Some(bucket) = bucket else {
        return "no bucket in the lab (taken, or not streamed in)".to_owned();
    };
    let Some(holder) = world.query_filtered::<Entity, (With<LevelActor>, With<Walker>)>().iter(world).next() else {
        return "no lab NPC".to_owned();
    };
    world.resource_mut::<GripLab>().errand = Some(holder);
    world.write_message(StartErrand { holder, prop: bucket, to: ErrandTarget::Give(player) });
    "The NPC fetches the bucket for you".to_owned()
}

fn now(time: &Time<Real>) -> f32 {
    time.elapsed_secs()
}

/// Every object-use rebuild (a save of `object_use.ron` in a dev build) shows on the kit's toast (also the object-use
/// lab's).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn reloaded(mut changed: MessageReader<ObjectUseChanged>, data: Option<Res<ObjectUseData>>, toast: Option<ResMut<KitToast>>, time: Res<Time<Real>>) {
    if changed.read().count() == 0 {
        return;
    }
    let (Some(data), Some(mut toast)) = (data, toast) else { return };
    let text = format!("object_use.ron reloaded: {} uses, {} issues", data.table().uses.len(), data.issues().len());
    toast.show(text, now(&time));
}

/// The bucket errand's end shows on the kit's toast.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn errand_done(mut done: MessageReader<ErrandDone>, mut lab: ResMut<GripLab>, toast: Option<ResMut<KitToast>>, time: Res<Time<Real>>) {
    let Some(holder) = lab.errand else {
        done.clear();
        return;
    };
    let Some(d) = done.read().find(|d| d.holder == holder).copied() else { return };
    lab.errand = None;
    if let Some(mut toast) = toast {
        toast.show(format!("bucket errand: {:?}", d.result), now(&time));
    }
}

#[cfg(test)]
#[path = "grip_lab_tests.rs"]
mod tests;
