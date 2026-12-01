#![allow(clippy::float_cmp)] // exact by design: the fighter's vitals are its sheet's
//! C17a2 (combat-adapter.md "NPC fighters (C17a)"): a walker near the player's drawn sword becomes a fighter on its
//! own entity (its sheet's health, not hostile), is struck, reacts and dies through the walkers' `Kill` (a corpse that
//! keeps `ActionDriven`, no new mover); one left alone past `demote_s` sheds its action components so the walkers
//! rebuild it. Headless, no clips: synthetic slot lengths and the straight blade track of the sparring tests.

use std::sync::Arc;

use mw_game_core::player::{HOST_KEY, PlayerCharacter};
use mw_walkers_bevy::physics::{Dead, kills};
use mw_walkers_bevy::walkers::ActionDriven;
use sf_action_bevy::ActionTick;
use sf_character::OutfitKey;
use sf_character_bevy::{Character, CharacterBody, OutfitCacheKey, SmoothBodies};
use sf_combat_bevy::{CombatSystems, Combatant, CombatantDied, HitLanded};
use sf_controller_bevy::Mover;
use sf_records::RecordId;
use sf_stats_bevy::Stats;
use sf_stats_bevy::sf_stats::{ActorKey, StatOwner};

use super::*;
use crate::combat::PlayerCombat;
use crate::npc_fighters::{NPC_FIGHTER_IDS, NpcFighter};
use crate::tests::{action, app_setup, hold_key, mock};
use crate::vitals::CombatSheet;
use crate::vitals::testing::{HEALTH, add_stats, pool_of, sheet};

/// The walker's sheet: health, magicka, fatigue (three light hits of `DEFAULT_ATTACK` 10 kill it).
const NPC_POOLS: [f32; 3] = [25.0, 0.0, 100.0];

