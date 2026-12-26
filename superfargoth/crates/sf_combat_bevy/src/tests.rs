//! Headless app test (combat.md build plan C1b): the three-hit light chain on a standing dummy
//! through the whole shell (gate, chooser, mover, combat step) lands four hits, nothing goes NaN,
//! and the dummy stays on the floor.

use std::time::Duration;

use bevy_app::{App, FixedUpdate};
use bevy_math::Vec3;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::Transform;
use sf_action::{
    ActionClass, ActionState, BASE_RULES, CharacterId, CharacterParams, Command, Origin, RuleKey, RuleSetBuilder, SlotInfo, SlotKey, SlotTable,
};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionRules, ActionSystems, ActionTick, SfActionPlugin};
use sf_anim::{SocketTrack, Trs};
use sf_combat::{CompiledSheet, Defense, Fighter, HurtShape, Offense, Pool, Tier, Vitals};
use sf_controller::{GroundHit, GroundProbe, HeightSurface, Locomotion, MoverParams, ProbeQuery, TerrainProbe};
use sf_coords::WorldPos;

use crate::*;

/// Three light attacks and their reactions on synthetic slots (move time, s).
pub(crate) const SHEET: &str = r#"(
    id: "app_sword",
    rig: "test",
    defaults: (turn: 360.0, hit_stop: (ease: 0.10), blend_in: 0.10),
    weapon: (socket: "weapon", segment: ((0.0, 0.0, 0.0), (0.0, 0.0, 1.0)), radius: 0.05),
    moves: {
        "light1": (
            category: Attack, classes: [Light], from: [Any], rank: 10,
            slots: ["attack.app.light1"],
            windows: [Accept([Light], 0.10, End), Cancel([Light], 0.45, End), Cancel([Move], 0.80, End), NoTurn(0.15, 0.32)],
            hits: [(window: (0.18, 0.32), mv: 1.0, stamina: 12.0, kind: "slash", tier: Small, stop: 0.05)],
            next: { Light: "light2" },
        ),
        "light2": (
            category: Attack, classes: [Light],
            slots: ["attack.app.light2"],
            windows: [Accept([Light], 0.05, End), Cancel([Light], 0.45, End), Cancel([Move], 0.75, End)],
            hits: [(window: (0.20, 0.34), mv: 1.0, stamina: 12.0, kind: "slash", tier: Small, stop: 0.05)],
            next: { Light: "light3" },
        ),
        "light3": (
            category: Attack, classes: [Light],
            slots: ["attack.app.light3"],
            windows: [Accept([Light], 0.10, End), Cancel([Light], 0.65, End), Cancel([Move], 0.85, End)],
            hits: [
                (window: (0.18, 0.30), mv: 0.8, stamina: 10.0, kind: "slash", tier: Small, stop: 0.05),
                (window: (0.40, 0.52), mv: 1.2, stamina: 10.0, kind: "slash", tier: Medium),
            ],
            next: { Light: "light1" },
        ),
        "roll": (
            category: Dodge, classes: [Dodge], from: [Any], rank: 10,
            slots: ["dodge.app.roll"], rate: 1.25, root_scale: 0.75, square_up: Stick,
            cost: 12.0, iframes: [(0.02, 0.40, All)],
            windows: [Cancel([Move], 0.70, End), NoTurn(0.0, End)],
        ),
    },
    reactions: { (Small, Front): (slot: "react.app.small.front"), (Medium, Front): (slot: "react.app.medium.front") },
    costs: (jump: 10.0, sprint_per_s: 11.0),
)"#;

const CLIPS: &[(&str, f32)] = &[
    ("attack.app.light1", 1.0),
    ("attack.app.light2", 0.9),
    ("attack.app.light3", 1.0),
    ("react.app.small.front", 0.4),
    ("react.app.medium.front", 0.6),
    ("dodge.app.roll", 1.0),
    ("react.app.down", 1.0),
    ("react.app.up", 1.2),
    ("shoot.app.draw", 1.0),
    ("shoot.app.hold", 1.0),
    ("shoot.app.loose", 1.0),
];

