//! A conversation ends when its two sides are apart (BG-49; dialogue-presentation.md
//! "Interrupts and resume", trigger `Left`): the player and the speaker farther apart than
//! [`LEAVE_RANGE_M`], or the speaker gone (its cell unloaded). The window closes through the
//! stack, so [`super::end_closed_talk`] settles the talk as a Back would. Modern games end a
//! conversation the player walks out of (Skyrim, Witcher 3, Cyberpunk 2077); `OpenMW` pauses the
//! world in menus. Without a player body (free camera) nothing closes.
//!
//! The session side of an interrupt (`RpgCommand::Interrupt`, the resume record, DQ-31a) is not
//! built: this detector is the `Left` trigger DQ-31c names, and keeps closing the window then.

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_transform::components::GlobalTransform;
use mw_game_core::player::PlayerAvatar;
use sf_character_bevy::CharacterPlacement;
use sf_rpg::LEAVE_RANGE_M;
use sf_tunables_bevy::TunablesAppExt;
use sf_ui_bevy::ScreenStackRes;

use super::{ActiveTalk, Talkable, key};

/// [`LEAVE_RANGE_M`]'s effective value.
#[derive(Resource, Clone, Copy, Debug)]
pub(crate) struct LeaveRange(pub f32);

impl Default for LeaveRange {
    fn default() -> Self {
        Self(LEAVE_RANGE_M.default_value())
    }
}

pub(super) fn add(app: &mut App) {
    app.init_resource::<LeaveRange>();
    let _ = app
        .add_tunable(&LEAVE_RANGE_M)
        .bind_resource(|r: &mut LeaveRange, v| r.0 = v);
}

/// Closes the dialogue window once the player walked away from the speaker, or it went.
#[allow(clippy::needless_pass_by_value)] // Bevy system params
pub(crate) fn close_when_apart(
    active: Option<Res<ActiveTalk>>,
    range: Res<LeaveRange>,
    speakers: Query<(Entity, Option<&CharacterPlacement>, &GlobalTransform), With<Talkable>>,
    player: Query<&GlobalTransform, With<PlayerAvatar>>,
    mut stack: ResMut<ScreenStackRes>,
) {
    let Some(active) = active else { return };
    let Some(player) = player.iter().next() else { return };
    if !stack.0.is_open("dialogue") {
        return;
    }
    let speaker = speakers
        .iter()
        .find(|(e, placement, _)| key(*e, *placement) == active.talk.speaker)
        .map(|(_, _, at)| at.translation());
    let apart = speaker.is_none_or(|at| at.distance(player.translation()) > range.0);
    if apart {
        stack.0.close("dialogue");
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bevy_app::Update;
    use bevy_transform::components::Transform;
    use mw_rpg::NoSheets;
    use sf_records::RecordDb;
    use sf_rpg::ActorKey;
    use sf_ui_bevy::{UiRegistryRes, UiScreenRoot};
    use sf_ui_screens::DialogueScreen;
    use tes3::esp::Npc;

    use super::super::{Rpg, add_ui_router, end_closed_talk, id, registry};
    use super::*;

    fn records() -> RecordDb {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        let npc = Npc { id: "talker".into(), name: "Talker".into(), ..Default::default() };
        db.define(src, id("talker"), npc).unwrap();
        db
    }

    /// The player at the origin talking to `talker` (placement 7) at `at`.
    fn talking(at: [f32; 3]) -> (App, Entity) {
        const SPEAKER: u128 = 7;
        let mut rpg = Rpg::new(Arc::new(records())).unwrap();
        assert!(rpg.add_actor(ActorKey(SPEAKER), &id("talker"), "Balmora"));
        let (talk, view) = rpg.open(ActorKey(SPEAKER), &NoSheets).unwrap();
        let mut app = App::new();
        add_ui_router(&mut app);
        app.insert_resource(rpg)
            .insert_resource(UiRegistryRes(registry()))
            .add_systems(Update, (close_when_apart, end_closed_talk).chain());
        add(&mut app);
        let screen = app.world_mut().spawn((UiScreenRoot("dialogue".into()), DialogueScreen::new(view))).id();
        app.insert_resource(ActiveTalk { talk, screen, cause: sf_rpg::talk::TalkCause::Activate });
        app.world_mut().resource_mut::<ScreenStackRes>().0.push(&registry(), "dialogue").unwrap();
        app.world_mut().spawn((PlayerAvatar, GlobalTransform::IDENTITY));
        let speaker = app
            .world_mut()
            .spawn((
                Talkable,
                CharacterPlacement(sf_world::PlacementId(SPEAKER)),
                GlobalTransform::from(Transform::from_xyz(at[0], at[1], at[2])),
            ))
            .id();
        app.finish();
        app.update();
        (app, speaker)
    }

    fn open(app: &App) -> bool {
        app.world().resource::<ScreenStackRes>().0.is_open("dialogue") && app.world().contains_resource::<ActiveTalk>()
    }

    fn move_to(app: &mut App, e: Entity, x: f32) {
        app.world_mut().entity_mut(e).insert(GlobalTransform::from(Transform::from_xyz(x, 0.0, 0.0)));
        app.update();
        app.update();
    }

    /// BG-49: within range the talk stays; one step past `dialogue.interrupt.leave_range_m`
    /// (6 m) it closes and settles; a speaker that is gone closes it too.
    #[test]
    fn walking_away_ends_the_conversation() {
        let (mut app, speaker) = talking([1.5, 0.0, 0.0]);
        assert!(open(&app), "talking at 1.5 m");
        move_to(&mut app, speaker, 5.9);
        assert!(open(&app), "still talking at 5.9 m");
        move_to(&mut app, speaker, 6.1);
        assert!(!open(&app), "closed at 6.1 m");

        let (mut app, speaker) = talking([2.0, 0.0, 0.0]);
        app.world_mut().despawn(speaker);
        app.update();
        app.update();
        assert!(!open(&app), "closed: the speaker is gone");

        // The range is the tunable's: at 10 m the same 6.1 m step keeps the talk.
        let (mut app, speaker) = talking([2.0, 0.0, 0.0]);
        app.world_mut().resource_mut::<LeaveRange>().0 = 10.0;
        move_to(&mut app, speaker, 6.1);
        assert!(open(&app), "talking at 6.1 m with a 10 m range");
    }

    /// No player body (free camera): nothing to measure, the talk stays.
    #[test]
    fn no_player_body_keeps_the_conversation() {
        let (mut app, speaker) = talking([1.0, 0.0, 0.0]);
        let body = app.world_mut().query_filtered::<Entity, With<PlayerAvatar>>().single(app.world()).unwrap();
        app.world_mut().despawn(body);
        move_to(&mut app, speaker, 50.0);
        assert!(open(&app));
    }
}
