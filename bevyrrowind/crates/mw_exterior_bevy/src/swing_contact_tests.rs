//! BG-124 / BG-123 (owner check CB-1r, `level-sparring`, 2026-12-01): the sword swings of the sparring fight replayed
//! headless on the baked Morrowind clips, the game's action rules (`mw_player_bevy::rules`), the cooked sword sheet
//! (`mw_player_bevy::combat::load_sheet`), its weapon socket tracks and the modern rules: the player's light chain and
//! heavies into a standing partner, and the partner's light1 into a standing player, in both views (first person
//! faces the view, as the input shell sets it).
//!
//! Per swing it records the geometric truth beside the sweep's verdict: the blade (the socket track at the clip time
//! the move plays, on the attacker's interpolated root) sampled densely over the whole swing against the defender's
//! hurt capsule and head (`sf_combat::HurtShape`) and against its posed limbs (the drawn one-hand idle's bones), the
//! hit window's ticks, and whether a contact landed. Skips (passes) without a Morrowind install or its bake.
//! `every_in_window_overlap_lands_both_ways` asserts the fix; the `bg124_*` tests are ignored measurements.
#![allow(
    clippy::cast_precision_loss,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::many_single_char_names,
    clippy::items_after_statements,
    clippy::format_push_string,
    reason = "a measurement harness: geometry names, one printed line per move"
)]

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use bevy::app::{App, FixedUpdate};
use bevy::ecs::prelude::*;
use bevy::time::{TimePlugin, TimeUpdateStrategy};
use glam::{Affine3A, Quat, Vec3};
use mw_player_bevy::PlayerClips;
use mw_player_bevy::combat::ModernRules;
use sf_action::{ActionClass, ActionState, CharacterId, CharacterParams, ClockTime, Command, RuleKey, SlotKey, ViewDir};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems, ActionTick, SfActionPlugin};
use sf_anim::{Clip, LocalPose, ModelPose, Skeleton, local_to_model};
use sf_combat::{CombatEvent, CompiledSheet, HurtShape, SocketSource, segment_distance};
use sf_combat_bevy::lock::{LockConfig, LockOwner, Lockable};
use sf_combat_bevy::{CombatData, CombatSystems, Combatant, SfCombatPlugin, SfLockOnPlugin};
use sf_controller::{GroundHit, GroundProbe, HeightSurface, Locomotion, ProbeQuery, TerrainProbe};
use sf_coords::WorldPos;
use sf_tunables_bevy::TunablesPlugin;

// --- Flat ground (as `sit_repro_tests.rs`) ------------------------------------------------------

/// Level ground, `beyond.1` m high from z = `beyond.0` on (a step up or down to the defender).
#[derive(Clone, Copy, Default)]
struct Plane {
    beyond: (f32, f32),
}

impl Plane {
    fn at(self, z: f32) -> f32 {
        if z >= self.beyond.0 { self.beyond.1 } else { 0.0 }
    }
}

impl HeightSurface for Plane {
    fn height(&self, p: WorldPos) -> Option<f32> {
        Some(self.at(WorldPos::ORIGIN.delta_f32(p).z))
    }
    fn normal(&self, _p: WorldPos) -> Option<Vec3> {
        Some(Vec3::Y)
    }
    fn raycast(&self, origin: WorldPos, dir: Vec3, max: f32) -> Option<(f32, Vec3)> {
        let from = WorldPos::ORIGIN.delta_f32(origin);
        let mut hits = [0.0, self.beyond.1].map(|y| (y, (y - from.y) / dir.y)).to_vec();
        hits.retain(|&(y, t)| dir.y.abs() > 1e-6 && (0.0..=max).contains(&t) && (self.at(from.z + dir.z * t) - y).abs() < 1e-6);
        hits.into_iter().map(|h| h.1).min_by(f32::total_cmp).map(|t| (t, Vec3::Y))
    }
}

#[derive(Resource)]
struct Flat(TerrainProbe<Plane>);

impl GroundProbe for Flat {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        self.0.probe(queries, out);
    }
}

// --- Real data ----------------------------------------------------------------------------------

/// The baked player clips, the sheet cooked from them, and the drawn one-hand idle (the defender's limbs).
struct Real {
    clips: PlayerClips,
    sheet: CompiledSheet,
    skeleton: Arc<Skeleton>,
    idle: Clip,
}

fn load() -> Option<Real> {
    let baked = mw_testkit::bake()?;
    let (store, manifest) = (baked.store.clone(), baked.manifest.clone());
    let clips = crate::exterior::player_clips(&store, &manifest, None, &Arc::default());
    let Some(skeleton) = clips.skeleton.clone() else {
        eprintln!("no baked humanoid skeleton; skipping");
        return None;
    };
    let Some(sheet) = mw_player_bevy::combat::load_sheet(&clips) else {
        eprintln!("the sword sheet does not compile on the baked clips; skipping");
        return None;
    };
    let library = mw_bake::anim::AnimLibrary::new(store, manifest);
    let Ok(idle) = library.group_clip(mw_graphs::HUMANOID_SETS[0].skeleton, "idle1h") else {
        eprintln!("no baked Idle1h group; skipping");
        return None;
    };
    Some(Real { clips, sheet, skeleton, idle })
}

/// The weapon socket tracks of the sheet's slots and the rig's hurt limbs with their tracks, as the game builds them
/// (`mw_player_bevy::combat::sockets`).
fn sockets(real: &Real) -> sf_combat::SocketTracks {
    mw_player_bevy::combat::sockets(&real.clips, &real.sheet)
}

/// Limb segments of the idle pose in root space (feet at the origin, facing +Z): each spine, neck, head, arm and leg
/// joint to its parent.
fn limbs(real: &Real) -> Vec<(String, Vec3, Vec3)> {
    let s = &*real.skeleton;
    let (mut local, mut model) = (LocalPose::new(s.len()), ModelPose::new(s.len()));
    real.idle.sample(0.0, &mut local, None);
    local_to_model(s, &local, &mut model, &Affine3A::IDENTITY);
    const PARTS: [&str; 10] = ["spine", "neck", "head", "pelvis", "upperarm", "forearm", "hand", "thigh", "calf", "clavicle"];
    (0..s.len())
        .filter(|&j| {
            let n = s.name(j).to_ascii_lowercase();
            PARTS.iter().any(|p| n.contains(p)) && !n.contains("finger")
        })
        .filter_map(|j| s.parent(j).map(|p| (s.name(j).to_owned(), model.translation(p), model.translation(j))))
        .collect()
}

// --- The run ------------------------------------------------------------------------------------

/// What a scripted fighter presses: `class` every `every` ticks from `from` to `until` (a mash: the move buffers it).
#[derive(Clone, Copy, Debug)]
struct Presses {
    class: ActionClass,
    from: u32,
    until: u32,
    every: u32,
}

#[derive(Component, Clone, Copy)]
struct Script {
    presses: Option<Presses>,
    /// First person: the attack faces the view (the view looks at `other`).
    face_view: bool,
    other: Entity,
}

/// One tick of a swinging attacker, measured after the combat step.
#[derive(Clone, Debug)]
struct Sample {
    tick: u32,
    mov: RuleKey,
    started: bool,

