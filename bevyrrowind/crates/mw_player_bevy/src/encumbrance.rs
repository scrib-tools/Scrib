//! Carried weight in play (inventory.md "Weight", INV7): the host player's carried total (the sheet's
//! `Role::Encumbrance`, fed from the bag by `mw_rpg_bevy::stats`) over its carry capacity
//! (`Role::CarryCapacity`), through the game's graded rule ([`mw_combat::load::LoadParams::move_limit`],
//! tunables `inventory.load.*` read into [`CombatTuning`]), into the body's [`ActionMoveLimit`] before the
//! action step: more stamina per sprint and jump when heavy, over the limit no sprint and a slower body.
//! The worn-only equip load (C27, [`crate::vitals`]) is a separate number and stays so.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use mw_game_core::player::{HOST_KEY, PlayerBody, PlayerCharacter};
use sf_action_bevy::{ActionMoveLimit, ActionSystems};
use sf_stats_bevy::sf_stats::Role;
use sf_stats_bevy::{StatTableRes, Stats};

use crate::combat::CombatTuning;

pub(crate) fn add(app: &mut App) {
    app.add_systems(FixedUpdate, limit_player_move.before(ActionSystems::Step));
}

/// The host player's sheet → its body's [`ActionMoveLimit`] (written only when it changes).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn limit_player_move(
    mut commands: Commands,
    table: Option<Res<StatTableRes>>,
    tuning: Option<Res<CombatTuning>>,
    characters: Query<(&PlayerCharacter, &Stats)>,
    mut bodies: Query<(Entity, Option<&mut ActionMoveLimit>), With<PlayerBody>>,
) {
    let Some(table) = table else { return };
    let params = tuning.map_or_else(mw_combat::load::LoadParams::default, |t| t.load);
    let Some((_, stats)) = characters.iter().find(|(c, _)| c.key == HOST_KEY) else { return };
    let view = stats.view(&table.0);
    let role = |r: Role| view.role(r).map(|i| view.modified(i));
    // A table without the roles has no load rule: no limit.
    let limit = match (role(Role::Encumbrance), role(Role::CarryCapacity)) {
        (Some(carried), Some(capacity)) => params.move_limit(carried, capacity),
        _ => sf_action::MoveLimit::default(),
    };
    for (body, current) in &mut bodies {
        match current {
            Some(mut c) => {
                c.set_if_neq(ActionMoveLimit(limit));
            }
            None => {
                commands.entity(body).insert(ActionMoveLimit(limit));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sf_console_bevy::sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
    use sf_stats_bevy::sf_stats::{ApplyCtx, Cause, CauseKind, Inputs, Settle, Sheet, StatDef, StatIdx, StatKind, StatOp, StatOwner, StatTable, TestModel};
    use sf_stats_bevy::StatRules;

    use super::*;

    fn value(key: &str) -> StatDef {
        StatDef { key: key.into(), kind: StatKind::Value { min: 0.0, cap: None }, group: "test".into(), public: false, label: String::new() }
    }

    /// The player's sheet carrying `carried` of `capacity`, its body, the combat tunables read live.
    fn app(capacity: f32, carried: f32) -> (App, Entity) {
        let table = StatTable::new(vec![value("capacity"), value("encumbrance")], &[(Role::CarryCapacity, "capacity".into()), (Role::Encumbrance, "encumbrance".into())])
            .expect("table builds");
        let rules = TestModel::default().rules();
        let inputs = Inputs::default();
        let mut sheet = Sheet::new(&table);
        let ops = [StatOp::SetBase { stat: StatIdx(0), value: capacity }, StatOp::SetBase { stat: StatIdx(1), value: carried }];
        let ctx = ApplyCtx { owner: StatOwner::Player(HOST_KEY), cause: Cause { kind: CauseKind::Rules, source: None, tick: 0 }, inputs: &inputs };
        assert_eq!(sf_stats_bevy::sf_stats::apply(&table, &rules, &mut sheet, &ops, &ctx, &mut Vec::new()), 0);
        sheet.settle(&table, &rules, &inputs, Settle::NewCharacter);
        let mut app = App::new();
        app.add_plugins(TunablesPlugin)
            .insert_resource(StatTableRes(Arc::new(table)))
            .insert_resource(StatRules(Arc::new(rules)))
            .init_resource::<CombatTuning>()
            .add_systems(Update, (crate::combat::read_tunables, limit_player_move).chain());
        crate::combat::register_tunables(&mut app);
        app.world_mut().spawn((PlayerCharacter { key: HOST_KEY }, Stats::new(StatOwner::Player(HOST_KEY), sheet, inputs)));
        let body = app.world_mut().spawn(PlayerBody).id();
        app.update();
        (app, body)
    }

    fn limit(app: &App, body: Entity) -> sf_action::MoveLimit {
        app.world().get::<ActionMoveLimit>(body).expect("the body got its limit").0
    }

    /// 120 of 100: no sprint, 20 % slower; the floor tunable overrides it live (wired, not only declared).
    #[test]
    fn the_players_load_limits_its_body_and_the_floor_tunable_changes_it() {
        let (mut app, body) = app(100.0, 120.0);
        let over = limit(&app, body);
        assert!(!over.sprint && (over.speed_scale - 0.8).abs() < 1e-6, "{over:?}");
        app.world_mut().write_message(SetTunable::new("inventory.load.over_speed_floor", "0.9", SetBy::Console));
        app.update();
        app.update();
        assert!((limit(&app, body).speed_scale - 0.9).abs() < 1e-6, "the floor holds it at 0.9: {:?}", limit(&app, body));
        let (app, body) = app_light();
        assert_eq!(limit(&app, body), sf_action::MoveLimit::default(), "light: no limit");
    }

    fn app_light() -> (App, Entity) {
        app(100.0, 10.0)
    }
}
