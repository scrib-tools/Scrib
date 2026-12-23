//! The player's body holds a page (`sf_held_page_bevy`): what the framework leaves to the game. A page taken out gives the body
//! what a use needs (as a level's held box and a seat's lead-in do), and once the hands are empty again what it brought is taken
//! back: a [`HeldHost`] left behind keeps the body's drawn frame written for nothing. A blow that does not stagger counts as a
//! hit too, so every [`HitLanded`] on the body is told on.

use bevy_ecs::prelude::*;
use bevy_transform::prelude::*;
use mw_game_core::player::PlayerBody;
use mw_walkers_bevy::held_host::{self, HUMANOID_FAMILY, HeldDrawn, HeldHost, UseSpace};
use sf_action_bevy::ActionBody;
use sf_anim_bevy::AnimSystems;
use sf_combat_bevy::HitLanded;
use sf_held_page_bevy::{HeldPagePlugin, HeldPageSystems, HolderStruck, PageInHands, PageTaken};
use sf_interaction_bevy::{ActiveUse, HolderBones, ObjectUser, UseClock};
use sf_physics_bevy::HeldAttach;

pub use sf_held_page_bevy::{CoversPages, TUNABLES};

/// On a body whose [`HeldHost`] a page brought.
#[derive(Component)]
struct HostOfPage;

pub(crate) fn add(app: &mut bevy_app::App) {
    if !app.is_plugin_added::<HeldPagePlugin>() {
        app.add_plugins(HeldPagePlugin);
    }
    app.add_message::<HitLanded>()
        .configure_sets(bevy_app::PostUpdate, HeldPageSystems::Place.after(held_host::place).after(AnimSystems::Apply))
        .add_observer(ready)
        .add_systems(bevy_app::Update, struck.before(HeldPageSystems::Watch).run_if(any_with_component::<PageInHands>.and_then(on_message::<HitLanded>)))
        .add_systems(bevy_app::Last, take_back.run_if(any_with_component::<HostOfPage>));
}

/// What the held host and the use's runtime need of the player's body.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn ready(taken: On<PageTaken>, mut commands: Commands, bodies: Query<(&ActionBody, &Transform, Has<HeldHost>), With<PlayerBody>>) {
    let Ok((body, at, hosts)) = bodies.get(taken.holder) else { return };
    let mut holder = commands.entity(taken.holder);
    holder.insert((UseSpace::new(body.frame_origin.offset(at.translation)), HolderBones::default(), UseClock::default()));
    if !hosts {
        holder.insert((HeldHost::default(), HostOfPage));
    }
    holder.insert_if_new(HeldAttach(None));
    #[allow(clippy::default_trait_access, reason = "the tags' SmallVec is not a dependency here")]
    holder.insert_if_new(ObjectUser { skeleton: HUMANOID_FAMILY.into(), right_handed: true, tags: Default::default() });
}

fn struck(mut hits: MessageReader<HitLanded>, mut out: MessageWriter<HolderStruck>) {
    out.write_batch(hits.read().map(|h| HolderStruck { holder: h.defender }));
}

/// The host a page brought goes once nothing uses it: no page, no use (this one's or a later one), and the fingers are open.
#[allow(clippy::type_complexity)] // a query
fn take_back(mut commands: Commands, bodies: Query<(Entity, &HeldHost), (With<HostOfPage>, Without<ActiveUse>)>, pages: Query<&PageInHands>) {
    for (body, host) in &bodies {
        if !host.busy() && pages.iter().all(|p| p.holder != body) {
            commands.entity(body).try_remove::<(HostOfPage, HeldHost, HeldDrawn)>();
        }
    }
}