    /// A hit row's window overlaps this tick's clock interval.
    window: bool,
    /// Blade gap to the hurt capsule / head over this tick (m, < 0 = overlap): over the whole tick, and only the
    /// part of the tick inside a hit window.
    gap_any: f32,
    gap_window: f32,
    /// Blade core to the nearest defender limb segment (m) and its joint.
    limb: (f32, String),
    /// A contact (landed, missed or evaded) from this attacker this tick.
    contact: bool,
    /// Attacker feet, defender feet (m, anchored at the world origin).
    feet: Vec3,
    other: Vec3,
    /// Clip chain progress the action step reports vs the sheet's `slot_at` chain time at `t1` (s).
    progress: (f32, f32),
    /// This tick's planar root delta from the clip owner (m, world).
    delta: Vec3,
}

#[derive(Resource, Default)]
struct Log {
    samples: HashMap<Entity, Vec<Sample>>,
    last: HashMap<Entity, (Vec3, f32)>,
}

#[derive(Resource)]
struct Truth {
    limbs: Vec<(String, Vec3, Vec3)>,
}

fn feet_of(b: &ActionBody) -> Vec3 {
    WorldPos::ORIGIN.delta_f32(b.loco.position)
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn write_commands(tick: Res<ActionTick>, bodies: Query<&ActionBody>, mut chars: Query<(&Script, &ActionBody, &mut ActionCharacter)>) {
    let t = tick.0;
    for (script, body, mut c) in &mut chars {
        let mut cmd = Command::empty(t);
        if script.face_view
            && let Ok(other) = bodies.get(script.other)
        {
            let to = feet_of(other) - feet_of(body);
            cmd.view = ViewDir { yaw: to.x.atan2(to.z), pitch: 0.0 };
            cmd.face_view = true;
        }
        if let Some(p) = script.presses
            && (p.from..=p.until).contains(&t.0)
            && (t.0 - p.from).is_multiple_of(p.every)
        {
            cmd.buttons.pressed.insert(p.class);
            cmd.buttons.held.insert(p.class);
            cmd.hold_ticks[p.class.index()] = 1;
        }
        c.command = cmd;
    }
}

/// The gap from blade `p`-`q` (radius `r`) to `hurt` placed at `pos`/`yaw` (surface to surface, m).
fn hurt_gap(hurt: &HurtShape, pos: Vec3, yaw: f32, p: Vec3, q: Vec3, r: f32) -> f32 {
    let rot = Quat::from_rotation_y(yaw);
    let body = segment_distance(p, q, pos + rot * hurt.bottom, pos + rot * hurt.top) - r - hurt.radius;
    let h = pos + rot * hurt.head;
    let head = sf_combat::closest_on_segment(p, q, h).distance(h) - r - hurt.head_radius;
    body.min(head)
}

/// The geometric truth of the defender's hurt volume against the blade: its limbs posed from its playing slot's track
/// at its own clock a share `f` through the tick (the rig's rest pose in Loco), else its capsule (surface gap, m).
#[allow(clippy::too_many_arguments)]
fn truth_gap(data: &CombatData, k: &Combatant, c: &ActionCharacter, f: f32, (pos, yaw): (Vec3, f32), p: Vec3, q: Vec3, r: f32) -> f32 {
    let (t0, t1) = c.output.clock;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let t = ClockTime(t0.0 + (t1.0.saturating_sub(t0.0) as f32 * f).round() as u32);
    let mut pose = sf_combat::HurtPose::new();
    let Some(set) = sf_combat::hurt_pose(&data.movesets, &data.sockets, k.fighter.moveset, c.state.mov, t, &mut pose) else {
        return hurt_gap(&k.fighter.hurt, pos, yaw, p, q, r);
    };
    let mut limbs = sf_combat::PosedLimbs::new();
    set.pose(&pose, pos, yaw, &mut limbs);
    sf_combat::HurtSet::nearest(&limbs, p, q, r).map_or(f32::INFINITY, |(g, ..)| g)
}

/// Sub-samples per tick of the dense truth.
const DENSE: u32 = 24;

#[allow(clippy::needless_pass_by_value)] // system parameters
fn record(
    tick: Res<ActionTick>,
    data: Res<CombatData>,
    truth: Res<Truth>,
    mut log: ResMut<Log>,
    fighters: Query<(Entity, &Combatant, &ActionCharacter, &ActionBody, &Script)>,
) {
    let poses: HashMap<Entity, (Vec3, f32)> = fighters.iter().map(|(e, _, _, b, _)| (e, (feet_of(b), b.loco.motion.yaw))).collect();
    let ids: HashMap<CharacterId, Entity> = fighters.iter().map(|(e, k, ..)| (k.fighter.id, e)).collect();
    let contacts: Vec<Entity> = data
        .events
        .iter()
        .filter_map(|e| match *e {
            CombatEvent::HitLanded { attacker, .. } | CombatEvent::Missed { attacker, .. } | CombatEvent::Evaded { attacker, .. } => ids.get(&attacker).copied(),
            _ => None,
        })
        .collect();
    let mut new_samples = Vec::new();
    for (e, k, c, _, script) in &fighters {
        let Some(spec) = data.movesets.spec(k.fighter.moveset, c.state.mov).filter(|s| !s.hits.is_empty()) else { continue };
        let (t0, t1) = c.output.clock;
        if t1 <= t0 {
            continue;
        }
        let (pos, yaw) = poses[&e];
        let (ppos, pyaw) = log.last.get(&e).copied().unwrap_or((pos, yaw));
        let (opos, oyaw) = poses[&script.other];
        let (oppos, opyaw) = log.last.get(&script.other).copied().unwrap_or((opos, oyaw));
        let (_, other_k, other_c, ..) = fighters.get(script.other).expect("other fighter");
        let w = k.fighter.weapon;
        let lerp_yaw = |a: f32, b: f32, f: f32| a + ((b - a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI) * f;
        let (mut gap_any, mut gap_window, mut limb) = (f32::INFINITY, f32::INFINITY, (f32::INFINITY, String::new()));
        for i in 0..=DENSE {
            let f = i as f32 / DENSE as f32;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let t = ClockTime(t0.0 + ((t1.0 - t0.0) as f32 * f).round() as u32);
            let Some((slot, clip_t)) = spec.slot_at(t) else { continue };
            let Some(track) = data.sockets.socket(slot) else { continue };
            let (apos, ayaw) = (ppos.lerp(pos, f), lerp_yaw(pyaw, yaw, f));
            let rot = Quat::from_rotation_y(ayaw);
            let def = data.movesets.sheets.get(&k.fighter.moveset).and_then(|s| s.lean);
            let bend = |p: Vec3| def.map_or(p, |l| l.bend(p, k.fight.lean.at(f), k.fighter.hurt.top.y + k.fighter.hurt.radius));
            let at = |on: Vec3| apos + rot * bend(track.point(clip_t, on));
            let (p, q) = (at(w.a), at(w.b));
            let (dpos, dyaw) = (oppos.lerp(opos, f), lerp_yaw(opyaw, oyaw, f));
            let g = truth_gap(&data, other_k, other_c, f, (dpos, dyaw), p, q, w.radius);
            gap_any = gap_any.min(g);
            if spec.hits.iter().any(|h| h.start <= t && t <= h.end) {
                gap_window = gap_window.min(g);
            }
            let drot = Quat::from_rotation_y(dyaw);
            for (name, a, b) in &truth.limbs {
                let d = segment_distance(p, q, dpos + drot * *a, dpos + drot * *b);
                if d < limb.0 {
                    limb = (d, name.clone());
                }
            }
        }
        let chain_t = {
            let mut before = 0.0;
            let mut out = 0.0;
            for s in &spec.slots {
                if t1 < ClockTime(s.start.0 + s.len.0) || std::ptr::eq(s, spec.slots.last().unwrap()) {
                    out = before + spec.slot_at(t1).map_or(0.0, |x| x.1);
                    break;
                }
                before += spec.warp.clip_span(s.start, ClockTime(s.start.0 + s.len.0));
            }
            out
        };
        let window = spec.hits.iter().any(|h| !(t1 < h.start || t0 >= h.end));
        new_samples.push((
            e,
            Sample {
                tick: tick.0.0,
                mov: c.state.mov,
                started: c.output.started,

                window,
                gap_any,
                gap_window,
                limb,
                contact: contacts.contains(&e),
                feet: pos,
                other: opos,
                progress: (c.output.clip.map_or(f32::NAN, |x| x.progress), chain_t),
                delta: c.output.clip.map_or(Vec3::ZERO, |x| x.delta),
            },
        ));
    }
    for (e, s) in new_samples {
        log.samples.entry(e).or_default().push(s);
    }
    log.last = poses;
}

/// The app: flat ground, the game's action rules and the sword sheet with its socket tracks, modern rules, the lock-on
/// (soft aim, so the step-in has its target).
fn app(real: &Real) -> App {
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin, SfActionPlugin::<Flat>::default(), SfCombatPlugin::<ModernRules>::default(), SfLockOnPlugin::<Flat>::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Flat(TerrainProbe(Plane::default())))
        .insert_resource(mw_player_bevy::rules(&real.clips.slots, Some(&real.sheet)))
        .init_resource::<ModernRules>()
        .insert_resource(Truth { limbs: limbs(real) })
        .init_resource::<Log>()
        .add_systems(FixedUpdate, write_commands.in_set(ActionSystems::Command))
        .add_systems(FixedUpdate, record.after(CombatSystems::Step).before(CombatSystems::Apply));
    {
        let mut data = app.world_mut().resource_mut::<CombatData>();
        data.sockets = sockets(real);
        data.movesets.insert(real.sheet.clone());
    }
    app.update();
    app
}

/// A fighter at `feet` facing `yaw` (the game's mover, the sheet's fighter, lockable; `owner`: a lock owner, as the
/// player).
fn spawn(app: &mut App, real: &Real, id: u64, feet: Vec3, yaw: f32, owner: bool) -> Entity {
    let params = mw_player_bevy::feel::mover_params();
    let measures = CharacterParams { gravity: params.gravity, height: params.height, radius: params.radius, ..CharacterParams::default() };
    let mut character = ActionCharacter::new(CharacterId(id), ActionState::new(RuleKey::of("loco")), measures);
    character.state.mode.moveset = Some(real.sheet.key);
    let body = ActionBody::new(Locomotion::new(WorldPos::from_f64(feet.as_dvec3()), yaw), params, WorldPos::ORIGIN);
    // Health no swing here can empty: every swing of the run lands on a living body.
    let fighter = mw_combat::fighter(CharacterId(id), &real.sheet, 10_000.0, 10_000.0, (params.radius, params.height), true);
    let mut e = app.world_mut().spawn((character, body, Combatant::new(fighter), Lockable::default()));
    if owner {
        e.insert(LockOwner::default());
    }
    e.id()
}

/// One swing of an attacker: its samples from its start tick to the next start.
struct Swing {
    mov: String,
    start: u32,
    /// Window ticks, and how many of them had the blade on the hurt shape (gap <= 0) inside the window.
    window_ticks: u32,
    overlap_window_ticks: u32,
    gap_window: f32,
    gap_any: f32,
    /// Ticks into the swing where the blade is closest to the hurt shape, and the window's first and last tick.
    closest_at: u32,
    window_span: Option<(u32, u32)>,
    limb: (f32, String),
    contact: Option<u32>,
    /// Distance at the start and at the end of the swing (feet to feet, planar), and the attacker's planar travel.
    dist: (f32, f32),
    travel: f32,
    /// The fastest planar root speed of the swing (m/s: one tick's delta x the tick rate).
    peak: f32,
    /// Each tick's planar root travel where it moved: ticks into the swing, the clip's delta and the feet's (m).
    steps: Vec<(u32, f32, f32, f32)>,
    progress_err: f32,
}

fn swings(samples: &[Sample], names: &HashMap<RuleKey, String>) -> Vec<Swing> {
    let mut out: Vec<Swing> = Vec::new();
    let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z);
    let mut prev_feet: Option<Vec3> = None;
    for s in samples {
        if s.started || out.is_empty() {
            out.push(Swing {
                mov: names.get(&s.mov).cloned().unwrap_or_else(|| format!("{:?}", s.mov)),
                start: s.tick,
                window_ticks: 0,
                overlap_window_ticks: 0,
                gap_window: f32::INFINITY,
                gap_any: f32::INFINITY,
                closest_at: 0,
                window_span: None,
                limb: (f32::INFINITY, String::new()),
                contact: None,
                dist: (flat(s.other - s.feet).length(), 0.0),
                travel: 0.0,
                peak: 0.0,
                steps: Vec::new(),
                progress_err: 0.0,
            });
        }
        let w = out.last_mut().unwrap();
        let into = s.tick - w.start;
        if s.window {
            w.window_ticks += 1;
            w.window_span = Some(w.window_span.map_or((into, into), |(a, _)| (a, into)));
            if s.gap_window <= 0.0 {
                w.overlap_window_ticks += 1;
            }
        }
        w.gap_window = w.gap_window.min(s.gap_window);
        if s.gap_any < w.gap_any {
            w.gap_any = s.gap_any;
            w.closest_at = into;
        }
        if s.limb.0 < w.limb.0 {
            w.limb = s.limb.clone();
        }
        if s.contact && w.contact.is_none() {
            w.contact = Some(into);
        }
        w.dist.1 = flat(s.other - s.feet).length();
        w.travel += flat(s.delta).length();
        #[allow(clippy::cast_precision_loss)]
        let speed = flat(s.delta).length() * sf_action::TICK_HZ as f32;
        w.peak = w.peak.max(speed);
        let moved = prev_feet.map_or(0.0, |p| flat(s.feet - p).length());
        if flat(s.delta).length() > 0.0 || moved > 1e-4 {
            w.steps.push((into, flat(s.delta).length(), moved, flat(s.other - s.feet).length()));
        }
        prev_feet = Some(s.feet);
        if s.progress.0.is_finite() {
            w.progress_err = w.progress_err.max((s.progress.0 - s.progress.1).abs());
        }
    }
    out
}