/// Hits and deaths, per fixed tick.
#[derive(Resource, Default)]
struct Log {
    hits: Vec<(u32, HitLanded)>,
    died: Vec<Entity>,
    /// (tick, mover, move) for every move start.
    starts: Vec<(u32, Entity, RuleKey)>,
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn record(
    tick: Res<ActionTick>,
    mut hits: MessageReader<HitLanded>,
    mut died: MessageReader<CombatantDied>,
    chars: Query<(Entity, &ActionCharacter)>,
    mut log: ResMut<Log>,
) {
    log.starts.extend(chars.iter().filter(|(_, c)| c.output.started).map(|(e, c)| (tick.0.0, e, c.state.mov)));
    log.hits.extend(hits.read().map(|h| (tick.0.0, *h)));
    log.died.extend(died.read().map(|d| d.who));
}

/// The armed player with stats, the game's rules and the slash track, plus the walkers' `kills`.
fn armed() -> (App, Entity) {
    let sheet_def = sf_combat::load(mw_combat::SWORD_1H, &tests_combat::slot_len).expect("sheet compiles");
    let (mut app, player) = app_setup(60, &mw_controls_bevy::keymap(), |app| {
        add_stats(app);
        combat::add(app, Some(sheet_def.clone()), &PlayerClips::default());
        app.init_resource::<Log>()
            .add_systems(FixedUpdate, record.after(CombatSystems::Apply))
            .add_systems(Update, kills);
    });
    app.insert_resource(rules(&[], Some(&sheet_def)));
    tests_sparring::slash_tracks(&mut app);
    let stats = sheet(&app, StatOwner::Player(HOST_KEY), [35.0, 50.0, 200.0]);
    app.world_mut().spawn((PlayerCharacter { key: HOST_KEY }, stats));
    app.world_mut().entity_mut(player).insert(PlayerBody);
    frames(&mut app, 30);
    (app, player)
}

fn frames(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

/// F, tapped: draws or sheathes (instant clips).
fn tap_f(app: &mut App) {
    hold_key(app, KeyCode::KeyF, true);
    frames(app, 2);
    hold_key(app, KeyCode::KeyF, false);
    frames(app, 2);
}

/// A wandering `NPC_` walker `dist` m ahead of the player (+Z), facing it: a dressed root with a mover and its sheet.
fn walker(app: &mut App, player: Entity, dist: f32) -> Entity {
    let feet = app.world().get::<ActionBody>(player).unwrap().loco.position.offset(Vec3::new(0.0, 0.0, dist));
    let cell = app.world_mut().spawn(Transform::IDENTITY).id();
    let body = app.world_mut().spawn(Transform::IDENTITY).id();
    let key = OutfitCacheKey { skeleton: "human".into(), outfit: OutfitKey(0), lod: 0, shape: 0, bodies: SmoothBodies::default(), roles: false };
    let character = CharacterBody { body, skeleton: "human".into(), key, outfit: Arc::default(), meshes: Vec::new(), cloth_joints: Vec::new() };
    let mover = Mover::new(feet, std::f32::consts::PI, feel::mover_params(), WorldPos::ORIGIN);
    let root = app
        .world_mut()
        .spawn((Character::record(mw_actors::NPC_KIND, RecordId::new("fargoth")), character, mover, Transform::IDENTITY, ChildOf(cell)))
        .id();
    let stats = sheet(app, StatOwner::Actor(ActorKey(u128::from(root.to_bits()))), NPC_POOLS);
    app.world_mut().entity_mut(root).insert(stats);
    root
}

fn health(app: &App, e: Entity) -> f32 {
    app.world().get::<Combatant>(e).unwrap().fighter.vitals.health.cur
}

/// Light presses (one every second) until `n` hits landed on `target` (at most `max_s` s): the landed hits.
fn strike(app: &mut App, target: Entity, n: usize, max_s: usize) -> Vec<(u32, HitLanded)> {
    let attack = action(app, PlayerAction::Button(ActionClass::Light));
    let on = |app: &App| app.world().resource::<Log>().hits.iter().filter(|(_, h)| h.defender == target).count();
    for _ in 0..max_s {
        mock(app, attack, true);
        frames(app, 2);
        app.world_mut().entity_mut(attack).insert(ActionMock::new(TriggerState::None, false, MockSpan::Manual));
        frames(app, 58);
        if on(app) >= n {
            break;
        }
    }
    app.world().resource::<Log>().hits.iter().filter(|(_, h)| h.defender == target).copied().collect()
}

#[test]
fn a_walker_near_a_drawn_sword_becomes_a_fighter_reacts_and_dies() {
    let (mut app, player) = armed();
    let npc = walker(&mut app, player, 1.2);
    frames(&mut app, 10);
    assert!(app.world().get::<NpcFighter>(npc).is_none(), "sheathed: still a walker");
    assert!(app.world().get::<Mover>(npc).is_some());
    tap_f(&mut app);
    frames(&mut app, 5);
    // Promoted in place: the same entity, its own sheet's health, not hostile, an id above the dummies'.
    let w = app.world();
    assert!(w.get::<NpcFighter>(npc).is_some() && w.get::<ActionDriven>(npc).is_some(), "promoted");
    assert!(w.get::<Mover>(npc).is_none() && w.get::<ActionBody>(npc).is_some(), "the mover became an action body");
    let fighter = &w.get::<Combatant>(npc).unwrap().fighter;
    assert_eq!((fighter.vitals.health.cur, fighter.vitals.health.max), (25.0, 25.0), "its sheet's health");
    assert!(!fighter.hostile);
    assert!(fighter.id.0 >= NPC_FIGHTER_IDS, "{:?}", fighter.id);
    assert_eq!(w.get::<CombatSheet>(npc).map(|l| l.owner), w.get::<Stats>(npc).map(|s| s.owner), "linked to its own sheet");

    // Struck: the sheet's health drops by the rules' amount and a reaction plays.
    let hits = strike(&mut app, npc, 1, 6);
    let (t, hit) = *hits.first().expect("a light hit on the fighter");
    assert_eq!((hit.attacker, hit.defender), (player, npc));
    assert_eq!(pool_of(&app, npc, HEALTH).0, 25.0 - mw_combat::DEFAULT_ATTACK);
    assert_eq!(health(&app, npc), 25.0 - mw_combat::DEFAULT_ATTACK, "combat reads it back");
    let sheet = app.world().resource::<PlayerCombat>().sheet.clone().unwrap();
    let reaction = sheet.reactions.lookup(hit.tier, hit.side).expect("a reaction");
    let starts = &app.world().resource::<Log>().starts;
    assert!(starts.contains(&(t + 1, npc, reaction)), "the reaction on the next tick: {starts:?}");

    // Dies on the third hit: `CombatantDied` names it, the walkers kill it, a corpse keeps `ActionDriven`.
    let hits = strike(&mut app, npc, 3, 10);
    assert_eq!(hits.len(), 3, "{hits:?}");
    frames(&mut app, 5);
    assert_eq!(app.world().resource::<Log>().died, [npc]);
    let w = app.world();
    assert!(w.get::<Dead>(npc).is_some(), "the walkers' Kill landed");
    assert!(w.get::<ActionDriven>(npc).is_some(), "the corpse keeps ActionDriven");
    assert!(w.get::<Mover>(npc).is_none(), "no walker rebuilt");
    assert!(w.get::<ActionBody>(npc).is_none() && w.get::<Combatant>(npc).is_none() && w.get::<NpcFighter>(npc).is_none());
}

/// BG-168: a physics layer that takes the fighter's death (Delirium: the dying window, the fall, the frozen corpse) is
/// asked once, `placed`, for a `Death`; the corpse is marked `Dead` and stripped as before, but no walkers' `Kill` follows
/// (it would ask the layer a second time and lay the limp ragdoll over the layer's fall).
#[test]
fn a_fighter_death_taken_by_the_layer_leaves_no_limp_ragdoll() {
    use mw_walkers_bevy::physics::{PhysicsTakeover, RagdollTakeover, TakeoverKind};
    use std::sync::Mutex;
    type Asks = Arc<Mutex<Vec<(Entity, TakeoverKind, bool)>>>;
    let (mut app, player) = armed();
    let asked: Asks = Arc::default();
    let log = asked.clone();
    app.insert_resource(RagdollTakeover(Arc::new(move |t: &PhysicsTakeover, _: &mut Commands| {
        log.lock().unwrap().push((t.root, t.kind, t.placed));
        true
    })));
    let npc = walker(&mut app, player, 1.2);
    tap_f(&mut app);
    frames(&mut app, 5);
    assert!(app.world().get::<NpcFighter>(npc).is_some(), "promoted");
    let hits = strike(&mut app, npc, 3, 10);
    assert_eq!(hits.len(), 3, "{hits:?}");
    frames(&mut app, 5);
    assert_eq!(app.world().resource::<Log>().died, [npc]);
    let asks: Vec<_> = asked.lock().unwrap().iter().filter(|a| a.0 == npc).copied().collect();
    assert_eq!(asks, [(npc, TakeoverKind::Death, true)], "asked once, placed, for the death: no Kill after it");
    let w = app.world();
    assert!(w.get::<Dead>(npc).is_some(), "marked dead");
    assert!(w.get::<ActionDriven>(npc).is_some() && w.get::<Mover>(npc).is_none(), "a corpse, no walker rebuilt");
    assert!(w.get::<ActionBody>(npc).is_none() && w.get::<Combatant>(npc).is_none() && w.get::<NpcFighter>(npc).is_none());
}

#[test]
fn a_fighter_left_alone_past_demote_s_is_a_walker_again() {
    let (mut app, player) = armed();
    let npc = walker(&mut app, player, 4.0);
    tap_f(&mut app);
    frames(&mut app, 5);
    assert!(app.world().get::<NpcFighter>(npc).is_some(), "promoted at 4 m");
    tap_f(&mut app);
    // Sheathed: 5 s (`mw.combat.npc.demote_s`) alone, then it sheds the action components.
    frames(&mut app, 60 * 4);
    assert!(app.world().get::<NpcFighter>(npc).is_some(), "still a fighter after 4 s");
    frames(&mut app, 60 * 2);
    let w = app.world();
    assert!(w.get::<NpcFighter>(npc).is_none() && w.get::<ActionBody>(npc).is_none() && w.get::<Combatant>(npc).is_none(), "demoted");
    // What `walkers::attach` rebuilds a walker from: a dressed record without a mover nor `ActionDriven`.
    assert!(w.get::<ActionDriven>(npc).is_none() && w.get::<Mover>(npc).is_none() && w.get::<Character>(npc).is_some());
    assert!(w.get::<Dead>(npc).is_none());
}

/// CB-17a's knockdown: the sparring level's armed knockdown blow (I) primes NPC fighters too: the player's next light
/// hit on the townsperson lands as a knockdown through its outfit's poise, the down move starts on the next tick,
/// the blow disarms, and once the down clip has played it gets up a living fighter.
#[test]
fn the_armed_knockdown_blow_knocks_an_npc_fighter_down_and_it_gets_up() {
    use crate::dummy::{KnockdownBlow, KnockdownPrimed};
    use crate::takeover::Downed;
    let (mut app, player) = armed();
    dummy::systems::<tests::Statics>(&mut app);
    let npc = walker(&mut app, player, 1.2);
    tap_f(&mut app);
    frames(&mut app, 5);
    assert!(app.world().get::<NpcFighter>(npc).is_some(), "promoted");
    app.world_mut().resource_mut::<KnockdownBlow>().armed = true;
    let hits = strike(&mut app, npc, 1, 6);
    let (t, hit) = *hits.first().expect("a hit on the fighter");
    assert_eq!((hit.defender, hit.tier), (npc, sf_combat::Tier::Knockdown));
    let sheet = app.world().resource::<PlayerCombat>().sheet.clone().unwrap();
    let down = sheet.reactions.lookup(sf_combat::Tier::Knockdown, hit.side).expect("a knockdown entry");
    assert!(app.world().resource::<Log>().starts.contains(&(t + 1, npc, down)), "down on the next tick");
    assert_eq!(*app.world().resource::<KnockdownBlow>(), KnockdownBlow { armed: false, landed: 1 });
    // The down clip (the harness's 0.5 s) has played and the get-up with it: standing, alive, still a fighter.
    frames(&mut app, 120);
    let w = app.world();
    assert!(w.get::<Downed>(npc).is_none(), "got up");
    assert!(w.get::<KnockdownPrimed>(npc).is_none(), "unprimed");
    assert!(w.get::<NpcFighter>(npc).is_some() && !w.get::<Combatant>(npc).unwrap().fighter.dead());
    assert!(w.resource::<Log>().died.is_empty());
}
