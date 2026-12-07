//! The gait lab (`view level:gait-lab`, scene `level-gait-lab`; `docs/specs/test-levels.md` "Gait lab", owner check
//! ANIM-20): flat ground and the player in third person, to compare the walk / jog / sprint loops of 2026-12-07
//! (`loco.<gait>.cycle`, BG-38) with the set before them (`loco.before.<gait>.cycle`).
//!
//! Scaffold `GaitLab`: delete this module, `levels/gait-lab{,.kit}.ron`, the scene and the `loco.before.*` slots of
//! `sources.ron` once the owner has judged the new set.
//!
//! Controls: the scene kit (`levels/gait-lab.kit.ron`; quick keys Alt+5 and Alt+6, free in the game's bindings). The
//! scene line names the live set and pace ([`title`]), the kit's toast confirms each press:
//! - **Clips** (`clips`, Alt+5): the new set or the old one, live. The shipped graph plays the new set only; here the
//!   player's own copy of it gets the three old clips as one style class ([`with_before`], animation-style.md "Class
//!   remap"), so a switch keeps the step's phase and blends, and nothing else in the game changes.
//! - **Pace** (`pace`, Alt+6): what moving does, walk, jog or sprint (the keyboard has no walk input). It edits the
//!   tick's command ([`apply_pace`]): the same gaits the stick and the sprint button give.

use std::sync::Arc;

use bevy::prelude::*;
use mw_bake::anim::AnimLibrary;
use mw_bake::sources::AnimSources;
use mw_game_core::player::PlayerBody;
use mw_graphs::build::gaits;
use mw_graphs::sources::{Candidate, SourcesManifest};
use mw_player_bevy::avatar::PlayerFeed;
use sf_action::ActionClass;
use sf_action_bevy::{ActionCharacter, ActionSystems};
use sf_anim::Clip;
use sf_anim::steps::{anim_subject, retarget_subject};
use sf_anim_bevy::{AnimAsset, AnimSystems, Animator};
use sf_anim_graph::{ClipSlot, CompiledClass, CompiledGraph, CompiledStyles, StyleSel};
use sf_bake::ProductKey;
use sf_scenekit_bevy::sf_scenekit::KitValue;
use sf_scenekit_bevy::{ActiveKit, KitAppExt};

/// The level's name: the lab runs in it.
pub const LEVEL: &str = "gait-lab";
/// The kit's action ids.
pub const ACTIONS: [&str; 2] = ["clips", "pace"];
/// The old set: its slots' `<style>` and its style class.
pub const BEFORE: &str = "before";
/// The switch's crossfade, seconds.
// tunables: const (scaffold of a test level)
const BLEND_S: f32 = 0.2;
/// The walk pace's stick, share of the run threshold (a full walk).
// tunables: const (scaffold of a test level)
const WALK_STICK: f32 = 0.99;

/// What moving does in the lab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pace {
    Walk,
    #[default]
    Jog,
    Sprint,
}

impl Pace {
    /// The kit's options, in order.
    pub const ALL: [Self; 3] = [Self::Walk, Self::Jog, Self::Sprint];

    fn name(self) -> &'static str {
        match self {
            Self::Walk => "walk",
            Self::Jog => "jog",
            Self::Sprint => "sprint",
        }
    }
}

/// The lab's switches.
#[derive(Resource, Clone, Debug, Default)]
pub struct GaitLab {
    /// The old set plays.
    pub before: bool,
    pub pace: Pace,
    /// Why the old set can't play (not baked): the line says so and the switch stays on new.
    pub missing: Option<String>,
}

/// A loader of an old set's clip: the candidate of its slot, and the new clip's slot in the player's graph.
type LoadBefore = dyn Fn(&Candidate, &ClipSlot) -> Result<(ProductKey, Clip), String> + Send + Sync;

/// Where the old set's clips come from.
#[derive(Resource, Clone)]
struct BeforeClips(Arc<LoadBefore>);

/// Adds the lab to a level run: the old clips from the bake's `library`.
pub fn add(app: &mut App, library: AnimLibrary) {
    add_from(app, move |old, new| {
        let key = before_key(old, &new.product).ok_or_else(|| format!("{}: no retargeted clip", new.reference))?;
        let clip = library.clip(&key).map_err(|e| e.to_string())?;
        Ok((key, clip))
    });
}

