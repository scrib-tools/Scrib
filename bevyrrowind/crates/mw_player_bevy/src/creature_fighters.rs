//! Creature fighters (C6f; combat-adapter.md "Creature fighters: design"): a creature walker the AI engaged (or one near a
//! drawn weapon, so the player can strike it) fights with the attacks its own rig plays.
//!
//! - **One sheet per skeleton**, built off the frame ([`start_rig_builds`], an `AsyncComputeTaskPool` task) as soon as a
//!   creature walker of it is in the world with its animation asset, never inside the fixed tick: from the walker's own
//!   [`AnimAsset`], the template `combat/movesets/creature.ron` cut to the rig's graph clips (`sf_combat::rig::for_rig`),
//!   each attack cooked from its clip's own `Start`/`Hit`/`Stop` keys (`mw_combat::creature::build_rig_sheet`), the
//!   strike volume on the joint that moves most ahead of the body to the hit (`sf_combat_bevy::strike::measure_strike`), the tactics
//!   from the species file or generated from the clips' root travel. Content is data: the template, a species'
//!   `combat/creatures/<skeleton>.ron`.
//! - **Registered** when its task ends ([`finish_rig_builds`], `Update`): the moveset and socket tracks in `CombatData`,
//!   the tactics in `TacticsBook`, the slot names in `AvatarSlots`, and the action rules rebuilt once for every rig that
//!   finished that frame ([`RigRules`]; `retune_sheet` keeps them). Only then is the skeleton ready
//!   ([`CreatureRigs::ready`]): `npc_fighters::promote` promotes a creature of a ready skeleton and waits otherwise.
//! - **Routes**: the `Rig` route (the rig plays `Attack1..N`) and the `Target` route (nothing to swing: a sheet of its
//!   reactions only, so it is struck, reacts and dies but never attacks) are built; a weapon creature (it fights with its
//!   own attacks meanwhile) and a `HandToHand` one stay unpromoted (logged once per skeleton), as does any rig whose sheet
//!   fails (a bad template or species file): skipped, never a panic.
//!
//! Left: the Weapon and Fist routes, damage from the record's `Attack[n]` (C13), wall stagger at run time, boss phases,
//! hurt limbs (the capsule until then), a per-species strike radius; the rules rebuild on registration is still on the
//! main thread (once per new skeleton).

use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::entity::EntityHashSet;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::prelude::*;
use bevy_tasks::futures::check_ready;
use bevy_tasks::{AsyncComputeTaskPool, Task, TaskPool};
use mw_actors::{CREATURE_KIND, LEVELED_CREATURE_KIND};
use mw_walkers_bevy::physics::Dead;
use mw_combat::creature::{AttackClip, CreatureRig, CreatureSheet, RigMove, build_rig_sheet, cook_attack_clip, route, tactics_for};
use mw_combat::windows::{CreatureKeys, WindowParams};
use sf_action::SlotKey;
use sf_action_bevy::ActionRules;
use sf_anim::{JointTracks, SocketTrack};
use sf_anim_bevy::{AnimAsset, Animator};
use sf_character_bevy::{Character, CharacterBody};
use sf_combat::{CompiledSheet, HurtSet};
use sf_combat::npc::Tactics;
use sf_combat_bevy::CombatData;
use sf_combat_bevy::npc::TacticsBook;
use sf_controller_bevy::Mover;
use sf_physics_bevy::RagdollSource;
use sf_physics_bevy::sf_ragdoll::RagdollDef;

use crate::avatar::AvatarSlots;
use crate::combat::{CombatTuning, PlayerCombat, SheetClips};
use crate::{PlayerFiles, SlotClip, rules_with_rigs};

/// Every built rig's cooked sheet and the slot clips (root tracks) its rules need: what [`rules_with_rigs`] adds to the
/// player's. Rebuilt into `ActionRules` whenever a rig joins and by `retune_sheet`.
#[derive(Resource, Clone, Default)]
pub struct RigRules {
    pub sheets: Vec<CompiledSheet>,
    pub clips: Vec<SlotClip>,
}