/// The roll's root track: 3 m straight ahead over its clip, easing in and out (a roll ends at rest).
struct Line;

impl sf_action::RootPath for Line {
    fn duration(&self) -> f32 {
        1.0
    }

    fn root_at(&self, t: f32) -> sf_anim::RootPose {
        sf_anim::RootPose::new(Vec3::new(0.0, 0.0, 3.0 * smoothstep(t)), 0.0)
    }
}

fn clip_len(slot: &str) -> Option<f32> {
    CLIPS.iter().find(|(s, _)| *s == slot).map(|&(_, l)| l)
}

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn ramp(t: f32, a: f32, b: f32, from: f32, to: f32) -> f32 {
    from + (to - from) * ((t - a) / (b - a)).clamp(0.0, 1.0)
}

/// Straight-line slashes across x = 0 at chest height, the blade pointing forward (+Z).
fn sockets() -> SocketTracks {
    let mut t = SocketTracks::default();
    let mut add = |slot: &str, f: &dyn Fn(f32) -> f32| {
        let track = SocketTrack::from_fn(clip_len(slot).unwrap(), 60.0, |s| Trs { translation: Vec3::new(f(s), 1.2, 0.3), ..Trs::IDENTITY });
        t.insert(SlotKey::of(slot), track);
    };
    add("attack.app.light1", &|s| ramp(s, 0.18, 0.32, -1.0, 1.0));
    add("attack.app.light2", &|s| ramp(s, 0.20, 0.34, 1.0, -1.0));
    add("attack.app.light3", &|s| if s < 0.35 { ramp(s, 0.18, 0.30, -1.0, 1.0) } else { ramp(s, 0.40, 0.52, 1.0, -1.0) });
    t
}

/// Flat ground at y = 0.
pub(crate) struct Plane;

impl HeightSurface for Plane {
    fn height(&self, _p: WorldPos) -> Option<f32> {
        Some(0.0)
    }
    fn normal(&self, _p: WorldPos) -> Option<Vec3> {
        Some(Vec3::Y)
    }
    fn raycast(&self, origin: WorldPos, dir: Vec3, max: f32) -> Option<(f32, Vec3)> {
        let t = -WorldPos::ORIGIN.delta_f32(origin).y / dir.y;
        (dir.y.abs() > 1e-6 && (0.0..=max).contains(&t)).then_some((t, Vec3::Y))
    }
}

#[derive(Resource)]
pub(crate) struct Flat(TerrainProbe<Plane>);

impl GroundProbe for Flat {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        self.0.probe(queries, out);
    }
}

pub(crate) const ATTACKER: CharacterId = CharacterId(1);
pub(crate) const DUMMY: CharacterId = CharacterId(2);

/// Hits seen through the [`HitLanded`] message.
#[derive(Resource, Default)]
pub(crate) struct Log(pub(crate) Vec<HitLanded>);

/// The attacker mashes Light until `light3` plays, then idles (NPC fighters write their own).
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn script(tick: Res<ActionTick>, sheet: Res<Sheet>, mut chars: Query<&mut ActionCharacter, Without<npc::NpcEngage>>, mut seen: Local<bool>) {
    for mut c in &mut chars {
        let mut cmd = Command::empty(tick.0);
        if c.id == ATTACKER {
            *seen |= c.state.mov == sheet.0.rule_key("light3");
            if !*seen {
                cmd.buttons.pressed.insert(ActionClass::Light);
                cmd.buttons.held.insert(ActionClass::Light);
            }
        }
        c.command = cmd;
    }
}

fn log(mut hits: MessageReader<HitLanded>, mut out: ResMut<Log>) {
    out.0.extend(hits.read().copied());
}

#[derive(Resource)]
pub(crate) struct Sheet(pub(crate) CompiledSheet);

