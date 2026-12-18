//! Creature fighters (C6f; combat-adapter.md "Creature fighters: design"): a creature walker the AI engaged (or one near a
//! drawn weapon) fights with the attacks its own rig plays.
//!
//! - **One sheet per skeleton**, built the first time a creature of it is promoted ([`RigHost::sheet_for`]) from the
//!   walker's own [`AnimAsset`]: the template `combat/movesets/creature.ron` cut to the rig's graph clips
//!   (`sf_combat::rig::for_rig`), each attack cooked from its clip's own `Start`/`Hit`/`Stop` keys
//!   (`mw_combat::creature::build_rig_sheet`), the strike volume on the joint that moves furthest to the hit
//!   (`sf_combat_bevy::strike::strike_joint`), the tactics from the species file or generated from the clips' root
//!   travel. Content is data: the template, a species' `combat/creatures/<skeleton>.ron`.
//! - **Registered live** in one system: the moveset and socket tracks in `CombatData`, the tactics in `TacticsBook`, the
//!   slot names in `AvatarSlots`, and the action rules rebuilt with every rig's sheet ([`RigRules`]; `retune_sheet`
//!   keeps them).
//! - **Routes**: the `Rig` route (the rig plays `Attack1..N`) and the `Target` route (nothing to swing: a sheet of its
//!   reactions only, so it is struck, reacts and dies but never attacks) are built; a weapon creature (it fights with its
//!   own attacks meanwhile) and a `HandToHand` one stay unpromoted (logged once per skeleton), as does any rig whose sheet
//!   fails (a bad template or species file): skipped, never a panic.
//!
//! Left: the Weapon and Fist routes, damage from the record's `Attack[n]` (C13), wall stagger at run time, boss phases,
//! hurt limbs (the capsule until then), a per-species strike radius.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::prelude::*;
use mw_combat::creature::{AttackClip, CreatureRig, CreatureSheet, RigMove, build_rig_sheet, cook_attack_clip, route, tactics_for};
use mw_combat::windows::{CreatureKeys, WindowParams};
use sf_action::SlotKey;
use sf_action_bevy::ActionRules;
use sf_anim::SocketTrack;
use sf_anim_bevy::AnimAsset;
use sf_combat::CompiledSheet;
use sf_combat::npc::Tactics;
use sf_combat_bevy::CombatData;
use sf_combat_bevy::npc::TacticsBook;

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

/// The sheet of each skeleton met so far (`None`: it has none, logged once).
#[derive(Resource, Default)]
pub struct CreatureRigs {
    by_skeleton: HashMap<String, Option<CompiledSheet>>,
}

/// One rig, built and not yet registered.
pub struct RigBuild {
    pub sheet: CompiledSheet,
    pub clips: Vec<SlotClip>,
    pub tactics: Tactics,
    pub sockets: Vec<(SlotKey, SocketTrack)>,
    /// `(action slot, graph clip, clip seconds)`.
    pub names: Vec<(String, String, f32)>,
    pub notes: Vec<String>,
}

/// The rig sheet of one skeleton (module docs).
///
/// # Errors
/// Why the rig has no sheet: its route, a template that doesn't parse or compile, or no move that survives.
pub fn build_rig(skeleton_name: &str, asset: &AnimAsset, files: &PlayerFiles, params: &WindowParams, lunge_m: f32) -> Result<RigBuild, String> {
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
        let Some(joint) = sf_combat_bevy::strike::strike_joint(&asset.skeleton, clip, at) else {
            notes.push(format!("{id}: {slot} has no strike joint"));
            continue;
        };
        let track = sf_anim::sample_socket_track(&asset.skeleton, clip, joint, hz);
        // Its reach for the picker (combat-npc.md "Baked reach"): the strike volume over the hit window, the startup turn.
        if let Some(spec) = sheet.moves.moves.get(&sheet.rule_key(&mv.key))
            && let (Some(a), Some(b)) = (spec.hits.iter().map(|h| h.start).min(), spec.hits.iter().map(|h| h.end).max())
        {
            let (a, b) = (a.secs(), b.secs().max(a.secs()));
            let w = &sheet.weapon;
            let samples = (0..=HIT_SAMPLES).map(|i| a + (b - a) * f32::from(i) / f32::from(HIT_SAMPLES));
            let points: Vec<_> = samples.flat_map(|t| [track.point(t, w.a), track.point(t, w.b)]).collect();
            let g = sf_combat::npc::MoveGeometry::measure(mv.travel_m, points, w.radius, template.defaults.turn * a);
            (mv.sweep_m, mv.arc_deg) = (g.sweep_m, g.arc_deg);
        }
        sockets.push((SlotKey::of(slot), track));
    }
    let tactics = tactics_for(&id, &moves, lunge_m, files.creature_tactics.get(&id).map(String::as_str)).map_err(|e| format!("tactics {id}: {e}"))?;
    Ok(RigBuild { sheet, clips, tactics, sockets, names, notes })
}

/// Points sampled across a hit window to measure a strike's reach (the ends included).
// tunables: const (sampling density of a load-time measurement; the socket track itself is at the tick rate)
const HIT_SAMPLES: u8 = 8;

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
    tuning: Option<Res<'w, CombatTuning>>,
}

impl RigHost<'_> {
    /// The sheet a creature of `skeleton` fights with, built and registered on first use; `None`: it has none.
    pub fn sheet_for(&mut self, skeleton: &str, asset: &AnimAsset) -> Option<CompiledSheet> {
        if let Some(known) = self.rigs.by_skeleton.get(skeleton) {
            return known.clone();
        }
        let built = self.register(skeleton, asset);
        self.rigs.by_skeleton.insert(skeleton.to_owned(), built.clone());
        built
    }

    fn register(&mut self, skeleton: &str, asset: &AnimAsset) -> Option<CompiledSheet> {
        let (Some(clips), Some(data), Some(book), Some(rules)) = (self.clips.as_deref(), self.data.as_deref_mut(), self.book.as_deref_mut(), self.rules.as_deref_mut()) else {
            return None;
        };
        let tuning = self.tuning.as_deref().copied().unwrap_or_default();
        let build = match build_rig(skeleton, asset, &clips.0.files, &tuning.cook_params(), tuning.lunge_m) {
            Ok(b) => b,
            Err(why) => {
                info!("combat: creature {skeleton} is no fighter: {why}");
                return None;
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
        book.insert(&sheet, build.tactics);
        if let Some(avatar) = self.avatar.as_deref_mut() {
            for (slot, clip, secs) in &build.names {
                avatar.with_clip(slot, clip, *secs);
            }
        }
        self.rig_rules.sheets.push(sheet.clone());
        self.rig_rules.clips.extend(build.clips);
        let all: Vec<SlotClip> = clips.0.slots.iter().chain(&self.rig_rules.clips).cloned().collect();
        *rules = rules_with_rigs(&clips.0.files, &all, self.player.as_deref().and_then(|p| p.sheet.as_ref()), &self.rig_rules.sheets);
        info!("combat: creature {skeleton} fights: sheet {} with {} moves", sheet.id, sheet.moves.moves.len());
        Some(sheet)
    }
}
