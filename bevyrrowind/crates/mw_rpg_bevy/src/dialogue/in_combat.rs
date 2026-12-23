//! Someone who fights the player does not chat (BG-377; scripting-adapter.md "Talking to someone who fights you").
//!
//! - **Gate.** In [`ActivationSystems::Gates`], a use by the player that would open a talk is refused with [`IN_COMBAT`]
//!   when the person is hostile to the player ([`AiHostilities`]), a script's `Activate` included. A fight with somebody
//!   else refuses nothing, and a dead body stays searchable. A guard who pursues the player is not hostile yet, so walking
//!   up to them and turning yourself in still works.
//! - **Message.** The refusal shows the content's `sActorInCombat` line as a toast.
//!
//! `OpenMW` does the same in `Npc::activate` (`apps/openmw/mwclass/npc.cpp` @ 4e718b50, 798-844: `FailedAction`), and
//! refuses pursuing guards too. Talks nobody pressed for (an arrest, a script's `ForceGreeting`) ask no such question.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use mw_game_core::player::HOST_KEY;
use mw_interaction::activation::DefaultAction;
use mw_interaction::runs_default;
use mw_walkers_bevy::physics::Dead;
use sf_ai::PerceptTarget;
use sf_ai_bevy::AiHostilities;
use sf_character_bevy::CharacterPlacement;
use sf_interaction_bevy::sf_interaction::TagId;
use sf_interaction_bevy::{ActivationSystems, PendingUses, UseRefused};
use sf_rpg::ActorKey;
use sf_script_bevy::{PLAYER, ScriptPlacements};
use sf_ui_bevy::Toasts;

use super::persuasion::gmst_text;
use super::{Rpg, id};

/// Why the use was refused.
const IN_COMBAT: TagId = TagId::of("in_combat");

pub(super) fn add(app: &mut App) {
    app.add_message::<UseRefused>().add_systems(
        Update,
        (refuse_fighters.in_set(ActivationSystems::Gates), say_why.after(ActivationSystems::Default)),
    );
}

/// Whether `actor` fights the host's player.
pub(super) fn fights_player(hostilities: Option<&AiHostilities>, actor: ActorKey) -> bool {
    hostilities.is_some_and(|h| h.hostile(actor, PerceptTarget::Player(HOST_KEY)))
}

/// Module docs, "Gate".
#[allow(clippy::needless_pass_by_value)] // system parameters
fn refuse_fighters(
    pending: Option<ResMut<PendingUses>>,
    hostilities: Option<Res<AiHostilities>>,
    placements: Option<Res<ScriptPlacements>>,
    rpg: Option<Res<Rpg>>,
    dead: Query<&CharacterPlacement, With<Dead>>,
) {
    let (Some(mut pending), Some(placements), Some(rpg)) = (pending, placements, rpg) else { return };
    if pending.uses().is_empty() {
        return;
    }
    for u in pending.uses_mut() {
        let target = u.activation.target;
        if u.activation.actor == PLAYER
            && runs_default(DefaultAction::Dialogue, u.verb)
            && fights_player(hostilities.as_deref(), ActorKey(target.0))
            && placements.get(target).is_some_and(|p| rpg.is_npc(&id(&p.record)))
            && !crate::body_loot::is_dead_body(dead.iter(), target.0)
        {
            u.refuse(IN_COMBAT);
        }
    }
}