/// [`add`] with the old clips from `load`.
fn add_from(app: &mut App, load: impl Fn(&Candidate, &ClipSlot) -> Result<(ProductKey, Clip), String> + Send + Sync + 'static) {
    app.init_resource::<GaitLab>()
        .insert_resource(BeforeClips(Arc::new(load)))
        .add_systems(FixedUpdate, apply_pace.in_set(ActionSystems::Command))
        .add_systems(Update, show_title)
        .add_systems(PostUpdate, apply_clips.before(AnimSystems::Lod));
    app.kit_action("clips", |world, value| {
        let mut lab = world.resource_mut::<GaitLab>();
        if let Some(why) = &lab.missing {
            return format!("old clips not available: {why}");
        }
        lab.before = value == Some(KitValue::Index(1));
        String::new()
    })
    .kit_value("clips", |world| Some(KitValue::Index(usize::from(world.get_resource::<GaitLab>()?.before))));
    app.kit_action("pace", |world, value| {
        if let Some(KitValue::Index(i)) = value {
            world.resource_mut::<GaitLab>().pace = Pace::ALL[i % Pace::ALL.len()];
        }
        String::new()
    })
    .kit_value("pace", |world| {
        let pace = world.get_resource::<GaitLab>()?.pace;
        Pace::ALL.iter().position(|p| *p == pace).map(KitValue::Index)
    });
}

/// The scene line: the live set and pace.
#[must_use]
pub fn title(lab: &GaitLab) -> String {
    let clips = match (&lab.missing, lab.before) {
        (Some(_), _) => "NEW clips (old ones not baked)",
        (None, true) => "OLD clips",
        (None, false) => "NEW clips",
    };
    format!("Gait lab: {clips}, {}", lab.pace.name())
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn show_title(lab: Res<GaitLab>, kit: Option<ResMut<ActiveKit>>) {
    let Some(mut kit) = kit else { return };
    let line = title(&lab);
    if kit.kit.title != line {
        kit.kit.title = line;
    }
}

/// The tick's command at the lab's pace: the stick's direction kept, its length and the sprint button set.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn apply_pace(lab: Res<GaitLab>, mut players: Query<&mut ActionCharacter, With<PlayerBody>>) {
    for mut character in &mut players {
        let threshold = character.params.run_threshold;
        let command = &mut character.command;
        let Some(dir) = command.stick.try_normalize() else { continue };
        command.stick = dir * if lab.pace == Pace::Walk { threshold * WALK_STICK } else { 1.0 };
        if lab.pace == Pace::Sprint {
            command.buttons.held.insert(ActionClass::Sprint);
        } else {
            command.buttons.held.remove(ActionClass::Sprint);
        }
    }
}

/// Keeps the player's animator on the lab's set: its graph gets the old clips once (again when the avatar is rebuilt
/// or its animation re-baked), then the switch is a style selection.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn apply_clips(mut lab: ResMut<GaitLab>, clips: Res<BeforeClips>, players: Query<&PlayerFeed, With<PlayerBody>>, mut animators: Query<&mut Animator>) {
    for feed in &players {
        let Some(mut animator) = feed.animator.and_then(|e| animators.get_mut(e).ok()) else { continue };
        if class(&animator.asset.graph).is_none() {
            if lab.missing.is_some() {
                continue;
            }
            match with_before(&animator.asset, &*clips.0) {
                Ok(asset) => {
                    info!("gait lab: the old walk, jog and sprint are in the player's graph");
                    animator.rebind(Arc::new(asset));
                }
                Err(e) => {
                    error!("gait lab: no old set: {e}");
                    lab.missing = Some(e);
                    lab.before = false;
                    continue;
                }
            }
        }
        let Some(before) = class(&animator.asset.graph) else { continue };
        // Past the classes: the graph's own clips.
        let active = if lab.before { before } else { u16::MAX };
        let sel = StyleSel { active, identity: u16::MAX };
        if animator.instance.style() != Some(sel) {
            let asset = Arc::clone(&animator.asset);
            animator.instance.set_style(&asset.binding(), sel, BLEND_S);
        }
    }
}