/// A scenario: the attacker presses `class` (mash every `every` ticks for `secs`), the defender stands `dist` m ahead
/// facing it; `first_person`: the attacker faces its view (the defender).
fn run(real: &Real, class: ActionClass, dist: f32, first_person: bool, attacker_is_player: bool, secs: f32) -> Vec<Swing> {
    run_on(real, None, class, dist, first_person, attacker_is_player, secs)
}

/// [`run`] against the hurt volume of `on` instead of a second swordsman's.
fn run_on(real: &Real, on: Option<&Target>, class: ActionClass, dist: f32, first_person: bool, attacker_is_player: bool, secs: f32) -> Vec<Swing> {
    let mut app = app(real);
    let (a_id, d_id) = if attacker_is_player { (1, 1_000) } else { (1_000, 1) };
    let stand = on.map(|t| t.stand).unwrap_or_default();
    app.insert_resource(Flat(TerrainProbe(Plane { beyond: (dist * 0.5, stand.up) })));
    if let Some(cone) = stand.cone {
        app.world_mut().resource_mut::<LockConfig>().soft.cone = cone.to_radians();
    }
    let attacker = spawn(&mut app, real, a_id, Vec3::ZERO, stand.turned.to_radians(), attacker_is_player);
    let defender = spawn(&mut app, real, d_id, Vec3::new(0.0, stand.up, dist), std::f32::consts::PI, !attacker_is_player);
    if let Some(target) = on {
        let mut sheet = real.sheet.clone();
        sheet.key = sf_action::MovesetKey::of("test.target");
        let mut data = app.world_mut().resource_mut::<CombatData>();
        if let Some(limbs) = &target.limbs {
            data.sockets.insert_rig(sheet.key, limbs.clone(), []);
        }
        if let Some(def) = target.lean {
            data.lean = sf_combat::LeanRules { rate: sf_combat::lean::RATE.default_value().to_radians(), to_target: true, by_view: false };
            let mut own = real.sheet.clone();
            own.lean = Some(def);
            data.movesets.insert(own);
        }
        let key = sheet.key;
        data.movesets.insert(sheet);
        let mut k = app.world_mut().get_mut::<Combatant>(defender).expect("a fighter");
        (k.fighter.hurt, k.fighter.moveset) = (target.capsule, key);
    }
    // Land and settle before the first press.
    let from = app.world().resource::<ActionTick>().0.0 + 30;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let until = from + (secs * 60.0) as u32;
    let presses = Presses { class, from, until, every: 6 };
    app.world_mut().entity_mut(attacker).insert(Script { presses: Some(presses), face_view: first_person, other: defender });
    app.world_mut().entity_mut(defender).insert(Script { presses: None, face_view: false, other: attacker });
    // Manual 1/60 s frames: one fixed tick each.
    for _ in 0..(until - from + 150) {
        app.update();
    }
    let names: HashMap<RuleKey, String> = real.sheet.moves.moves.iter().map(|(k, m)| (*k, m.id.rsplit('.').next().unwrap_or(&m.id).to_owned())).collect();
    let log = app.world().resource::<Log>();
    log.samples.get(&attacker).map(|s| swings(s, &names)).unwrap_or_default()
}