/// Module docs, "Message".
#[allow(clippy::needless_pass_by_value)] // system parameters
fn say_why(mut refused: MessageReader<UseRefused>, rpg: Option<Res<Rpg>>, toasts: Option<ResMut<Toasts>>) {
    if !refused.read().any(|r| r.reason == IN_COMBAT) {
        return;
    }
    let (Some(rpg), Some(mut toasts)) = (rpg, toasts) else { return };
    toasts.push(gmst_text(rpg.records(), "sActorInCombat", "This person is fighting you."));
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use mw_interaction::activation::verb;
    use sf_ai::{CombatConfig, HostileReason, PerceptClock};
    use sf_interaction_bevy::{InteractionPlugin, ScriptActivate, UseApproved};
    use sf_records::RecordDb;
    use sf_script_bevy::sf_script::Handle;
    use sf_script_bevy::{Activated, ActivationOutcome, Placed};
    use sf_world::PlacementId;
    use tes3::esp::{GameSetting, GameSettingValue, Npc};

    use super::*;

    const CLERK: u128 = 1;
    const CRATE: u128 = 2;

    /// Every approved target, kept across frames.
    #[derive(Resource, Default)]
    struct Approved(Vec<u128>);

    fn keep(mut approved: MessageReader<UseApproved>, mut kept: ResMut<Approved>) {
        kept.0.extend(approved.read().map(|a| a.activation.target.0));
    }

    /// The gate and its message over the real pipeline: a clerk and a crate, both loaded.
    fn app() -> App {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        db.define(src, id("clerk"), Npc { id: "clerk".into(), ..Default::default() }).unwrap();
        let line = GameSettingValue::String("Not while we fight.".into());
        db.define(src, id("sActorInCombat"), GameSetting { id: "sActorInCombat".into(), value: line, ..Default::default() }).unwrap();
        let mut placements = ScriptPlacements::default();
        for (key, record) in [(CLERK, "clerk"), (CRATE, "crate")] {
            let placed = Placed { record: record.into(), worldspace: "a hall".into(), position: [0.0; 3], radius: 1.0 };
            placements.loaded.insert(Handle(key), placed);
        }
        let mut app = App::new();
        app.add_plugins(InteractionPlugin)
            .insert_resource(Rpg::new(Arc::new(db)).unwrap())
            .insert_resource(placements)
            .init_resource::<AiHostilities>()
            .init_resource::<Toasts>()
            .init_resource::<Approved>()
            .add_systems(Update, keep.after(ActivationSystems::Default));
        add(&mut app);
        app
    }

    fn fight(app: &mut App, who: u128, target: PerceptTarget) {
        let mut book = app.world_mut().resource_mut::<AiHostilities>();
        let _ = book.entry(ActorKey(who)).add(target, HostileReason::Script, PerceptClock::new(0, 1.0 / 60.0), &CombatConfig::default());
    }

    /// The player uses `target`; whether it got through, and the messages so far.
    fn press(app: &mut App, target: u128, verb: Option<&str>) -> (bool, Vec<String>) {
        let activation = Activated { target: Handle(target), actor: PLAYER, verb: verb.map(|v| TagId::of(v).0) };
        app.world_mut().write_message(ActivationOutcome { activation, handled: false });
        run(app)
    }

    fn run(app: &mut App) -> (bool, Vec<String>) {
        app.world_mut().resource_mut::<Approved>().0.clear();
        app.update();
        let said = app.world().resource::<Toasts>().queue().visible().iter().map(|t| t.text.clone()).collect();
        (!app.world().resource::<Approved>().0.is_empty(), said)
    }

    #[test]
    fn who_fights_the_player_refuses_to_talk_and_says_why() {
        let mut app = app();
        assert_eq!(press(&mut app, CLERK, None), (true, vec![]), "calm");
        fight(&mut app, CLERK, PerceptTarget::Player(HOST_KEY));
        let line = "Not while we fight.".to_owned();
        assert_eq!(press(&mut app, CLERK, None), (false, vec![line.clone()]), "the content's own line, once");
        assert_eq!(run(&mut app), (false, vec![line]), "one press, one message");
        assert!(!press(&mut app, CLERK, Some(verb::TALK)).0, "the talk verb as well");
        app.world_mut().write_message(ScriptActivate { target: Handle(CLERK), actor: PLAYER, verb: None });
        assert!(!run(&mut app).0, "and the Activate of its script");
        let _ = app.world_mut().resource_mut::<AiHostilities>().remove(ActorKey(CLERK));
        assert!(press(&mut app, CLERK, None).0, "the fight is over");
    }

    #[test]
    fn a_fight_with_somebody_else_a_dead_body_and_a_thing_refuse_nothing() {
        let mut other = app();
        fight(&mut other, CLERK, PerceptTarget::Actor(ActorKey(9)));
        assert_eq!(press(&mut other, CLERK, None), (true, vec![]), "it fights somebody else");

        let mut dead = app();
        fight(&mut dead, CLERK, PerceptTarget::Player(HOST_KEY));
        dead.world_mut().spawn((CharacterPlacement(PlacementId(CLERK)), Dead));
        assert_eq!(press(&mut dead, CLERK, None), (true, vec![]), "searched, not talked to");

        let mut thing = app();
        fight(&mut thing, CRATE, PerceptTarget::Player(HOST_KEY));
        assert_eq!(press(&mut thing, CRATE, None), (true, vec![]), "no person");
    }
}