/// Where one skeleton's rig sheet is.
enum RigState {
    /// Being built off the frame.
    Building(Task<Result<RigBuild, String>>),
    /// Built and registered: its creatures can be promoted.
    Ready(Box<CompiledSheet>),
    /// It has none (logged once).
    None,
}

/// The rig sheet of each skeleton met so far (module docs).
#[derive(Resource, Default)]
pub struct CreatureRigs {
    by_skeleton: HashMap<String, RigState>,
}

impl CreatureRigs {
    /// The registered sheet creatures of `skeleton` fight with; `None`: not built yet, or it has none.
    pub fn ready(&self, skeleton: &str) -> Option<&CompiledSheet> {
        match self.by_skeleton.get(skeleton) {
            Some(RigState::Ready(sheet)) => Some(&**sheet),
            _ => None,
        }
    }

    /// Its sheet is still being built.
    pub fn building(&self, skeleton: &str) -> bool {
        matches!(self.by_skeleton.get(skeleton), Some(RigState::Building(_)))
    }

    /// Tests: `skeleton`'s build is `task` (one that never ends holds it unbuilt).
    #[cfg(test)]
    pub(crate) fn hold(&mut self, skeleton: &str, task: Task<Result<RigBuild, String>>) {
        self.by_skeleton.insert(skeleton.to_owned(), RigState::Building(task));
    }
}

/// One rig, built and not yet registered.
pub struct RigBuild {
    pub sheet: CompiledSheet,
    pub clips: Vec<SlotClip>,
    pub tactics: Tactics,
    pub sockets: Vec<(SlotKey, SocketTrack)>,
    /// Its per-limb hurt shapes with each slot's joint tracks; `None`: its skeleton has no ragdoll, the capsule stands in.
    pub limbs: Option<(HurtSet, Vec<(SlotKey, JointTracks)>)>,
    /// `(action slot, graph clip, clip seconds)`.
    pub names: Vec<(String, String, f32)>,
    pub notes: Vec<String>,
}

