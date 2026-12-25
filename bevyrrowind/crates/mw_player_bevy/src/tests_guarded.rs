//! Real guarded swings, headless, with the shipped rows: a foe's on the player who holds the guard, the player's on a foe whose
//! own tactics raise it. Heard and seen as a guard, never as a wound, and no enemy bar lights; and what is asked for is the same
//! in both views.

use bevy_app::{App, Last};
use bevy_ecs::prelude::*;
use bevy_enhanced_input::prelude::{ActionMock, MockSpan, TriggerState};
use sf_action::ActionClass;
use sf_action_bevy::{ActionCharacter, PlayerAction};
use sf_audio_bevy::PlaySound;
use sf_camera::ViewChoice;
use sf_combat::{GuardResult, npc::Tactics};
use sf_combat_bevy::npc::{NpcEngage, NpcTuning, TacticsBook};
use sf_combat_bevy::{EnemyBars, HitLanded, Taken};
use sf_console_bevy::sf_tunables_bevy::Value;
use sf_fx::{FxPlace, FxRequest};

use crate::combat::PlayerCombat;
use crate::tests::{action, mock};
use crate::tests_hit_fx::{carries, fight, set};
use crate::tests_npc::{Log, frames, strike};

const VIEWS: [ViewChoice; 2] = [ViewChoice::ThirdPerson, ViewChoice::FirstPerson];

/// The sounds with whom they are on, the effects with their place, and each frame's lit part of an enemy bar.
#[derive(Resource, Default)]
struct Told {
    sounds: Vec<String>,
    effects: Vec<(String, FxPlace)>,
    lit: Vec<Taken>,
}

/// The fight in `view`: the player with its sword out, and a foe who strikes light1, or with `guards` only guards every swing it reads.
fn stage(view: ViewChoice, guards: bool) -> (App, Entity, Entity) {
    let (mut app, player, npc) = fight();
    app.init_resource::<Told>().add_systems(Last, |mut s: MessageReader<PlaySound>, mut f: MessageReader<FxRequest>, bars: Res<EnemyBars>, mut told: ResMut<Told>| {
        told.sounds.extend(s.read().map(|p| p.cue.as_str().to_owned()));
        told.effects.extend(f.read().filter_map(|r| match r {
            FxRequest::Play(p) => Some((p.effect.as_str().to_owned(), p.at)),
            FxRequest::Stop(_) | FxRequest::Amount(..) => None,
        }));
        told.lit.extend(bars.target.and_then(|t| t.taken));
    });
    for mut cam in app.world_mut().query::<&mut sf_camera_bevy::PlayerCamera>().iter_mut(app.world_mut()) {
        cam.settings.view = view;
    }
    let sheet = app.world().resource::<PlayerCombat>().sheet.clone().unwrap();
    // One who guards has no blow for this distance: its own swing would keep the guard down.
    let (share, band) = if guards { ("(1.0, 1.0)", "(0.0, 0.1)") } else { ("(0.0, 0.0)", "(0.9, 1.3)") };
    let tactics = format!(
        r#"(sheet: "sword_1h", skill: 1.0, react: (guard: {share}, dodge: (0.0, 0.0), parry: (0.0, 0.0), counter: (0.0, 0.0)),
            geometry: (travel_m: 0.0, sweep_m: 1.0, arc_deg: 90.0), rows: [(move: "light1", token: Some(Melee), band: Some({band}), cooldown_s: 1.0)])"#
    );
    app.world_mut().resource_mut::<TacticsBook>().insert(&sheet, Tactics::from_ron(&tactics).unwrap());
    app.world_mut().resource_mut::<NpcTuning>().strafe = 0.0;
    carries(&mut app, npc, &["zorp_blade"]);
    frames(&mut app, 3);
    *app.world_mut().resource_mut::<Told>() = Told::default();
    (app, player, npc)
}

fn engage(app: &mut App, npc: Entity, player: Entity) {
    let me = app.world().get::<ActionCharacter>(player).unwrap().id;
    app.world_mut().entity_mut(npc).insert(NpcEngage { target: Some(me) });
}

/// The first blow on `on`, played out until its sounds are asked for.
fn first_on(app: &mut App, on: Entity) -> HitLanded {
    for _ in 0..360 {
        frames(app, 1);
        let hit = app.world().resource::<Log>().hits.iter().map(|h| h.1).find(|h| h.defender == on);
        if let Some(hit) = hit {
            frames(app, 3);
            return hit;
        }
    }
    panic!("nobody struck {on}: {:?}", app.world().resource::<Log>().starts);
}

fn guard_alone(told: &Told, hit: &HitLanded, sounds: &[&str], what: &str) {
    let guards: Vec<&str> = told.sounds.iter().map(String::as_str).filter(|s| !s.starts_with("blow_swing")).collect();
    assert_eq!(guards, sounds, "{what}: the guard's sound, no wound");
    assert_eq!(told.effects, [("hit_metal".to_owned(), FxPlace::World(hit.point))], "{what}: the guard's burst");
    assert!(told.lit.is_empty(), "{what}: no bar is lit: {:?}", told.lit);
}

