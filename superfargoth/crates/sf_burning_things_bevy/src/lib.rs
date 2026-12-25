//! Usable objects in the world that reacts (`superfargoth/docs/specs/fire-and-things.md`): joins `sf_reactions_bevy` (states and what
//! meets them) and `sf_interaction_bevy` (verbs, breakables, lamps), which do not know each other. What happens is content.
//!
//! - **A thing** ([`Thing`]) beside its `Reacts`: this carrier is that placed object.
//! - **Tags**: the tag of a state that runs is a tag of the object, so a verb can ask `none: ["state.burning"]`.
//! - **Wear** (`harms` of the state): damage to the object's `destructible`. One without it only burns out.
//! - **Verbs** (`meets` of the outcome): those tags arrive at the object.
//! - **Lamps** (`lamp` of the state): the state is the light. Whichever of the two changed, the other follows; put back to the start or
//!   switched on, the state follows the lamp. Switched off, a lamp is only a lamp.
//! - **Breaking** (`spills` of the state): what is destroyed while the state runs gives those tags to whoever is near.
//! - **Made of** (`stand.rs`): while the reactions are on, an object nobody made a carrier gets one by its def (`sf.effects.thing`).
//!
//! Nothing runs while no message came and no lamp changed.

use std::collections::BTreeMap;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use glam::Vec3;
use sf_coords::WorldPos;
use sf_interaction::TagId;
use sf_interaction_bevy::{
    DebrisSystems, DestroySystems, Destroyed, IndexChange, InteractionStateTags, InteractionSystems, LightChanged, LightRest, Lights, OutcomeRequested, PropDamage,
    SetLight,
};
use sf_reactions_bevy::{Carrying, ReactionSettings, ReactionSystems, Reacts, StatesChanged, Stimulus, Tell, Told, WorldRulesRes, Worn};
use sf_world::PlacementId;
use sf_world_bevy::{WorldPosOf, WorldspaceRegistry};

mod stand;
#[cfg(test)]
mod tests;

pub use stand::{Bodies, Body, forget_world};

/// The placed object this carrier is.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[require(Shown)]
pub struct Thing(pub PlacementId);

/// The tags its object has from its states.
#[derive(Component, Clone, Debug, Default)]
struct Shown(Vec<TagId>);

/// The carrier of each placed object.
#[derive(Resource, Clone, Debug, Default)]
struct Things(BTreeMap<PlacementId, Entity>);

/// Runs in `FixedUpdate`.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BurningThings {
    /// Objects of the index get their carrier.
    Stand,
    /// Verbs reach their object, before the reactions.
    Meet,
    /// What broke gets out what ran on it, while it still stands.
    Spill,
    /// What the reactions did reaches the objects.
    Follow,
}

/// On top of `SfReactionsPlugin` and `SfInteractionPlugin`.
#[derive(Clone, Copy, Debug, Default)]
pub struct BurningThingsPlugin;

impl Plugin for BurningThingsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Things>()
            .init_resource::<stand::Listed>()
            .init_resource::<WorldspaceRegistry>()
            .add_message::<IndexChange>()
            .init_resource::<InteractionStateTags>()
            .init_resource::<Lights>()
            // A host whose reactions come later, or not at all.
            .init_resource::<ReactionSettings>()
            .init_resource::<WorldRulesRes>()
            .add_message::<StatesChanged>()
            .add_message::<Worn>()
            .add_message::<Told>()
            .add_message::<Stimulus>()
            .add_message::<OutcomeRequested>()
            .add_message::<Destroyed>()
            .add_message::<PropDamage>()
            .add_message::<SetLight>()
            .add_message::<LightChanged>()
            .add_message::<LightRest>()
            .add_observer(come)
            .add_observer(leave)
            .configure_sets(
                FixedUpdate,
                (
                    BurningThings::Stand.before(BurningThings::Meet),
                    BurningThings::Meet.before(ReactionSystems),
                    BurningThings::Spill.after(DestroySystems::Release).before(DebrisSystems::Spawn),
                    BurningThings::Follow.after(ReactionSystems).after(InteractionSystems::Apply),
                ),
            )
            .add_systems(
                FixedUpdate,
                (
                    (stand::list.run_if(on_message::<IndexChange>), stand::stand.run_if(stand::news)).chain().in_set(BurningThings::Stand),
                    meet.in_set(BurningThings::Meet).run_if(on_message::<OutcomeRequested>),
                    spill.in_set(BurningThings::Spill).run_if(on_message::<Destroyed>),
                    (tags.run_if(on_message::<StatesChanged>), wear.run_if(on_message::<Worn>), lamps.run_if(lamps_asked)).chain().in_set(BurningThings::Follow),
                ),
            );
    }
}