/// What a swing is aimed at in [`run_on`]: a body's capsule and, with a rig's limbs, those.
struct Target {
    capsule: HurtShape,
    /// How the attacker leans to it (`combat.lean.enabled`); `None`: it does not.
    lean: Option<sf_combat::LeanDef>,
    limbs: Option<sf_combat::HurtSet>,
    stand: Stand,
}

/// How the two stand to each other in [`run_on`].
#[derive(Clone, Copy, Default)]
struct Stand {
    /// The defender's feet above the attacker's, m.
    up: f32,
    /// The attacker faces this far beside the defender, degrees.
    turned: f32,
    /// The soft aim's half angle, degrees; `None`: the default.
    cone: Option<f32>,
}

/// A baked creature standing (its attack's first frame) as its fighter is built: its limbs, and the capsule around them.
fn creature(model: &str) -> Option<Target> {
    use sf_physics_bevy::sf_ragdoll::{RAGDOLL_COOK, RagdollDef};
    let baked = mw_testkit::bake()?;
    let ragdoll = RagdollDef::from_bytes(&baked.store.get(&baked.manifest.get(RAGDOLL_COOK, model)?).ok()?).ok()?;
    let (_, asset) = mw_testkit::last_creatures().into_iter().find(|(m, _)| m == model)?;
    let files = mw_player_bevy::PlayerFiles::from_base();
    let rig = mw_player_bevy::creature_fighters::build_rig(model, &asset, &files, Some(&ragdoll), &mw_combat::windows::WindowParams::default(), 0.0).ok()?;
    let (limbs, _) = rig.limbs?;
    let mut posed = sf_combat::PosedLimbs::new();
    limbs.pose(&limbs.rest, Vec3::ZERO, 0.0, &mut posed);
    let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for (a, b, r) in posed {
        lo = lo.min(a.min(b) - r);
        hi = hi.max(a.max(b) + r);
    }
    let p = sf_controller::MoverParams::from_bounds(lo, hi);
    println!("{model}: limbs from {lo:.2} to {hi:.2}, capsule {:.2} m radius x {:.2} m high", p.radius, p.height);
    Some(Target { capsule: HurtShape::from_capsule(p.radius, p.height), lean: None, limbs: Some(limbs), stand: Stand::default() })
}

/// BG-433 (G10): the sword against the lowest common enemy, a rat that faces the player: what its capsule and what its limbs
/// let through, per move and distance.
#[test]
#[ignore = "measurement: sword swings at a rat, its capsule against its limbs (prints)"]
fn swings_at_a_rat() {
    let (Some(real), Some(rat)) = (load(), creature("meshes/r/rust rat.nif")) else { return };
    let own = real.sheet.lean.expect("the sword sheet leans");
    // The drawn trunk turns about its chest joints (`AimPitch`), the blade's sweep about the pivot: the two should be level.
    let height = mw_player_bevy::feel::mover_params().height;
    for name in ["Bip01 Spine1", "Bip01 Spine2"] {
        if let Some(j) = (0..real.skeleton.len()).find(|&j| real.skeleton.name(j) == name) {
            println!("{name}: {:.2} m high at rest; the pivot: {:.2} m of {height:.2}", real.skeleton.rest_model()[j].translation.y, own.pivot * height);
        }
    }
    let against = |lean, limbs| Target { capsule: rat.capsule, lean, limbs: if limbs { rat.limbs.clone() } else { None }, stand: Stand::default() };
    let mut runs = vec![("capsule".to_owned(), against(None, false)), ("limbs".to_owned(), against(None, true))];
    runs.push(("capsule, leaning".to_owned(), against(Some(own), false)));
    runs.push(("limbs, leaning".to_owned(), against(Some(own), true)));
    for (name, target) in &runs {
        let mut total = (0, 0);
        for dist in [0.8, 1.0, 1.2, 1.4, 1.6, 1.8] {
            let swings = run_on(&real, Some(target), ActionClass::Light, dist, false, true, 1.5);
            let each: Vec<String> = swings.iter().map(|s| format!("{} {}{:+.0} mm", s.mov, if s.contact.is_some() { "" } else { "MISS " }, s.gap_window * 1000.0)).collect();
            println!("rat {name} from {dist} m: {}", each.join(", "));
            total = (total.0 + swings.len(), total.1 + swings.iter().filter(|s| s.contact.is_some()).count());
        }
        println!("rat {name}: {} of {} swings land", total.1, total.0);
    }
}