/// A foe's real swing at the player who truly holds the guard.
#[test]
fn a_foes_swing_on_the_players_guard_tells_a_guard() {
    for view in VIEWS {
        let (mut app, player, npc) = stage(view, false);
        crate::tests_weapon_class::hold(&mut app, player, "zorp_blade");
        let guard = action(&mut app, PlayerAction::Button(ActionClass::Guard));
        mock(&mut app, guard, true);
        frames(&mut app, 5);
        let raised = app.world().resource::<PlayerCombat>().sheet.as_ref().unwrap().rule_key("guard");
        assert_eq!(app.world().get::<ActionCharacter>(player).unwrap().state.mov, raised, "the guard is up");
        engage(&mut app, npc, player);
        let hit = first_on(&mut app, player);
        assert_eq!((hit.attacker, hit.guard), (npc, GuardResult::Held));
        let told = app.world_mut().remove_resource::<Told>().unwrap();
        guard_alone(&told, &hit, &["blow_guard_metal", "blow_guard_ring"], &format!("{view:?}"));
    }
}

/// The player's real swing on a foe whose own tactics raise its guard; what came through it moves the bar and lights nothing.
#[test]
fn the_players_swing_on_a_foes_guard_tells_a_guard() {
    for view in VIEWS {
        let (mut app, player, npc) = stage(view, true);
        engage(&mut app, npc, player);
        let light = action(&mut app, PlayerAction::Button(ActionClass::Light));
        mock(&mut app, light, true);
        frames(&mut app, 2);
        app.world_mut().entity_mut(light).insert(ActionMock::new(TriggerState::None, false, MockSpan::Manual));
        let hit = first_on(&mut app, npc);
        assert_eq!((hit.attacker, hit.guard), (player, GuardResult::Held), "{view:?}");
        let bar = app.world().resource::<EnemyBars>().target.expect("the foe's bar is up");
        assert!(bar.entity == npc && bar.health < 1.0 && bar.trail > bar.health, "{bar:?}");
        let told = app.world_mut().remove_resource::<Told>().unwrap();
        guard_alone(&told, &hit, &["blow_guard_metal", "blow_guard_ring"], &format!("{view:?}"));
    }
}

/// The same swing in third and in first person asks for the same burst, at the contact.
#[test]
fn a_burst_is_asked_for_alike_in_both_views() {
    let asked = VIEWS.map(|view| {
        let (mut app, _, npc) = stage(view, false);
        let hit = strike(&mut app, npc, 1, 6)[0].1;
        let told = app.world_mut().remove_resource::<Told>().unwrap();
        let on_them = |p: &FxPlace| matches!(p, FxPlace::World(at) if *at == hit.point);
        assert!(told.effects.len() == 1 && on_them(&told.effects[0].1), "{view:?}: {:?}", told.effects);
        told.effects[0].0.clone()
    });
    assert_eq!(asked, ["hit_flesh"; 2]);
}

/// A real blow lights the foe's bar by what it took, once; a swing at nobody near enough lights nothing; its tunables reach it.
#[test]
fn a_real_blow_lights_the_foes_bar_and_a_miss_does_not() {
    for (view, on) in [(VIEWS[0], true), (VIEWS[1], true), (VIEWS[1], false)] {
        let (mut app, _, npc) = stage(view, false);
        set(&mut app, "combat.hud.taken.enabled", Value::Bool(on));
        set(&mut app, "combat.hud.taken.hold_s", Value::Float(0.2));
        set(&mut app, "combat.hud.taken.fade_s", Value::Float(0.0));
        frames(&mut app, 2);
        let hit = strike(&mut app, npc, 1, 6)[0].1;
        let pool = app.world().get::<sf_combat_bevy::Combatant>(npc).unwrap().fighter.vitals.health;
        let lit = std::mem::take(&mut app.world_mut().resource_mut::<Told>().lit);
        assert_eq!(lit.len(), if on { 13 } else { 0 }, "{view:?} {on}: 0.2 s from the blow's own tick");
        for t in lit {
            assert!((t.from - 1.0).abs() < 1e-5 && ((t.from - t.to) * pool.max - hit.damage.total()).abs() < 1e-3, "{t:?} of {hit:?}");
        }
        let far = app.world().get::<sf_action_bevy::ActionBody>(npc).unwrap().loco.position.offset(bevy_math::Vec3::Z * 2.0);
        app.world_mut().get_mut::<sf_action_bevy::ActionBody>(npc).unwrap().loco.position = far;
        let before = app.world().resource::<Log>().hits.len();
        strike(&mut app, npc, usize::MAX, 1);
        assert_eq!((app.world().resource::<Log>().hits.len(), app.world().resource::<Told>().lit.len()), (before, 0), "a miss");
    }
}