fn come(insert: On<Insert<Thing>>, things: Query<&Thing>, mut all: ResMut<Things>) {
    if let Ok(thing) = things.get(insert.entity) {
        all.0.insert(thing.0, insert.entity);
    }
}

fn leave(remove: On<Remove<Thing>>, things: Query<(&Thing, &Shown)>, mut all: ResMut<Things>, mut mirror: ResMut<InteractionStateTags>) {
    let Ok((thing, shown)) = things.get(remove.entity) else { return };
    if all.0.get(&thing.0) == Some(&remove.entity) {
        all.0.remove(&thing.0);
    }
    for tag in &shown.0 {
        mirror.remove(thing.0, *tag);
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn meet(mut outcomes: MessageReader<OutcomeRequested>, things: Res<Things>, mut out: MessageWriter<Told>) {
    for o in outcomes.read().filter(|o| !o.effects.meets.is_empty()) {
        let Some(who) = things.0.get(&o.target) else { continue };
        out.write(Told { who: *who, what: Tell::Meets(o.effects.meets.iter().map(|t| t.as_str().into()).collect()) });
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn spill(mut breaks: MessageReader<Destroyed>, things: Res<Things>, rules: Res<WorldRulesRes>, carriers: Query<&Carrying>, mut out: MessageWriter<Stimulus>) {
    for Destroyed(b) in breaks.read().filter(|b| b.0.removes) {
        let Some(carrying) = things.0.get(&b.placement).and_then(|e| carriers.get(*e).ok()) else { continue };
        for spills in carrying.states().running().filter_map(|s| rules.0.state(s).spills.as_ref()) {
            out.write(Stimulus { tags: spills.tags.clone(), at: WorldPos::from_f64(b.point.as_dvec3()), radius: spills.reach_m });
        }
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn tags(mut changed: MessageReader<StatesChanged>, rules: Res<WorldRulesRes>, mut things: Query<(&Thing, &Carrying, &mut Shown)>, mut mirror: ResMut<InteractionStateTags>) {
    for change in changed.read() {
        let Ok((thing, carrying, mut shown)) = things.get_mut(change.who) else { continue };
        let now: Vec<TagId> = carrying.states().running().map(|s| TagId::of(rules.0.state(s).tag.as_str())).collect();
        for old in shown.0.iter().filter(|t| !now.contains(t)) {
            mirror.remove(thing.0, *old);
        }
        for new in &now {
            mirror.insert(thing.0, *new);
        }
        shown.0 = now;
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn wear(mut worn: MessageReader<Worn>, rules: Res<WorldRulesRes>, things: Query<(&Thing, &Reacts)>, at: WorldPosOf, mut out: MessageWriter<PropDamage>) {
    for w in worn.read() {
        let (Ok((thing, reacts)), Some(at)) = (things.get(w.who), at.get(w.who)) else { continue };
        let Some(harms) = &rules.0.state(w.state).harms else { continue };
        let point = at.offset(reacts.foot + Vec3::Y * (reacts.height / 2.0)).to_f64().as_vec3();
        out.write(PropDamage { placement: thing.0, amount: harms.amount, kind: TagId::of(&harms.kind), point, dir: Vec3::Y, culprit: None });
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn lamps_asked(settings: Res<ReactionSettings>, lights: Res<Lights>, things: Res<Things>, changed: Res<Messages<StatesChanged>>) -> bool {
    settings.enabled && (lights.is_changed() || things.is_changed() || !changed.is_empty())
}

/// A lamp and its state say the same: the one that did not change follows.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn lamps(
    mut changed: MessageReader<StatesChanged>,
    (lights, things, rules): (Res<Lights>, Res<Things>, Res<WorldRulesRes>),
    carriers: Query<(&Reacts, &Carrying)>,
    (mut set, mut tell): (MessageWriter<SetLight>, MessageWriter<Told>),
) {
    let met: Vec<Entity> = changed.read().filter(|c| !c.anew).map(|c| c.who).collect();
    for (placement, light) in lights.iter() {
        let Some(who) = things.0.get(&placement) else { continue };
        let Ok((reacts, carrying)) = carriers.get(*who) else { continue };
        let Some(state) = rules.0.lamp_of(&reacts.own) else { continue };
        let runs = carrying.states().running().any(|s| s == state);
        if runs == light.state.lit {
            continue;
        }
        if met.contains(who) {
            set.write(SetLight { placement, lit: runs, culprit: None, cause: Some(TagId::of(rules.0.state(state).tag.as_str())) });
        } else {
            tell.write(Told { who: *who, what: Tell::Set(state, light.state.lit) });
        }
    }
}
