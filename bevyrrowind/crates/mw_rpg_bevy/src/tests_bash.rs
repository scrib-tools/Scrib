//! `IN37c3` headless tests of the bash inputs (interaction-adapter.md "Bashing (IN37c)"): the host
//! player's `BashBlows` from Strength 50, readiness and the `CarriedRight` club (14 blunt drawn, 4
//! hand sheathed or empty, 7 at half condition, `None` for an actor and with the switch off), and
//! `InteractionBashRules` following a tunable change.
#![allow(clippy::float_cmp)] // the forces are exact in f32

use std::sync::Arc;
use std::time::Duration;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use mw_game_core::player::{PlayerAvatar, PlayerCharacter};
use mw_interaction::breakable::kind;
use mw_interaction::tunables as t;
use mw_rpg::{ATTR_HEALTH, MwEquipRules};
use mw_stats::attr;
use sf_character::Readiness;
use sf_character_bevy::CharacterReadiness;
use sf_interaction_bevy::sf_interaction::{Blow, UserKey};
use sf_interaction_bevy::{BashBlows, InteractionBashRules};
use sf_records::{RecordDb, RecordId};
use sf_rpg::{ActorKey, AttrValue, Attrs};
use sf_stats_bevy::sf_stats::{Cause, CauseKind, StatOp};
use sf_stats_bevy::{StatRules, Stats};
use sf_tunables_bevy::{SetBy, Tunables, TunablesPlugin};
use tes3::esp::{Weapon, WeaponType};

use crate::bash::PLAYER_USER;
use crate::dialogue::Rpg;
use crate::stats::MwStats;

const CLUB: &str = "test_club";

/// The effects fixture plus a one-handed club: chop 14 (its best), condition 100.
fn db() -> Arc<RecordDb> {
    let mut db = Arc::into_inner(crate::effects::test_records::db(&[])).expect("unshared");
    let src = db.add_source("weapons", &[]);
    let mut club = Weapon { id: CLUB.into(), mesh: "w\\club.nif".into(), ..Default::default() };
    club.data.weapon_type = WeaponType::BluntOneHand;
    club.data.health = 100;
    (club.data.chop_max, club.data.slash_max, club.data.thrust_max) = (14, 10, 4);
    db.define(src, RecordId::new(CLUB), club).unwrap();
    Arc::new(db)
}

/// The player at Strength 50, the avatar `readiness`, the bash inputs registered.
fn app(readiness: Readiness) -> App {
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)))
        .init_resource::<InteractionBashRules>()
        .init_resource::<BashBlows>();
    let db = db();
    crate::stats::add(&mut app, Some(db.clone()));
    app.insert_resource(Rpg::new(db).expect("rpg host"));
    app.world_mut().spawn((PlayerAvatar, CharacterReadiness(readiness)));
    crate::bash::add(&mut app);
    set_strength(&mut app, 50.0);
    app
}

fn set_strength(app: &mut App, value: f32) {
    let world = app.world_mut();
    let stats = world.resource::<MwStats>().clone();
    let rules = world.resource::<StatRules>().0.clone();
    let mut q = world.query_filtered::<&mut Stats, With<PlayerCharacter>>();
    let mut sheet = q.single_mut(world).expect("the player sheet");
    let op = StatOp::SetBase { stat: stats.table.idx.attributes[attr::STRENGTH], value };
    let cause = Cause { kind: CauseKind::Rules, source: None, tick: 0 };
    assert_eq!(sheet.apply(&stats.table.table, &rules, &[op], cause, &mut Vec::new()), 0);
}

/// The club into the player's loadout at `attrs`, equipped in `CarriedRight`.
fn equip_club(app: &mut App, attrs: Attrs) {
    let world = app.world_mut();
    let rules = MwEquipRules::from_records(&world.resource::<MwStats>().db.clone());
    let mut rpg = world.resource_mut::<Rpg>();
    let loadout = &mut rpg.state.pc.loadout;
    let stack = loadout.add(RecordId::new(CLUB), 1, attrs).expect("added");
    rules.equip(loadout, stack).expect("equipped");
}

fn blow_of(app: &App, user: UserKey) -> Option<Blow> {
    (app.world().resource::<BashBlows>().0)(user)
}

fn force_kind(app: &App) -> (f32, sf_interaction_bevy::sf_interaction::TagId, bool) {
    let b = blow_of(app, PLAYER_USER).expect("the player swings");
    (b.force, b.kind, b.bare_handed)
}

#[test]
fn drawn_club_swings_fourteen_blunt() {
    let mut app = app(Readiness::Drawn);
    equip_club(&mut app, Attrs::new());
    app.update();
    assert_eq!(force_kind(&app), (14.0, kind::BLUNT, false));
    // An actor gets no blow.
    assert_eq!(blow_of(&app, UserKey::Actor(ActorKey(7))), None);
}

#[test]
fn sheathed_or_empty_hand_punches() {
    let mut sheathed = app(Readiness::Sheathed);
    equip_club(&mut sheathed, Attrs::new());
    sheathed.update();
    assert_eq!(force_kind(&sheathed), (4.0, kind::HAND, true));
    let mut empty = app(Readiness::Drawn);
    empty.update();
    assert_eq!(force_kind(&empty), (4.0, kind::HAND, true));
}

#[test]
fn half_condition_halves_the_blow() {
    let mut app = app(Readiness::Drawn);
    equip_club(&mut app, Attrs::new().with(RecordId::new(ATTR_HEALTH), AttrValue::Int(50)));
    app.update();
    assert_eq!(force_kind(&app).0, 7.0);
    // A strength change reaches the next frame's blow: Strength 100 = str term 1.5.
    set_strength(&mut app, 100.0);
    app.update();
    assert_eq!(force_kind(&app).0, 10.5);
}

#[test]
fn switch_off_gives_no_blow() {
    let mut app = app(Readiness::Drawn);
    app.update();
    assert!(blow_of(&app, PLAYER_USER).is_some());
    let id = app.world().resource::<Tunables>().id_of(&t::BASH).expect("registered");
    app.world_mut().resource_mut::<Tunables>().write(id, false, SetBy::Console).expect("a bool");
    app.update();
    assert_eq!(blow_of(&app, PLAYER_USER), None);
}

#[test]
fn rules_follow_the_tunables_and_the_gmst() {
    let mut app = app(Readiness::Drawn);
    app.update();
    let rules = app.world().resource::<InteractionBashRules>().0.clone();
    assert_eq!(rules.bare_kind, Some(kind::HAND));
    assert_eq!(rules.kind_factor[&kind::BLADE], 0.5);
    assert_eq!(rules.wear_per_force, 0.1, "fWeaponDamageMult (vanilla: the fixture has no GMSTs)");
    let id = app.world().resource::<Tunables>().id_of(&t::BASH_BLADE).expect("registered");
    app.world_mut().resource_mut::<Tunables>().write(id, 0.75, SetBy::Console).expect("a float");
    app.update();
    assert_eq!(app.world().resource::<InteractionBashRules>().0.kind_factor[&kind::BLADE], 0.75);
}