/// The rig sheet of one skeleton (module docs).
///
/// # Errors
/// Why the rig has no sheet: its route, a template that doesn't parse or compile, or no move that survives.
pub fn build_rig(skeleton_name: &str, asset: &AnimAsset, files: &PlayerFiles, ragdoll: Option<&RagdollDef>, params: &WindowParams, lunge_m: f32) -> Result<RigBuild, String> {
    let graph = &asset.graph;
    let clip_of = |name: &str| graph.slot_clip(name).and_then(|i| asset.clips.get(usize::from(i)));
    let groups: Vec<&str> = graph.slot_clips.iter().map(|(n, _)| n.split('@').next().unwrap_or(n)).collect();
    let target_only = match route(&CreatureRig { groups: &groups, weapon_flag: false, biped: false, weapon_group: None }) {
        CreatureSheet::Rig { .. } => false,
        CreatureSheet::Target => true,
        other => return Err(format!("route {other:?}: not built yet")),
    };
    let id = skeleton_name.to_ascii_lowercase();
    let template = sf_combat::SheetDef::from_ron(&files.creature_sheet).map_err(|e| format!("creature template: {e}"))?;
    let hit_s = |c: &sf_anim::Clip| c.events.iter().find(|e| e.name == mw_anim::events::ATTACK_HIT).map(|e| e.time);
    let attack = |name: &str, turn: f32| -> Option<AttackClip> {
        let clip = clip_of(name)?;
        let keys = CreatureKeys { start: 0.0, stop: clip.duration, hit: hit_s(clip) };
        let at = keys.hit.unwrap_or(clip.duration * params.creature_hit_frac);
        let travel = clip.root_at(at).0;
        Some(cook_attack_clip(&keys, bevy_math::Vec2::new(travel.x, travel.z).length(), turn, params))
    };
    let rs = build_rig_sheet(&template, &id, &|c| clip_of(c).is_some(), &attack);
    if rs.moves.is_empty() && !target_only {
        return Err(format!("no attack move survives ({:?})", rs.notes));
    }
    let len = |slot: &str| rs.bound.iter().find(|(s, _)| s == slot).and_then(|(_, c)| clip_of(c)).map(|c| c.duration);
    let sheet = sf_combat::compile(&rs.def, &len).map_err(|e| format!("{:?}", e.iter().map(|e| e.message.clone()).collect::<Vec<_>>()))?;
    let mut notes = rs.notes.clone();
    notes.extend(sheet.warnings.iter().cloned());
    let mut clips = Vec::new();
    let mut names = Vec::new();
    for (slot, name) in &rs.bound {
        let Some(clip) = clip_of(name) else { continue };
        names.push((slot.clone(), name.clone(), clip.duration));
        clips.push(SlotClip { slot: slot.clone(), clip: Arc::clone(clip) });
    }
    // The strike joint of each kept attack, sampled at the tick rate.
    #[allow(clippy::cast_precision_loss)]
    let hz = sf_action::TICK_HZ as f32;
    let mut sockets = Vec::new();
    let mut moves: Vec<RigMove> = rs.moves.clone();
    for mv in &mut moves {
        let Some(slot) = rs.def.moves.get(&mv.key).and_then(|m| m.slots.first()) else { continue };
        let Some(clip) = rs.bound.iter().find(|(s, _)| s == slot).and_then(|(_, c)| clip_of(c)) else { continue };
        let at = hit_s(clip).unwrap_or(clip.duration * params.creature_hit_frac);
        // Its reach for the picker (combat-npc.md "Baked reach"): the strike volume over the hit window, the startup turn.
        let window = sheet.moves.moves.get(&sheet.rule_key(&mv.key)).and_then(|spec| {
            let (a, b) = (spec.hits.iter().map(|h| h.start).min()?, spec.hits.iter().map(|h| h.end).max()?);
            Some((a.secs(), b.secs().max(a.secs())))
        });
        let w = &sheet.weapon;
        let Some(strike) = sf_combat_bevy::strike::measure_strike(&asset.skeleton, clip, &sf_combat_bevy::strike::StrikeSpec { hit_s: at, window, segment: (w.a, w.b), radius_m: w.radius, target_m: sf_controller::MoverParams::default().radius, travel_m: mv.travel_m, turn_deg_per_s: template.defaults.turn, hz }) else {
            notes.push(format!("{id}: {slot} has no strike joint"));
            continue;
        };
        if let Some(g) = strike.geometry {
            (mv.sweep_m, mv.arc_deg) = (g.sweep_m, g.arc_deg);
        } else {
            notes.push(format!("{id}: {slot} lands nowhere ahead of it ({} strikes), so it is not used", asset.skeleton.name(strike.joint)));
        }
        let track = strike.track;
        sockets.push((SlotKey::of(slot), track));
    }
    // An attack that lands nowhere ahead is never picked: the fighter would close in for it and hit nobody.
    if moves.iter().any(|m| m.sweep_m > 0.0) {
        moves.retain(|m| m.sweep_m > 0.0);
    }
    let tactics = tactics_for(&id, &moves, lunge_m, files.creature_tactics.get(&id).map(String::as_str)).map_err(|e| format!("tactics {id}: {e}"))?;
    let limbs = ragdoll.map(|ragdoll| {
        // An attack starts from the stance: its first frame is how the creature stands and walks up.
        let stance = rs.moves.first().and_then(|m| rs.def.moves.get(&m.key)?.slots.first()).and_then(|s| clips.iter().find(|c| c.slot == *s)).or(clips.first());
        let set = crate::combat::rig_limbs(&asset.skeleton, ragdoll, stance.map(|c| &*c.clip));
        let joints: Vec<usize> = set.joints.iter().map(|&j| usize::from(j)).collect();
        let tracks = clips.iter().map(|c| (SlotKey::of(&c.slot), sf_anim::sample_joint_tracks(&asset.skeleton, &c.clip, &joints, hz))).collect();
        (set, tracks)
    });
    Ok(RigBuild { sheet, clips, tactics, sockets, limbs, names, notes })
}