pub(crate) fn app() -> App {
    app_with(SHEET)
}

/// The harness with this sheet.
pub(crate) fn app_with(sheet: &str) -> App {
    let sheet = sf_combat::load(sheet, &clip_len).expect("sheet loads");
    let mut rules = RuleSetBuilder::new();
    rules.add_ron(&Origin::Framework, &BASE_RULES);
    sheet.add_rules(&mut rules, &Origin::Mod("test".into()));
    let base = SlotTable::new()
        .with("loco.move", SlotInfo::looping())
        .with("air.fall", SlotInfo::looping())
        .with("air.jump", SlotInfo::once(0.3))
        .with("air.land.normal", SlotInfo::once(0.25))
        .with("air.land.hard", SlotInfo::once(0.5));
    let slots = sheet.fill(base).with_root("dodge.app.roll", std::sync::Arc::new(Line));
    let mut data = CombatData { sockets: sockets(), ..CombatData::default() };
    data.movesets.insert(sheet.clone());
    let mut app = App::new();
    app.add_plugins((TimePlugin, SfActionPlugin::<Flat>::default(), SfCombatPlugin::<StandardCombat>::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Flat(TerrainProbe(Plane)))
        .insert_resource(ActionRules { rules: rules.build().expect("rules build"), slots: Box::new(slots) })
        .insert_resource(data)
        .insert_resource(Sheet(sheet))
        .init_resource::<StandardCombat>()
        .init_resource::<Log>()
        .add_systems(FixedUpdate, script.in_set(ActionSystems::Command))
        .add_systems(FixedUpdate, log.in_set(CombatSystems::Apply));
    app
}

pub(crate) fn spawn(app: &mut App, id: CharacterId, at: Vec3, yaw: f32) -> Entity {
    let key = app.world().resource::<Sheet>().0.key;
    let weapon = app.world().resource::<Sheet>().0.weapon;
    let mut state = ActionState::new(RuleKey::of("loco"));
    state.mode.moveset = Some(key);
    let params = MoverParams::default();
    let character = ActionCharacter::new(id, state, CharacterParams { height: params.height, radius: params.radius, ..CharacterParams::default() });
    let feet = WorldPos::ORIGIN.offset(at);
    let body = ActionBody::new(Locomotion::new(feet, yaw), params, WorldPos::ORIGIN);
    let fighter = Fighter {
        id,
        moveset: key,
        vitals: Vitals { health: Pool::full(100.0), stamina: Pool::full(100.0), poise: None },
        weapon,
        hurt: HurtShape::from_capsule(params.radius, params.height),
        offense: Offense { attack: 10.0 },
        defense: Defense { absorb: 0.0, guard_absorb: 0.0, guard_stability: 0.0 },
        hostile: true,
        min_tier: Tier::Small,
        poise: sf_combat::PoiseSpec::default(),
    };
    app.world_mut().spawn((character, body, Transform::default(), Combatant::new(fighter))).id()
}

#[test]
fn the_three_hit_chain_on_a_dummy_lands_four_hits_and_the_dummy_stays_on_the_floor() {
    let mut app = app();
    let attacker = spawn(&mut app, ATTACKER, Vec3::ZERO, 0.0);
    let dummy = spawn(&mut app, DUMMY, Vec3::new(0.0, 0.0, 1.0), std::f32::consts::PI);
    for _ in 0..240 {
        app.update();
        for e in [attacker, dummy] {
            let body = app.world().get::<ActionBody>(e).unwrap();
            let p = WorldPos::ORIGIN.delta_f32(body.loco.position);
            assert!(p.is_finite() && body.loco.motion.yaw.is_finite(), "NaN on {e:?}");
        }
    }
    let hits = &app.world().resource::<Log>().0;
    assert_eq!(hits.len(), 4, "{hits:?}");
    assert!(hits.iter().all(|h| h.attacker == attacker && h.defender == dummy));
    assert_eq!(hits.iter().map(|h| h.tier).collect::<Vec<_>>(), [Tier::Small, Tier::Small, Tier::Small, Tier::Medium]);
    let body = app.world().get::<ActionBody>(dummy).unwrap();
    let feet = WorldPos::ORIGIN.delta_f32(body.loco.position);
    assert!(feet.y.abs() < 0.05 && body.loco.grounded.is_some(), "dummy off the floor at {feet}");
    let c = app.world().get::<Combatant>(dummy).unwrap();
    assert!(c.fighter.vitals.health.cur < 100.0 && c.fighter.vitals.health.cur > 0.0);
    // Stamina was spent on the attacker and comes back.
    let a = app.world().get::<Combatant>(attacker).unwrap();
    assert!(a.fighter.vitals.stamina.cur > 0.0 && a.fighter.vitals.stamina.cur <= 100.0);
}

#[test]
fn a_killing_hit_names_its_credit_then_the_death_names_the_killer_on_the_same_tick() {
    // C15: the events other systems read, as entities, in order.
    #[derive(Resource, Default)]
    struct Deaths(Vec<(u32, CombatantDied)>, Vec<(u32, HitLanded)>);
    let mut app = app();
    app.init_resource::<Deaths>().add_systems(
        FixedUpdate,
        (|t: Res<ActionTick>, mut h: MessageReader<HitLanded>, mut d: MessageReader<CombatantDied>, mut n: ResMut<Deaths>| {
            let hits: Vec<_> = h.read().map(|h| (t.0.0, *h)).collect();
            n.1.extend(hits);
            let deaths: Vec<_> = d.read().map(|d| (t.0.0, *d)).collect();
            n.0.extend(deaths);
        })
        .in_set(CombatSystems::Apply),
    );
    let attacker = spawn(&mut app, ATTACKER, Vec3::ZERO, 0.0);
    let dummy = spawn(&mut app, DUMMY, Vec3::new(0.0, 0.0, 1.0), std::f32::consts::PI);
    app.world_mut().get_mut::<Combatant>(dummy).unwrap().fighter.vitals.health.cur = 1.0;
    for _ in 0..240 {
        app.update();
    }
    let Deaths(deaths, hits) = app.world().resource::<Deaths>();
    assert_eq!(hits.len(), 1, "no contact after death: {hits:?}");
    let (t, hit) = hits[0];
    assert_eq!((hit.attacker, hit.defender, hit.credit), (attacker, dummy, Some(attacker)));
    assert!(hit.damage.total() > 0.0);
    assert_eq!(deaths.as_slice(), [(t, CombatantDied { who: dummy, killer: Some(attacker) })]);
}

#[test]
fn a_withheld_class_is_refused_and_flashes() {
    #[derive(Resource, Default)]
    struct Flashes(usize);
    let mut app = app();
    app.init_resource::<Flashes>().add_systems(
        FixedUpdate,
        (|mut m: MessageReader<StaminaFlash>, mut n: ResMut<Flashes>| n.0 += m.read().count()).in_set(CombatSystems::Apply),
    );
    let attacker = spawn(&mut app, ATTACKER, Vec3::ZERO, 0.0);
    app.world_mut().get_mut::<Combatant>(attacker).unwrap().withheld.insert(ActionClass::Light);
    for _ in 0..30 {
        app.update();
    }
    let c = app.world().get::<ActionCharacter>(attacker).unwrap();
    assert_eq!(c.state.mov, RuleKey::of("loco"));
    assert!(app.world().resource::<Flashes>().0 > 0);
}

#[test]
fn a_roll_moves_the_body_by_its_scaled_root_track_on_the_floor() {
    let mut app = app();
    let roller = spawn(&mut app, CharacterId(3), Vec3::ZERO, 0.0);
    app.update();
    // The script writes empty commands for non-attackers; press Dodge once after it.
    app.add_systems(FixedUpdate, press_dodge.in_set(ActionSystems::Command).after(script));
    let mut max_progress = 0.0f32;
    for _ in 0..120 {
        app.update();
        let body = app.world().get::<ActionBody>(roller).unwrap();
        if let Some((_, p)) = body.warp_progress() {
            max_progress = max_progress.max(p);
        }
        let feet = WorldPos::ORIGIN.delta_f32(body.loco.position);
        assert!(feet.is_finite() && feet.y.abs() < 0.05, "roll left the floor: {feet}");
    }
    let body = app.world().get::<ActionBody>(roller).unwrap();
    let feet = WorldPos::ORIGIN.delta_f32(body.loco.position);
    // 3 m of clip x root_scale 0.75 = 2.25 m forward (+Z), sanity bounds only.
    assert!(feet.z > 1.5 && feet.z < 2.6 && feet.x.abs() < 0.1, "rolled to {feet}");
    assert!(max_progress > 0.5, "the clip progress reached the shell: {max_progress}");
    let c = app.world().get::<Combatant>(roller).unwrap();
    assert!(c.fighter.vitals.stamina.cur < 100.0 || c.fight.regen_open);
}

/// Character 3 presses Dodge once, on the first tick it runs.
fn press_dodge(mut chars: Query<&mut ActionCharacter>, mut done: Local<bool>) {
    for mut c in &mut chars {
        if c.id == CharacterId(3) && !*done {
            c.command.buttons.pressed.insert(ActionClass::Dodge);
            c.command.buttons.held.insert(ActionClass::Dodge);
            *done = true;
        }
    }
}

// --- Hit feel (C29) ------------------------------------------------------------------------

/// Hit feel cues and rumble requests seen.
#[derive(Resource, Default)]
struct FeelLog {
    cues: Vec<HitFeelCue>,
    rumbles: usize,
}

fn feel_log(mut cues: MessageReader<HitFeelCue>, mut rumble: MessageReader<bevy_input::gamepad::GamepadRumbleRequest>, mut out: ResMut<FeelLog>) {
    out.cues.extend(cues.read().copied());
    out.rumbles += rumble.read().count();
}

fn feel_app(enabled: bool) -> App {
    let mut app = app();
    app.insert_resource(HitFeelSettings { enabled })
        .init_resource::<FeelLog>()
        .add_systems(FixedUpdate, feel_log.in_set(CombatSystems::Apply).after(feel::hit_feel));
    app
}

/// The presentation half never feeds gameplay: the same scripted chain with hit feel on and off
/// gives identical fight state, vitals, bodies and combat events on every tick (the player camera
/// follows the attacker, so trauma and rumble paths run); cues only with it on.
#[test]
fn hit_feel_on_or_off_never_changes_the_fight() {
    let run = |enabled: bool| {
        let mut app = feel_app(enabled);
        let attacker = spawn(&mut app, ATTACKER, Vec3::ZERO, 0.0);
        let dummy = spawn(&mut app, DUMMY, Vec3::new(0.0, 0.0, 1.0), std::f32::consts::PI);
        app.world_mut().spawn(sf_camera_bevy::PlayerCamera::new(attacker));
        app.world_mut().spawn(bevy_input::gamepad::Gamepad::default());
        let mut trace = Vec::new();
        for _ in 0..240 {
            app.update();
            for e in [attacker, dummy] {
                let c = app.world().get::<Combatant>(e).unwrap();
                let body = app.world().get::<ActionBody>(e).unwrap();
                trace.push(format!("{:?} {:?} {:?} {}", c.fight, c.fighter.vitals, body.loco.position, body.loco.motion.yaw));
            }
            trace.push(format!("{:?}", app.world().resource::<CombatData>().events));
        }
        let log = app.world().resource::<FeelLog>();
        (trace, log.cues.len(), log.rumbles)
    };
    let (on, cues, rumbles) = run(true);
    let (off, none, no_rumble) = run(false);
    assert_eq!(on, off);
    assert_eq!((cues, rumbles), (4, 4), "one cue and one rumble per landed hit");
    assert_eq!((none, no_rumble), (0, 0));
}

/// Cue routing: the attacking player's camera takes the attacker trauma (+ the kick only in first
/// person), the struck player's the defender trauma; an NPC-vs-NPC hit touches no camera and
/// rumbles nothing; rumble needs a gamepad; the material comes from `HitMaterial` (the guard's
/// on a guarded hit).
#[test]
fn hit_feel_cues_route_to_the_player_camera_and_gamepad() {
    use sf_camera_bevy::PlayerCamera;
    use sf_combat::feel::{FLESH, MEDIUM};
    let mut app = feel_app(true);
    let w = app.world_mut();
    let (player, enemy, npc1, npc2) = (w.spawn_empty().id(), w.spawn_empty().id(), w.spawn_empty().id(), w.spawn_empty().id());
    let plate = TagId::of("plate");
    let shield = TagId::of("shield");
    w.entity_mut(enemy).insert(HitMaterial { body: vec![plate], guard: Some(shield) });
    let third = w.spawn(PlayerCamera::new(player)).id();
    let mut fp = PlayerCamera::new(player);
    fp.set_view(sf_camera::ViewChoice::FirstPerson);
    let first = w.spawn(fp).id();
    let hit = |attacker, defender, guard| HitLanded {
        attacker,
        defender,
        hit: 0,
        point: WorldPos::ORIGIN,
        kind: TagId::of("slash"),
        tier: Tier::Medium,
        side: Side::Front,
        guard,
        feel: MEDIUM,
        credit: Some(attacker),
        damage: Dealt::default(),
        buildup: Dealt::default(),
        push: 0.0,
        note: None,
        token: None,
        raw: 0.0,
        absorbed: 0.0,
    };
    let send = |app: &mut App, h: HitLanded| {
        app.world_mut().write_message(h);
        for _ in 0..3 {
            app.update();
        }
    };
    let feel = sf_combat::HitFeelTable::default().feel(MEDIUM, Tier::Medium, plate);
    let cam = |app: &App, e: Entity| {
        let c = app.world().get::<PlayerCamera>(e).unwrap();
        (c.trauma(), c.kick_deg())
    };
    for _ in 0..3 {
        app.update();
    }
    // NPC vs NPC: a cue, no camera, no rumble (and no gamepad yet).
    send(&mut app, hit(npc1, npc2, GuardResult::Unguarded));
    assert_eq!((cam(&app, third), cam(&app, first)), ((0.0, 0.0), (0.0, 0.0)));
    let log = app.world().resource::<FeelLog>();
    assert_eq!((log.cues.len(), log.cues[0].material, log.rumbles), (1, FLESH, 0));
    // The player strikes: attacker trauma on both of its cameras, the kick in first person only.
    send(&mut app, hit(player, enemy, GuardResult::Unguarded));
    assert_eq!(cam(&app, third), (feel.trauma_attacker, 0.0));
    assert_eq!(cam(&app, first), (feel.trauma_attacker, feel.kick_deg));
    let log = app.world().resource::<FeelLog>();
    assert_eq!((log.cues[1].material, log.cues[1].feel, log.rumbles), (plate, feel, 0), "no gamepad, no rumble");
    // The player is struck through a raised shield, with a gamepad connected.
    app.world_mut().spawn(bevy_input::gamepad::Gamepad::default());
    let player_cam = app.world_mut().spawn(PlayerCamera::new(enemy)).id();
    send(&mut app, hit(player, enemy, GuardResult::Held));
    let struck = sf_combat::HitFeelTable::default().feel(MEDIUM, Tier::Medium, shield);
    assert_eq!(cam(&app, player_cam), (struck.trauma_defender, 0.0));
    let log = app.world().resource::<FeelLog>();
    assert_eq!((log.cues[2].material, log.rumbles), (shield, 1));
    assert!(struck.trauma_defender > struck.trauma_attacker);
}

/// The part a hit meets is the one it sounds like, for every hit; a body without parts has none.
#[test]
fn the_struck_place_matches_the_material() {
    #[derive(Resource, Default)]
    struct Met(Vec<(Option<usize>, TagId)>);
    let parts: Vec<TagId> = (0..8).map(|n| TagId::of(&format!("part_{n}"))).collect();
    let mut app = feel_app(true);
    app.init_resource::<Met>().add_systems(
        FixedUpdate,
        (|mut hits: MessageReader<HitLanded>, struck: StruckMaterial, mut met: ResMut<Met>| met.0.extend(hits.read().map(|h| (struck.place(h), struck.of(h))))).after(CombatSystems::Apply),
    );
    let w = app.world_mut();
    let (attacker, dressed, bare) = (w.spawn_empty().id(), w.spawn(HitMaterial { body: parts.clone(), guard: None }).id(), w.spawn_empty().id());
    let hit = |defender, hit| HitLanded {
        attacker,
        defender,
        hit,
        point: WorldPos::ORIGIN,
        kind: TagId::of("slash"),
        tier: Tier::Medium,
        side: Side::Front,
        guard: GuardResult::Unguarded,
        feel: sf_combat::feel::MEDIUM,
        credit: Some(attacker),
        damage: Dealt::default(),
        buildup: Dealt::default(),
        push: 0.0,
        raw: 0.0,
        absorbed: 0.0,
        note: None,
        token: None,
    };
    for n in 0..40 {
        app.world_mut().write_message(hit(dressed, n));
    }
    app.world_mut().write_message(hit(bare, 0));
    for _ in 0..3 {
        app.update();
    }
    let mut met = std::mem::take(&mut app.world_mut().resource_mut::<Met>().0);
    assert_eq!(met.pop(), Some((None, sf_combat::feel::FLESH)));
    assert_eq!(met.len(), 40);
    assert!(met.iter().all(|(place, material)| place.is_some_and(|p| parts[p] == *material)), "{met:?}");
    let places: std::collections::BTreeSet<_> = met.iter().map(|m| m.0).collect();
    assert!(places.len() > 4, "all over the body: {places:?}");
}

/// C29m: a body's materials are met per hit by the roll (exact index), flesh with none; a guarded
/// hit meets the guard's material when set; the pick spreads over a body's parts.
#[test]
fn hit_material_picks_a_part_per_hit() {
    use sf_combat::feel::FLESH;
    let (plate, cloth, shield) = (TagId::of("plate"), TagId::of("cloth"), TagId::of("shield"));
    let m = HitMaterial { body: vec![plate, cloth, FLESH], guard: None };
    assert_eq!([0, 1, 2, 3, 7].map(|r| m.of(GuardResult::Unguarded, r)), [plate, cloth, FLESH, plate, cloth]);
    assert_eq!(m.of(GuardResult::Held, 1), cloth, "no guard material: the body's");
    let g = HitMaterial { guard: Some(shield), ..m.clone() };
    assert_eq!((g.of(GuardResult::Held, 0), g.of(GuardResult::Broken, 0), g.of(GuardResult::Unguarded, 0)), (shield, shield, plate));
    assert_eq!(HitMaterial::default().of(GuardResult::Unguarded, 5), FLESH);
    let hits = (0..300).map(|t| m.of(GuardResult::Unguarded, sf_combat::roll(1, CharacterId(2), sf_action::Tick(t)))).filter(|&x| x == plate).count();
    assert!((60..140).contains(&hits), "{hits}");
}

#[test]
fn the_gate_classifies_the_equip_load_into_the_action_load() {
    use sf_action::LoadClass;
    use sf_action_bevy::ActionLoad;
    // Two frames: at least one fixed tick runs the gate.
    fn ticks(app: &mut App) {
        app.update();
        app.update();
    }
    let mut app = app();
    let fighter = spawn(&mut app, ATTACKER, Vec3::ZERO, 0.0);
    ticks(&mut app);
    let load = |app: &App| app.world().get::<ActionLoad>(fighter).unwrap().0;
    assert_eq!(load(&app), LoadClass::Light, "no EquipLoad: Light");
    for (ratio, class) in [(0.29, LoadClass::Light), (0.5, LoadClass::Medium), (0.7, LoadClass::Heavy), (1.2, LoadClass::Over)] {
        app.world_mut().entity_mut(fighter).insert(EquipLoad(ratio));
        ticks(&mut app);
        assert_eq!(load(&app), class, "ratio {ratio}");
    }
    // The content's tiers: over at 1.5 turns 1.2 back into Heavy.
    app.world_mut().resource_mut::<CombatLoadTiers>().0.over = 1.5;
    ticks(&mut app);
    assert_eq!(load(&app), LoadClass::Heavy);
    app.world_mut().entity_mut(fighter).remove::<EquipLoad>();
    ticks(&mut app);
    assert_eq!(load(&app), LoadClass::Light, "removed: Light again");
}

/// Hit detection debug: with `trace` on, each attacker keeps its last swing's swept blades (every sub-step, relative
/// to the step's anchor), a later swing replacing the earlier one; off, nothing is kept.
#[test]
fn traced_sweeps_keep_the_attackers_last_swing() {
    let mut app = app();
    let attacker = spawn(&mut app, ATTACKER, Vec3::ZERO, 0.0);
    spawn(&mut app, DUMMY, Vec3::new(0.0, 0.0, 1.0), std::f32::consts::PI);
    app.world_mut().resource_mut::<CombatData>().trace = true;
    let mut swings = std::collections::BTreeSet::new();
    for _ in 0..240 {
        app.update();
        let data = app.world().resource::<CombatData>();
        assert!(data.trails.iter().all(|r| r.attacker == attacker), "only the attacker swings");
        let held: std::collections::BTreeSet<_> = data.trails.iter().map(|r| r.swing).collect();
        assert!(held.len() <= 1, "one swing kept: {held:?}");
        swings.extend(held);
        for r in &data.trails {
            assert!(r.trail.segments.len() >= sf_combat::SWEEP_STEPS && r.trail.segments.iter().all(|(p, q)| p.is_finite() && q.is_finite()));
        }
    }
    assert!(swings.len() >= 3, "the chain's swings each traced: {swings:?}");
    app.world_mut().resource_mut::<CombatData>().trace = false;
    app.update();
    app.update();
    assert!(app.world().resource::<CombatData>().trails.is_empty());
}

#[test]
fn a_whiff_reads_as_one_line() {
    use sf_combat::WhiffReason;
    assert_eq!(
        whiff_line("player", "sword_1h.light1", 0, "partner", WhiffReason::Gap { gap: 0.034, shape: None }, Vec3::new(-0.2, 1.5, -0.1)),
        "combat whiff: player sword_1h.light1 hit 0 missed partner: 34 mm beside the body; the blade 1.50 m over its feet, 0.10 m short, 0.20 m to the right"
    );
    assert_eq!(
        whiff_line("player", "sword_1h.heavy1", 0, "partner", WhiffReason::OutOfReach { dist: 2.31, reach: 1.85 }, Vec3::ZERO),
        "combat whiff: player sword_1h.heavy1 hit 0 missed partner: out of reach (2.31 m away, the blade reaches 1.85 m)"
    );
}

#[test]
fn a_swing_reads_as_one_line() {
    let b = Begun { who: CharacterId(1), mov: RuleKey(7), foe: CharacterId(2), dist_m: 1.237, up_m: -0.1, off_deg: 12.4, locked: true };
    assert_eq!(b.line("player", "sword_1h.light1", "partner"), "combat swing: player sword_1h.light1 at partner, 1.24 m away, -0.10 m up, 12 degrees off, locked on");
}
