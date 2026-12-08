//! Stand-ins for moves (activity model 2, `docs/roadmaps/life.md` section 3 rule 7): every move a record names can be
//! performed before its clip exists, so the logic can be built, run and watched. One generic mechanism, never tuned per
//! move and never made to look good: it puts the hand, the prop and the marks in the right place at the right time.
//!
//! - **What plays.** A held use the activity host ([`crate::activity`]) runs with no clip for this body, or with a clip
//!   that cannot play over the body's base (a full-body clip while it sits or leans: only an upper-body clip plays on the
//!   hands over the base's loop), runs on a [`StandIn`]: the held host ([`crate::held_host`]) gives the object-use
//!   runtime the stand-in's [`timeline`] in place of a clip's, and plays no clip, so the body keeps its base's loop (or
//!   its idle). The runtime's own reach does the rest (interaction-object-use.md "Reach and place"): the carrying hand's
//!   IK rises to the grip by the grasp moment, the prop goes onto the hand at `attach` (a take) or onto its destination
//!   by `release` (a put-back), and the hand eases off. A held move (a drink) keeps the prop in the hand; its marks fire
//!   on the record's `at_s` and it ends at the record's `length_s`.
//! - **A base's settle** (`crate::slot_use` "Settle"): a use that moves the slot's own piece (a chair drawn up with its
//!   sitter in it) runs on a [`Reach::Track`] timeline: the hands reach the grips by their contact at `reach_s`, the
//!   runtime slides the piece from there to the end (`length_s` of the record).
//! - **A base** with no loop clip for this body: no part of this module, the body stands on its own feet on the slot's
//!   frame, or at its spot (`crate::slot_use`, `crate::activity`), and the moves over it are the ones above.
//! - **In place** ([`InPlace`]): in a base the body does not leave it: no stand pose, no align
//!   (`npc_hold::link`). Whether the thing is within the arm's reach is the activity host's to decide before it asks
//!   (out of reach: the job fails with the numbers, the brain picks something else).
//! - **Not done**: no look of its own (no reach clip, no pose, no tuning per move), no mouth or other target of a held
//!   move (the hand stays where the base's loop has it), nothing for a move with no hand but its timing and its label.
//! - **Switch**: `perform.stand_ins` ([`PERFORM_STAND_INS`]): on in dev builds (debug assertions) and test levels
//!   (`mw_exterior_bevy::level`), off otherwise, where a move with no clip is not playable (`Failed`).
//! - **Label**: the AI debug label of a body running one says `stand-in <move>`, in a base held by one `stand-in base <base>`
//!   (`crate::labels`).

use std::sync::Arc;

use bevy_app::App;
use bevy_ecs::prelude::*;
use sf_interaction_bevy::sf_interaction::life::Mark;
use sf_interaction_bevy::sf_interaction::use_run::{ClipMark, MARK_ATTACH, MARK_CONTACT, MARK_RELEASE, UseTimeline, contact_mark};
use sf_records::RecordId;
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, def};

/// `perform.stand_ins`: [`StandInSettings::on`].
pub const PERFORM_STAND_INS: Def<bool> = def!(bool "perform.stand_ins" = cfg!(debug_assertions))
    .help("A move with no clip for this body is performed by a stand-in (the hand reaches by IK, the marks fire on the record's timing), a base with no loop clip by standing in its place; off: neither is playable. On in dev builds and test levels")
    .source(Source::Reference("docs/roadmaps/life.md section 3 rule 7 (stand-ins)"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// This module's tunables (the game catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&PERFORM_STAND_INS];

/// Live settings of the stand-ins.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct StandInSettings {
    pub on: bool,
}

impl Default for StandInSettings {
    fn default() -> Self {
        Self { on: PERFORM_STAND_INS.default_value() }
    }
}

/// A held use run by a stand-in on this body (module docs); the activity host inserts it before it asks for the use and
/// removes it when the job ends.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct StandIn {
    /// The held use it stands in for.
    pub use_id: RecordId,
    /// The move, in the activity's words (the dev label).
    pub label: String,
    pub timeline: Arc<UseTimeline>,
}

/// The body's hand uses stay in its base (a seated take, put-back or held move): the hold link computes no stand pose and
/// moves the body nowhere (module docs, "In place"). Inserted and removed with the job by the activity host.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InPlace;

/// What a stand-in's hand does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// Takes a resting thing: `attach` at the grasp.
    Take,
    /// Sets the thing on its destination: `release` there.
    Place,
    /// Keeps the thing in the hand (a move on it).
    Hold,
    /// Moves the thing along its use's track (a chair slid with its sitter in it, [`crate::slot_use`] "Settle"): the hands
    /// reach its grips by the contact, the thing moves from there to the end.
    Track,
}