/// A walker [`start_rig_builds`] has to look at: it came, got another record or body (a swap writes it in place), or walks again.
type Arrived = Or<(Changed<Character>, Changed<CharacterBody>, Added<Mover>)>;

/// How many walkers [`start_rig_builds`] looked at.
#[cfg(test)]
#[derive(Resource, Default)]
pub(crate) struct RigLooks(pub(crate) usize);

/// A creature walker in the world whose skeleton has no build yet: its rig sheet starts building off the frame. Each
/// walker is looked at when it arrives and then waits in `pending` only while its animator is missing.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity, clippy::too_many_arguments)] // system parameters
pub(crate) fn start_rig_builds(
    mut rigs: ResMut<CreatureRigs>,
    clips: Option<Res<SheetClips>>,
    tuning: Option<Res<CombatTuning>>,
    ragdolls: Option<Res<RagdollSource>>,
    walkers: Query<(Entity, &Character, &CharacterBody), (With<Mover>, Without<Dead>)>,
    animators: Query<&Animator>,
    arrived: Query<Entity, (With<CharacterBody>, With<Mover>, Without<Dead>, Arrived)>,
    mut pending: Local<EntityHashSet>,
    #[cfg(test)] mut looks: Option<ResMut<RigLooks>>,
) {
    let Some(clips) = clips else { return };
    // Whoever came before the clips was never looked at.
    if clips.is_added() {
        pending.extend(walkers.iter().map(|(root, ..)| root));
    }
    pending.extend(&arrived);
    pending.retain(|&root| {
        #[cfg(test)]
        if let Some(n) = &mut looks {
            n.0 += 1;
        }
        let Ok((_, character, body)) = walkers.get(root) else { return false };
        let creature = matches!(character, Character::Record { kind, .. } if [CREATURE_KIND, LEVELED_CREATURE_KIND].contains(&&**kind));
        if !creature || rigs.by_skeleton.contains_key(&body.skeleton) {
            return false;
        }
        let Ok(animator) = animators.get(body.body) else { return true };
        let (skeleton, asset, files) = (body.skeleton.clone(), Arc::clone(&animator.asset), Arc::clone(&clips.0.files));
        let tuning = tuning.as_deref().copied().unwrap_or_default();
        let (params, lunge_m) = (tuning.cook_params(), tuning.lunge_m);
        let ragdolls = ragdolls.as_deref().filter(|_| tuning.creature_limbs).cloned();
        let pool = AsyncComputeTaskPool::get_or_init(TaskPool::default);
        let task = {
            let skeleton = skeleton.clone();
            pool.spawn(async move {
                let ragdoll = ragdolls.and_then(|r| (r.0)(&skeleton));
                build_rig(&skeleton, &asset, &files, ragdoll.as_deref(), &params, lunge_m)
            })
        };
        rigs.by_skeleton.insert(skeleton, RigState::Building(task));
        false
    });
}

/// What registering a rig touches (module docs).
#[derive(SystemParam)]
pub struct RigHost<'w> {
    rigs: ResMut<'w, CreatureRigs>,
    rig_rules: ResMut<'w, RigRules>,
    data: Option<ResMut<'w, CombatData>>,
    book: Option<ResMut<'w, TacticsBook>>,
    avatar: Option<ResMut<'w, AvatarSlots>>,
    rules: Option<ResMut<'w, ActionRules>>,
    clips: Option<Res<'w, SheetClips>>,
    player: Option<Res<'w, PlayerCombat>>,
}