/// The old set's class in `graph`, if it has it.
fn class(graph: &CompiledGraph) -> Option<u16> {
    graph.styles.classes.iter().position(|c| c.name.as_str() == BEFORE).and_then(|i| u16::try_from(i).ok())
}

/// The old clip's `anim.retarget` product, on the skeleton of `new` (the new clip's product).
fn before_key(old: &Candidate, new: &ProductKey) -> Option<ProductKey> {
    let (skeleton, _) = sf_anim::steps::parse_retarget_subject(&new.subject)?;
    let file = AnimSources::virtual_path(&old.source, old.file.as_deref()?);
    Some(ProductKey::new(new.step.clone(), retarget_subject(skeleton, &anim_subject(&file, &file, &old.reference()))))
}

/// `asset` with the old gait clips appended and the class [`BEFORE`] that plays them for the new ones (what
/// `sf_anim_graph` `compile_styled` makes of a style table, for a graph already baked without one).
fn with_before(asset: &AnimAsset, load: &LoadBefore) -> Result<AnimAsset, String> {
    let manifest = SourcesManifest::builtin();
    let candidate = |style: Option<&str>, gait: &str| -> Result<&Candidate, String> {
        let name = manifest.gait_slot("humanoid", style, gait, "cycle").ok_or_else(|| format!("no slot for {gait}"))?;
        if style.is_some_and(|s| !name.contains(s)) {
            return Err(format!("no loco.{BEFORE}.{gait}.cycle slot"));
        }
        manifest.slots[&name].candidates.first().ok_or_else(|| format!("{name}: no candidate"))
    };
    // Decoded afresh: a clone would keep the tables the graph derived for its own clips.
    let decode = |g: &CompiledGraph| CompiledGraph::from_bytes(&g.to_bytes()).map_err(|e| e.to_string());
    let mut graph = decode(&asset.graph)?;
    let mut clips = asset.clips.clone();
    let mut remap = vec![u16::MAX; clips.len()];
    for (gait, _) in gaits::SET {
        let (new, old) = (candidate(gaits::STYLE, gait)?.reference(), candidate(Some(BEFORE), gait)?);
        let slot = graph.clips.iter().position(|c| c.reference == new).ok_or_else(|| format!("{new} is not in the player's graph"))?;
        let (product, clip) = load(old, &graph.clips[slot])?;
        if clip.skeleton != asset.skeleton.id() {
            return Err(format!("{}: cooked for another skeleton", old.reference()));
        }
        remap[slot] = u16::try_from(clips.len()).map_err(|e| e.to_string())?;
        let events = clip.events.iter().map(|e| intern(&mut graph.events, &e.name)).collect::<Result<_, _>>()?;
        let curves = clip.curves.iter().zip(0u16..).map(|(c, i)| Ok((i, intern(&mut graph.curves, &c.name)?))).collect::<Result<_, String>>()?;
        graph.clip_events.push(events);
        graph.clip_curves.push(curves);
        // A travel loop has no warp window.
        graph.warp_windows.push(Vec::new());
        let provenance = graph.clips[slot].provenance.clone();
        graph.clips.push(ClipSlot { reference: old.reference(), product, duration: clip.duration, additive: clip.meta.additive, provenance });
        clips.push(Arc::new(clip));
    }
    // No `at`: the old clips sat at the same gait speeds.
    let before = CompiledClass { name: BEFORE.into(), remap: remap.into(), at: Box::default() };
    graph.styles = CompiledStyles { table_digest: 0, classes: vec![before] };
    AnimAsset::new(Arc::clone(&asset.skeleton), Arc::new(decode(&graph)?), clips).map_err(|e| format!("{e:?}"))
}

/// The index of `name` in `table`, added when new.
fn intern(table: &mut Vec<String>, name: &str) -> Result<u16, String> {
    let i = table.iter().position(|n| n == name).unwrap_or_else(|| {
        table.push(name.to_owned());
        table.len() - 1
    });
    u16::try_from(i).map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "gait_lab_tests.rs"]
mod tests;