/// The light chain at a person of the player's size who stands as `stand` says, from each distance (prints).
fn at_a_person(real: &Real, name: &str, lean: Option<sf_combat::LeanDef>, stand: Stand, dists: &[f32]) {
    let params = mw_player_bevy::feel::mover_params();
    let limbs = sockets(real).limbs(real.sheet.key).cloned();
    let target = Target { capsule: HurtShape::from_capsule(params.radius, params.height), lean, limbs, stand };
    let mut total = (0, 0);
    for &dist in dists {
        let swings = run_on(real, Some(&target), ActionClass::Light, dist, false, true, 1.5);
        let each: Vec<String> = swings.iter().map(|s| format!("{} {}{:+.0} mm", s.mov, if s.contact.is_some() { "" } else { "MISS " }, s.gap_window * 1000.0)).collect();
        println!("  {name} from {dist} m: {}", each.join(", "));
        total = (total.0 + swings.len(), total.1 + swings.iter().filter(|s| s.contact.is_some()).count());
    }
    println!("{name}: {} of {} swings land", total.1, total.0);
}

/// BG-456: a person who stands higher or lower, the attacker upright and leaning.
#[test]
#[ignore = "measurement: BG-456 sword swings at a person above and below (prints)"]
fn bg456_swings_at_a_person_above_and_below() {
    let Some(real) = load() else { return };
    for up in [-1.0, -0.75, -0.5, -0.25, 0.0, 0.25, 0.5, 0.75, 1.0] {
        for (name, lean) in [("upright", None), ("leaning", real.sheet.lean)] {
            at_a_person(&real, &format!("{up:+.2} m up, {name}"), lean, Stand { up, ..Stand::default() }, &[0.7, 0.9, 1.1, 1.3]);
        }
    }
}

/// BG-456: a person the attacker does not face, by the soft aim's cone.
#[test]
#[ignore = "measurement: BG-456 sword swings at a person to the side (prints)"]
fn bg456_swings_at_a_person_beside() {
    let Some(real) = load() else { return };
    for turned in [0.0, 20.0, 30.0, 40.0, 50.0, 60.0] {
        for cone in [30.0, 45.0, 60.0] {
            at_a_person(&real, &format!("{turned} degrees off, cone {cone}"), None, Stand { turned, cone: Some(cone), ..Stand::default() }, &[0.8, 1.1, 1.35, 1.7]);
        }
    }
}

/// Prints every swing with its verdict; returns (swings, landed).
fn print(tag: &str, swings: &[Swing]) -> (usize, usize) {
    for s in swings {
        let verdict = match (s.overlap_window_ticks > 0, s.contact.is_some()) {
            (true, true) => "ok: overlap + contact",
            (true, false) => "BUG: overlap in window, no contact",
            (false, true) => "BUG: contact without overlap",
            (false, false) if s.gap_any <= 0.0 => "MISS: overlap only outside the window",
            (false, false) if s.limb.0 <= 0.12 => "MISS: through a limb, beside the hurt capsule",
            (false, false) => "miss: blade never on the body",
        };
        println!(
            "BG-124 {tag} {:<7} +{:<4} window {:?} ({} ticks, {} on the body) gap window {:+.3} m, anywhere {:+.3} m at +{}, limb {:.3} m ({}), contact {:?}, dist {:.2}->{:.2} m, travel {:.3} m (peak {:.2} m/s), progress err {:.4} s: {verdict}",
            s.mov,
            s.start,
            s.window_span,
            s.window_ticks,
            s.overlap_window_ticks,
            s.gap_window,
            s.gap_any,
            s.closest_at,
            s.limb.0,
            s.limb.1,
            s.contact,
            s.dist.0,
            s.dist.1,
            s.travel,
            s.peak,
            s.progress_err,
        );
    }
    (swings.len(), swings.iter().filter(|s| s.contact.is_some()).count())
}

/// The diagnosis run (BG-124): every scenario, every swing printed with its verdict. Run with
/// `cargo test -p mw_exterior_bevy --lib swing_contact_tests -- --ignored --nocapture`.
#[test]
#[ignore = "measurement: BG-124 swing contacts against the geometric truth (prints)"]
fn bg124_swings_against_the_geometric_truth() {
    let Some(mut real) = load() else { return };
    let lens: Vec<String> = real.sheet.moves.moves.values().filter(|m| !m.hits.is_empty()).map(|m| format!("{} {:.3}s hits {:?}", m.id, m.length.secs(), m.hits.iter().map(|h| (h.start.secs(), h.end.secs())).collect::<Vec<_>>())).collect();
    println!("BG-124 sheet: {lens:?}");
    scenarios(&real, "sheet blade");
    // The blade before the BG-124 fix (along `Weapon Bone` +Y, the UAL socket's axis), for comparison.
    real.sheet.weapon = sf_combat::WeaponShape { a: Vec3::new(0.0, 0.08, 0.0), b: Vec3::new(0.0, 0.95, 0.0), radius: real.sheet.weapon.radius };
    scenarios(&real, "old +Y blade");
}

fn scenarios(real: &Real, blade: &str) {
    println!("BG-124 {blade}: weapon {:?}", real.sheet.weapon);
    let mut total = (0, 0);
    let mut add = |(n, l): (usize, usize)| total = (total.0 + n, total.1 + l);
    for (class, label) in [(ActionClass::Light, "light"), (ActionClass::Heavy, "heavy")] {
        for dist in [0.9, 1.2, 1.5, 1.8, 2.1] {
            for fp in [false, true] {
                let tag = format!("{blade} player {label} d={dist} {}", if fp { "1st" } else { "3rd" });
                add(print(&tag, &run(real, class, dist, fp, true, 3.0)));
            }
        }
    }
    for dist in [0.9, 1.2, 1.4, 1.5, 1.8, 2.0] {
        // The sparring partner always faces its view (the player).
        add(print(&format!("{blade} partner light d={dist}"), &run(real, ActionClass::Light, dist, true, false, 0.2)));
    }
    // One press, the whole follow-through played (no chain cuts it).
    for (class, label) in [(ActionClass::Light, "light"), (ActionClass::Heavy, "heavy")] {
        for dist in [1.0, 1.2] {
            add(print(&format!("{blade} player single {label} d={dist}"), &run(real, class, dist, false, true, 0.0)));
        }
    }
    println!("BG-124 {blade}: {} of {} swings land", total.1, total.0);
    trajectories(real);
}