/// A stand-in's timeline: the record's marks at their `at_s`; a take's `attach` or a put-back's `release` (unless the
/// record names it) at `reach_s` (`interact.use.reach_s`: the runtime's hand reaches the grip over that time); its length
/// the record's `length_s`, else twice `reach_s` (reach, then back), never shorter than its last mark or than the hand's
/// way back after a take.
#[must_use]
pub fn timeline(reach: Reach, reach_s: f32, length_s: Option<f32>, marks: &[Mark]) -> UseTimeline {
    let mut out: Vec<ClipMark> = marks.iter().map(|m| ClipMark { name: m.name.clone(), time: m.at_s.max(0.0), end: None }).collect();
    let contact = match reach {
        Reach::Take => Some(MARK_ATTACH),
        Reach::Place => Some(MARK_RELEASE),
        Reach::Hold | Reach::Track => None,
    };
    let mut least = 0.0_f32;
    if reach == Reach::Track {
        let at = out.iter().filter(|m| m.name.starts_with(MARK_CONTACT)).map(|m| m.time).reduce(f32::min);
        let at = at.unwrap_or_else(|| {
            out.extend([true, false].map(|left| ClipMark { name: contact_mark(left).to_owned(), time: reach_s, end: None }));
            reach_s
        });
        least = at + reach_s;
    }
    if let Some(name) = contact {
        let at = out.iter().find(|m| m.name == name).map_or(reach_s, |m| m.time);
        if !out.iter().any(|m| m.name == name) {
            out.push(ClipMark { name: name.to_owned(), time: at, end: None });
        }
        least = at + reach_s;
    }
    out.sort_by(|a, b| a.time.total_cmp(&b.time));
    let end = out.last().map_or(0.0, |m| m.time);
    let duration = length_s.unwrap_or(2.0 * reach_s).max(least).max(end);
    UseTimeline { duration, marks: out }
}

/// Registers the settings and binds `perform.stand_ins`.
pub(crate) fn add(app: &mut App) {
    app.init_resource::<StandInSettings>();
    let _on = app.add_tunable(&PERFORM_STAND_INS).bind_resource(|s: &mut StandInSettings, v| s.on = v);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(name: &str, at_s: f32) -> Mark {
        Mark { name: name.to_owned(), at_s, safe: false }
    }

    #[test]
    fn a_take_attaches_at_the_reach_and_lasts_until_the_hand_is_back() {
        let t = timeline(Reach::Take, 0.8, None, &[]);
        assert_eq!(t.time_of(MARK_ATTACH), Some(0.8));
        assert!((t.duration - 1.6).abs() < 1e-6, "{}", t.duration);
        assert_eq!(t.time_of(MARK_RELEASE), None);
    }

    #[test]
    fn a_put_back_releases_at_the_reach() {
        let t = timeline(Reach::Place, 0.5, Some(0.2), &[]);
        assert_eq!(t.time_of(MARK_RELEASE), Some(0.5));
        assert!((t.duration - 1.0).abs() < 1e-6, "the hand's way back: {}", t.duration);
    }

    #[test]
    fn a_held_move_keeps_the_records_timing() {
        let t = timeline(Reach::Hold, 0.8, Some(3.0), &[mark("swallow", 1.6)]);
        assert_eq!((t.time_of("swallow"), t.time_of(MARK_ATTACH), t.duration), (Some(1.6), None, 3.0));
        let late = timeline(Reach::Hold, 0.8, Some(1.0), &[mark("t.late", 2.5)]);
        assert!((late.duration - 2.5).abs() < 1e-6, "never shorter than its last mark");
    }

    #[test]
    fn a_track_grips_first_then_moves_to_the_end() {
        let t = timeline(Reach::Track, 0.5, Some(1.2), &[]);
        assert_eq!((t.first_contact(), t.time_of(MARK_ATTACH), t.time_of(MARK_RELEASE)), (Some(0.5), None, None));
        assert!((t.duration - 1.2).abs() < 1e-6, "{}", t.duration);
        let short = timeline(Reach::Track, 0.5, Some(0.2), &[]);
        assert!((short.duration - 1.0).abs() < 1e-6, "it moves for a reach at least: {}", short.duration);
    }

    #[test]
    fn a_records_own_attach_wins() {
        let t = timeline(Reach::Take, 0.8, None, &[mark(MARK_ATTACH, 0.3)]);
        assert_eq!(t.marks.iter().filter(|m| m.name == MARK_ATTACH).count(), 1);
        assert_eq!(t.time_of(MARK_ATTACH), Some(0.3));
    }
}