/// The builds that ended this frame are registered, then the action rules are rebuilt once for all of them.
/// Without one nothing is borrowed mutably: whoever reads the rules' change (`mw_walkers_bevy` `moves`) would else run every frame.
pub(crate) fn finish_rig_builds(mut host: RigHost) {
    let ready = host.clips.is_some() && host.data.is_some() && host.book.is_some() && host.rules.is_some();
    if !ready || !host.rigs.by_skeleton.values().any(|s| matches!(s, RigState::Building(_))) {
        return;
    }
    let mut ended = Vec::new();
    for (skeleton, state) in &mut host.rigs.by_skeleton {
        if let RigState::Building(task) = state
            && let Some(result) = check_ready(task)
        {
            ended.push((skeleton.clone(), result));
        }
    }
    if ended.is_empty() {
        return;
    }
    let RigHost { rigs, rig_rules, data, book, avatar, rules, clips, player } = &mut host;
    let (Some(clips), Some(data), Some(book), Some(rules)) = (clips.as_deref(), data.as_deref_mut(), book.as_deref_mut(), rules.as_mut()) else {
        return;
    };
    let mut joined = false;
    for (skeleton, result) in ended {
        let build = match result {
            Ok(b) => b,
            Err(why) => {
                info!("combat: creature {skeleton} is no fighter: {why}");
                rigs.by_skeleton.insert(skeleton, RigState::None);
                continue;
            }
        };
        for n in &build.notes {
            warn!("combat: creature {n}");
        }
        let sheet = build.sheet.clone();
        data.movesets.insert(sheet.clone());
        for (slot, track) in build.sockets {
            data.sockets.insert(slot, track);
        }
        let limbs = build.limbs.as_ref().map_or(0, |(set, _)| set.limbs.len());
        if let Some((set, tracks)) = build.limbs {
            data.sockets.insert_rig(sheet.key, set, tracks);
        }
        let tactics = build.tactics;
        book.insert(&sheet, tactics.clone());
        if let Some(avatar) = avatar.as_deref_mut() {
            for (slot, clip, secs) in &build.names {
                avatar.with_clip(slot, clip, *secs);
            }
        }
        rig_rules.sheets.push(sheet.clone());
        rig_rules.clips.extend(build.clips);
        let reach: Vec<String> = tactics.rows.iter().map(|r| r.reach.map_or_else(|| r.mov.clone(), |g| format!("{} {:.2} m {:.0} deg", r.mov, g.travel_m + g.sweep_m, g.arc_deg))).collect();
        info!("combat: creature {skeleton} fights: sheet {} with {} moves, {limbs} hurt limbs ({})", sheet.id, sheet.moves.moves.len(), reach.join(", "));
        rigs.by_skeleton.insert(skeleton, RigState::Ready(Box::new(sheet)));
        joined = true;
    }
    if joined {
        let all: Vec<SlotClip> = clips.0.slots.iter().chain(&rig_rules.clips).cloned().collect();
        let mut sheets = player.as_deref().map(PlayerCombat::class_sheets).unwrap_or_default();
        sheets.extend(rig_rules.sheets.iter().cloned());
        **rules = rules_with_rigs(&clips.0.files, &all, player.as_deref().and_then(|p| p.sheet.as_ref()), &sheets);
    }
}

#[cfg(test)]
mod tests {
    use bevy_ecs::system::RunSystemOnce;

    use super::*;

    /// A frame in which no rig ended leaves the shared data unmarked: `mw_walkers_bevy` `moves` gives every walker
    /// its link rules again when `ActionRules` changed, which was every frame.
    #[test]
    fn a_frame_without_a_finished_rig_changes_nothing() {
        let mut world = World::new();
        world.insert_resource(SheetClips(crate::PlayerClips::default()));
        world.insert_resource(crate::rules(&[], None));
        world.init_resource::<CombatData>();
        world.init_resource::<TacticsBook>();
        world.init_resource::<RigRules>();
        world.init_resource::<CreatureRigs>();
        world.resource_mut::<CreatureRigs>().by_skeleton.insert("rat".into(), RigState::None);
        world.clear_trackers();
        world.run_system_once(finish_rig_builds).unwrap();
        assert!(!world.is_resource_changed::<ActionRules>());
        assert!(!world.is_resource_changed::<CombatData>());
        assert!(!world.is_resource_changed::<TacticsBook>());
        assert!(!world.is_resource_changed::<CreatureRigs>());
    }
}