/// BG-124's guard, on the real baked clips and the cooked sheet (skips without an install or its bake): every swing
/// whose blade sinks at least 1 mm into the defender's hurt shape inside a hit window lands, and every contact has the
/// blade within 1 cm of the hurt shape inside the window (the dense truth, 24 samples a tick): the player's light
/// chain and heavies into a standing partner in both views, from body contact (0.7 m: the two mover capsules almost
/// touch), in reach and from the step-in's range, and the partner's light1 into the player from body contact, within
/// its tactics' reach and at the edge of its blade's; with every one-handed sword the sheet carries (the blade
/// refitted to each mesh, BG-136: short sword, saber, longsword, broadsword).
#[test]
fn every_in_window_overlap_lands_both_ways() {
    let Some(mut real) = load() else { return };
    let radius = mw_player_bevy::feel::mover_params().radius;
    let reach = mw_combat::tactics_reach(&mw_combat::SWORD_1H_TACTICS, "light1", radius).expect("tactics/sword_1h.ron");
    let Some(blades) = one_handed_blades(&real) else { return };
    let mut bad = Vec::new();
    for (sword, blade) in blades {
        real.sheet.weapon = blade;
        let mut cases: Vec<(String, Vec<Swing>)> = Vec::new();
        for (class, label) in [(ActionClass::Light, "light"), (ActionClass::Heavy, "heavy")] {
            for dist in [0.7, 1.2, 1.8] {
                for fp in [false, true] {
                    let tag = format!("{sword} player {label} d={dist} {}", if fp { "1st" } else { "3rd" });
                    cases.push((tag, run(&real, class, dist, fp, true, 1.5)));
                }
            }
        }
        for dist in [0.7, 1.0, 1.5, reach] {
            cases.push((format!("{sword} partner light d={dist}"), run(&real, ActionClass::Light, dist, true, false, 0.2)));
        }
        let mut total = (0, 0);
        for (tag, swings) in &cases {
            total.0 += swings.len();
            total.1 += swings.iter().filter(|s| s.contact.is_some()).count();
            for s in swings {
                if s.gap_window <= -0.001 && s.contact.is_none() {
                    bad.push(format!("{tag} {} +{}: blade {:.3} m into the body in the window, no contact", s.mov, s.start, -s.gap_window));
                }
                if s.contact.is_some() && s.gap_window > 0.01 {
                    bad.push(format!("{tag} {} +{}: contact with the blade {:.3} m off the body", s.mov, s.start, s.gap_window));
                }
                if s.contact.is_none() {
                    println!(
                        "BG-124 guard miss: {tag} {} +{}: gap in window {:+.3} m, anywhere {:+.3} m, nearest limb {:.3} m ({}), dist {:.2}->{:.2} m",
                        s.mov, s.start, s.gap_window, s.gap_any, s.limb.0, s.limb.1, s.dist.0, s.dist.1
                    );
                }
            }
        }
        println!("BG-124 guard {sword} (tip {:.2} m): {} of {} swings land", blade.tip(), total.1, total.0);
        // The partner (it holds the level's longsword) swings only within its reach, so its swing there must land.
        let partner_far = &cases.last().expect("the partner case").1;
        if sword == "iron longsword" && (partner_far.is_empty() || !partner_far.iter().all(|s| s.contact.is_some())) {
            bad.push(format!("{sword}: the partner's light1 at its tactics' reach ({reach} m) misses"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The one-handed swords the sword sheet carries, each with its blade refitted to its mesh (BG-136); `None` (skip)
/// without the install's records.
fn one_handed_blades(real: &Real) -> Option<Vec<(&'static str, sf_combat::WeaponShape)>> {
    let content = mw_testkit::vanilla()?;
    let (vfs, db) = (&content.vfs, &content.db);
    let out: Vec<_> = ["iron shortsword", "iron saber", "iron longsword", "iron broadsword"]
        .into_iter()
        .filter_map(|id| sword_blade(vfs, db, id, real.sheet.weapon).map(|(_, b)| (id, b)))
        .collect();
    (out.len() == 4).then_some(out)
}

/// BG-123's guard, on the real baked clips and the cooked sheet (skips without an install or its bake): the attack
/// step-in closes only the gap the blade can't reach, under a speed cap. With the standing partner 0.3 m beyond its
/// swing kind's `step.stop_*_m` (soft aim on it), the player's light1 (slash) and heavy1 (chop) step toward that stop,
/// (or the held blade's own, nearer: BG-455), never closer, and land; from 2.5 m they step `step.max_m` at most and never faster than `max` over the move's
/// `Step` window (the swing falls short, Sekiro-like); from inside the stop they don't move; the partner (no lock or
/// soft-aim target) never steps. Both swings' roots yaw with the blow (Morrowind's clips turn the body ~10-20 deg by
/// the hit), so the step, along the turning facing, closes 80-100 % of its gap and ends a few cm outside the stop.
#[test]
fn the_step_in_closes_only_the_gap_beyond_the_blade() {
    use mw_combat::windows::{STEP_MAX, STEP_STOP_CHOP, STEP_STOP_SLASH};
    use sf_action::WindowKind;
    let Some(real) = load() else { return };
    let max = STEP_MAX.default_value();
    for (class, name, stop) in [(ActionClass::Light, "light1", STEP_STOP_SLASH.default_value()), (ActionClass::Heavy, "heavy1", STEP_STOP_CHOP.default_value())] {
        let spec = &real.sheet.moves.moves[&real.sheet.rule_key(name)];
        let strike = spec.slots[0].key;
        let window = real
            .sheet
            .slots
            .iter()
            .filter(|(slot, _)| SlotKey::of(slot) == strike)
            .flat_map(|(_, info)| &info.windows)
            .find_map(|w| matches!(w.kind, WindowKind::Step { .. }).then(|| ClockTime(w.end.0 - w.start.0).secs()))
            .expect("the strike slot carries its Step window");
        let cap = max / window;
        // The longsword's own reach where that is nearer (BG-455).
        let stop = held_stop(&real, name).map_or(stop, |h| h.min(stop));
        for (far, gap) in [(stop + 0.3, 0.3), (2.5, max)] {
            let s = &run(&real, class, far, false, true, 0.0)[0];
            // The distance when the step ended (the defender's own hit reaction moves it afterwards).
            let end = s.steps.last().map_or(far, |x| x.3);
            println!(
                "BG-123 {name} from {far:.2} m (stop {stop} m): travel {:.3} m (gap {gap:.3}), {end:.3} m away when the step ends, peak {:.2} m/s (cap {cap:.2}: {max} m over {window:.3} s), contact {:?}",
                s.travel, s.peak, s.contact
            );
            assert_eq!(s.mov, name);
            assert!(s.travel <= gap + 1e-3, "{name} from {far}: travel {} m past {gap} m", s.travel);
            assert!(end >= stop - 1e-3, "{name} from {far}: ends {end} m away, inside its stop");
            assert!(s.peak <= cap + 1e-3, "{name} from {far}: peak {} m/s over the cap {cap} m/s", s.peak);
            assert!(s.travel >= 0.75 * gap, "{name} from {far}: travel {} of {gap} m", s.travel);
            if far < 2.0 {
                assert!(s.contact.is_some(), "{name} from {far}: the swing lands after its step");
            }
        }
        let near = &run(&real, class, stop - 0.1, false, true, 0.0)[0];
        assert!(near.travel < 1e-4, "{name} inside its stop: travel {} m", near.travel);
    }
    let partner = run(&real, ActionClass::Light, 1.8, true, false, 0.2);
    assert!(!partner.is_empty() && partner.iter().all(|s| s.travel < 1e-4), "no target, no step");
}

/// Where the step of `mov` ends for the blade in the hand: its measured reach less `combat.step.reach_inset_m`.
fn held_stop(real: &Real, mov: &str) -> Option<f32> {
    let params = mw_player_bevy::feel::mover_params();
    let tracks = sockets(real);
    let spec = &real.sheet.moves.moves[&real.sheet.rule_key(mov)];
    let reach = sf_combat::npc::blade_reach(spec, &tracks, &real.sheet.weapon, &HurtShape::from_capsule(params.radius, params.height), tracks.limbs(real.sheet.key))?;
    Some(reach - sf_combat::lock::STEP_INSET_M.default_value())
}

/// BG-455: the player's opening swings land with a short blade too, from where the step can carry it (0.05 m less than
/// `step.max_m` beyond the blade's own stop). Before, the step ended at a longsword's distance and a dagger met nobody.
#[test]
fn a_short_blade_steps_to_where_it_lands() {
    use mw_combat::windows::STEP_MAX;
    let (Some(mut real), Some(content)) = (load(), mw_testkit::vanilla()) else { return };
    let sheet = real.sheet.weapon;
    for id in ["chitin dagger", "iron shortsword"] {
        let (_, blade) = sword_blade(&content.vfs, &content.db, id, sheet).expect("its blade fits");
        real.sheet.weapon = blade;
        for (class, name) in [(ActionClass::Light, "light1"), (ActionClass::Heavy, "heavy1")] {
            let stop = held_stop(&real, name).expect("a blade's reach");
            for from in [stop - 0.05, stop + 0.15, stop + STEP_MAX.default_value() - 0.05] {
                let s = &run(&real, class, from, false, true, 0.0)[0];
                println!("BG-455 {id} {name} from {from:.2} m (stop {stop:.2}): travel {:.2} m, contact {:?}, {:+.0} mm", s.travel, s.contact, s.gap_window * 1000.0);
                assert!(s.contact.is_some(), "{id} {name} from {from:.2} m");
            }
        }
    }
}

/// BG-123: how far each sword attack lands with no step-in (the attacker has no lock or soft-aim target), the light
/// chain and the heavy pair mashed at fixed distances: per move, the distances (feet to feet, cm) it landed from and
/// missed from. What `mw.combat.clips.step.stop_m` must stay under so a stepped swing lands. Prints.
#[test]
#[ignore = "measurement: BG-123 landing reach per attack without step-in (prints)"]
fn bg123_landing_reach_without_step() {
    let Some(real) = load() else { return };
    let mut table: std::collections::BTreeMap<String, (Vec<u32>, Vec<u32>)> = std::collections::BTreeMap::new();
    for cm in (110..=200).step_by(5) {
        #[allow(clippy::cast_precision_loss)]
        let d = cm as f32 / 100.0;
        for class in [ActionClass::Light, ActionClass::Heavy] {
            for s in run(&real, class, d, true, false, 1.5) {
                let e = table.entry(s.mov.clone()).or_default();
                if s.contact.is_some() { e.0.push(cm) } else { e.1.push(cm) }
            }
        }
    }
    for (mov, (landed, missed)) in &table {
        println!("BG-123 reach {mov}: landed from {landed:?} cm, missed from {missed:?} cm");
    }
}

/// BG-454: from how far each held blade lands on a standing body, per attack, beside the reach a fighter counts on
/// (`sf_combat::npc::blade_reach` less `combat.npc.pick.reach_inset_m`): a move is chosen up to that
/// distance, so it must land there.
#[test]
#[ignore = "measurement: BG-454 where swings land against the measured reach, dagger to longsword (prints)"]
fn bg454_where_each_blade_lands() {
    let (Some(mut real), Some(content)) = (load(), mw_testkit::vanilla()) else { return };
    let params = mw_player_bevy::feel::mover_params();
    let hurt = HurtShape::from_capsule(params.radius, params.height);
    let inset = sf_combat::npc::REACH_INSET_M.default_value();
    let sheet = real.sheet.weapon;
    for id in ["chitin dagger", "iron shortsword", "iron longsword"] {
        let Some((_, blade)) = sword_blade(&content.vfs, &content.db, id, sheet) else {
            println!("BG-454 {id}: no blade fit, the sheet's stays");
            continue;
        };
        real.sheet.weapon = blade;
        let mut table: std::collections::BTreeMap<String, (Vec<u32>, Vec<u32>)> = std::collections::BTreeMap::new();
        for cm in (40..=180).step_by(10) {
            #[allow(clippy::cast_precision_loss)]
            let d = cm as f32 / 100.0;
            for class in [ActionClass::Light, ActionClass::Heavy] {
                for s in run(&real, class, d, true, false, 1.5) {
                    let e = table.entry(s.mov.clone()).or_default();
                    if s.contact.is_some() { e.0.push(cm) } else { e.1.push(cm) }
                }
            }
        }
        let tracks = sockets(&real);
        for (mov, (landed, missed)) in &table {
            let spec = &real.sheet.moves.moves[&real.sheet.rule_key(mov)];
            let reach = sf_combat::npc::blade_reach(spec, &tracks, &blade, &hurt, tracks.limbs(real.sheet.key));
            println!("BG-454 {id} (tip {:.2}) {mov}: counts on {:?} m (measured {reach:?}); landed from {landed:?}, missed from {missed:?} cm", blade.tip(), reach.map(|r| r - inset));
        }
    }
}

/// Each attack's blade in its root frame over its move (every 2 ticks, `*` = a hit window open): the clip time, the
/// tip (x, y up, z ahead) and the reach toward a capsule straight ahead (the largest feet-to-feet distance at which a
/// hurt capsule there touches the blade).
fn trajectories(real: &Real) {
    let sockets = sockets(real);
    let p = mw_player_bevy::feel::mover_params();
    let hurt = HurtShape::from_capsule(p.radius, p.height);
    let w = real.sheet.weapon;
    for name in ["light1", "light2", "light3", "heavy1", "heavy2"] {
        let spec = &real.sheet.moves.moves[&real.sheet.rule_key(name)];
        let mut line = String::new();
        let mut t = 0u32;
        while t <= spec.length.0 {
            let ct = ClockTime(t);
            if let Some((slot, clip_t)) = spec.slot_at(ct)
                && let Some(track) = sockets.socket(slot)
            {
                let (a, b) = (track.point(clip_t, w.a), track.point(clip_t, w.b));
                let reach = (0..300u16).rev().map(|cm| f32::from(cm) / 100.0).find(|&d| hurt_gap(&hurt, Vec3::new(0.0, 0.0, d), std::f32::consts::PI, a, b, w.radius) <= 0.0);
                let open = spec.hits.iter().any(|h| h.start <= ct && ct <= h.end);
                line.push_str(&format!(
                    " [{:>2}{} c{:.2} tip({:+.2},{:.2},{:+.2}) r{}]",
                    t / 1000,
                    if open { "*" } else { " " },
                    clip_t,
                    b.x,
                    b.y,
                    b.z,
                    reach.map_or_else(|| "--".to_owned(), |r| format!("{r:.2}"))
                ));
            }
            t += 2000;
        }
        let spans: Vec<(u32, u32)> = spec.slots.iter().map(|s| (s.start.0 / 1000, s.len.0 / 1000)).collect();
        println!("BG-124 trajectory {name} slots {spans:?}:{line}");
    }
}

/// The sparring sword's mesh in its own frame (what the game mounts on `Weapon Bone`): its bounds and its farthest
/// vertex (the tip), against the sheet's blade segment in socket space.
#[test]
#[ignore = "measurement: BG-124 the sword mesh's blade axis (prints)"]
fn bg124_the_sword_mesh_against_the_sheet_segment() {
    use sf_records::RecordId;
    let Some(content) = mw_testkit::vanilla() else { return };
    let (vfs, db) = (&content.vfs, &content.db);
    let weapon = db.get::<tes3::esp::Weapon>(&RecordId::new("iron longsword")).expect("the sparring sword");
    let path = sf_vfs::VfsPath::new(&format!("meshes\\{}", weapon.mesh)).unwrap();
    let model = mw_nif::load(&vfs.read(&path).expect("the mesh reads")).expect("the mesh parses");
    let world = mw_nif::world_transforms(&model);
    let mut tip = (Vec3::ZERO, 0.0f32);
    for (node, t) in model.nodes.iter().zip(&world) {
        if let Some(m) = node.mesh {
            for p in &model.meshes[m].positions {
                let p = Vec3::from_array(t.transform_point3(mw_nif::glam::Vec3::from_array(*p)).to_array());
                if p.length() > tip.1 {
                    tip = (p, p.length());
                }
            }
        }
    }
    println!(
        "BG-124 sword {}: root {:?}, bounds {:?}, tip {:?} ({:.3} m); sheet segment {:?}",
        weapon.mesh,
        model.root_transform,
        mw_nif::visible_bounds(&model),
        tip.0,
        tip.1,
        mw_combat::parse_sheet(&mw_combat::SWORD_1H).map(|d| d.weapon).ok()
    );
}

/// A one-handed sword record's held item (the game's `held_items` path: model and drawn mount offset) and its blade
/// refitted from the sheet's (BG-136). `None` without the record or its model.
fn sword_blade(vfs: &sf_vfs::Vfs, db: &sf_records::RecordDb, id: &str, sheet: sf_combat::WeaponShape) -> Option<(sf_character::HeldItem, sf_combat::WeaponShape)> {
    let weapon = db.get::<tes3::esp::Weapon>(&sf_records::RecordId::new(id))?;
    let path = sf_vfs::VfsPath::new(&format!("meshes\\{}", weapon.mesh)).ok()?;
    let model = mw_nif::load(&vfs.read(&path).ok()?).ok()?;
    let probed = mw_actors::PartModel::of(&model);
    let offset = mw_actors::held::mount_offset(probed.root, probed.bone_offset);
    let item = sf_character::HeldItem {
        item: sf_records::RecordId::new(id),
        model: path,
        hand: sf_character::Hand::Main,
        drawn: Some(sf_character::Mount { socket: "Weapon Bone".into(), offset }),
        sheathed: None,
        light: None,
    };
    let points = |h: &sf_character::HeldItem| -> Option<Vec<Vec3>> {
        let mount = h.drawn.as_ref()?.offset;
        Some(mw_actors::held::model_points(&model).into_iter().map(|p| mount.transform_point3(p)).collect())
    };
    let (blade, fitted) = mw_player_bevy::combat::held_blade(sheet, std::slice::from_ref(&item), points);
    fitted.map(|_| (item, blade))
}

/// BG-136 on the real install (skips without one): each sword's blade is the sheet's segment refitted to its own mesh
/// along `Weapon Bone` -Z. The iron longsword (what the sheet was measured on) keeps the sheet's reach within 1 cm; a
/// short sword reaches less, a claymore more (measured: shortsword 0.55, saber 0.80, broadsword 0.78, longsword 0.85,
/// claymore 1.27 m).
#[test]
fn held_swords_fit_their_own_blades() {
    let Some(content) = mw_testkit::vanilla() else { return };
    let (vfs, db) = (&content.vfs, &content.db);
    let sheet = mw_combat::parse_sheet(&mw_combat::SWORD_1H).expect("sword sheet").weapon;
    let sheet = sf_combat::WeaponShape { a: Vec3::from(sheet.segment.0), b: Vec3::from(sheet.segment.1), radius: sheet.radius };
    let mut tips = Vec::new();
    for id in ["iron shortsword", "iron saber", "iron longsword", "iron broadsword", "iron claymore"] {
        let (item, blade) = sword_blade(vfs, db, id, sheet).unwrap_or_else(|| panic!("{id}: no blade fit"));
        println!("BG-136 {id} ({}): a {:?} b {:?} tip {:.3} m", item.model, blade.a, blade.b, blade.tip());
        assert_eq!((blade.a, blade.radius), (sheet.a, sheet.radius), "{id}: near end and radius stay the sheet's");
        assert!(blade.b.x.abs() < 1e-4 && blade.b.y.abs() < 1e-4 && blade.b.z < 0.0, "{id}: along -Z");
        tips.push((id, blade.tip()));
    }
    let tip = |id: &str| tips.iter().find(|t| t.0 == id).unwrap().1;
    assert!((tip("iron longsword") - sheet.tip()).abs() < 0.01, "{tips:?}");
    assert!(tip("iron shortsword") < tip("iron longsword") - 0.1, "{tips:?}");
    assert!(tip("iron claymore") > tip("iron longsword") + 0.1, "{tips:?}");
}

#[derive(Resource, Default)]
struct StepClock {
    start: Option<std::time::Instant>,
    us: Vec<f64>,
}

fn step_clock_start(mut c: ResMut<StepClock>) {
    c.start = Some(std::time::Instant::now());
}

fn step_clock_end(mut c: ResMut<StepClock>) {
    if let Some(s) = c.start.take() {
        c.us.push(s.elapsed().as_secs_f64() * 1e6);
    }
}

/// character-shapes.md "Budget and measurement" (S5): the combat step's cost with 20 fighters (10 pairs 5 m apart,
/// each attacker mashing light at its partner 1.2 m away), per-limb hurt shapes vs the capsule, on the real rig and
/// clips. Prints the median and worst step µs per tick (High's budget for all shape work: 0.3 ms).
#[test]
#[ignore = "measurement: combat step cost with per-limb hurt shapes, 20 fighters (prints)"]
fn measure_limb_sweep_cost() {
    let Some(real) = load() else { return };
    for limbs in [true, false] {
        let mut app = app(&real);
        if !limbs {
            let bone = mw_combat::WEAPON_BONES.iter().find_map(|b| real.skeleton.find(b)).expect("a weapon joint");
            let slots = real.clips.slots.iter().filter(|c| real.sheet.slots.iter().any(|(s, _)| *s == c.slot));
            app.world_mut().resource_mut::<CombatData>().sockets = sf_combat_bevy::socket_tracks(&real.skeleton, bone, slots.map(|c| (SlotKey::of(&c.slot), &*c.clip)));
        }
        app.init_resource::<StepClock>()
            .add_systems(FixedUpdate, step_clock_start.in_set(CombatSystems::Stats))
            .add_systems(FixedUpdate, step_clock_end.in_set(CombatSystems::Apply));
        let from = app.world().resource::<ActionTick>().0.0 + 30;
        for i in 0..10u64 {
            #[allow(clippy::cast_precision_loss)]
            let x = i as f32 * 5.0;
            let a = spawn(&mut app, &real, 1 + 2 * i, Vec3::new(x, 0.0, 0.0), 0.0, false);
            let d = spawn(&mut app, &real, 2 + 2 * i, Vec3::new(x, 0.0, 1.2), std::f32::consts::PI, false);
            app.world_mut().entity_mut(a).insert(Script { presses: Some(Presses { class: ActionClass::Light, from, until: from + 600, every: 6 }), face_view: false, other: d });
            app.world_mut().entity_mut(d).insert(Script { presses: None, face_view: false, other: a });
        }
        for _ in 0..660 {
            app.update();
        }
        let mut us = app.world().resource::<StepClock>().us.clone();
        us.drain(..us.len().min(30));
        us.sort_by(f64::total_cmp);
        let landed = app.world().resource::<Log>().samples.values().flatten().filter(|s| s.contact).count();
        println!(
            "S5 cost {}: combat step median {:.1} µs, p99 {:.1} µs, worst {:.1} µs over {} ticks (20 fighters, 10 swinging; {landed} contact ticks)",
            if limbs { "limbs" } else { "capsule" },
            us[us.len() / 2],
            us[us.len() * 99 / 100],
            us[us.len() - 1],
            us.len()
        );
    }
}
