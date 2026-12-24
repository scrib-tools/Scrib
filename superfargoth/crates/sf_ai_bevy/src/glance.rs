//! The glance overlay (`AI20g`; world-reactions.md "Pipeline" 5: `Glance` = look-at, idle): an NPC that notices a
//! concern with the `Glance` act (a Glance rung, a heavy rung another NPC already claimed, the `Flee` stand-in
//! until `AI37`) looks at the concern's place for `ai.notice.glance_s`, then hands its head back.
//!
//! - **Input:** this tick's [`AiNoticed`] messages, after [`AiDiscoverySystems`]. Tier-0 notices (no body) glance
//!   at nothing.
//! - **A concern about the player** (an actor-state concern whose object is a player: crowding, tailing, a drawn
//!   weapon) stores no glance and drops the NPC's earlier one: the host's head tracking already looks at the
//!   player, so the player keeps the head.
//! - **Output:** [`AiGlances::at`], the place each body looks at until its glance ends. The host's look-at writer
//!   reads it ahead of its own targets (the game: `mw_walkers_bevy::head_track`, its only writer).
//!
//! Not saved: a glance is presentation that lasts seconds.

use std::collections::BTreeMap;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use sf_ai::{ConcernObject, NoticeAct, PerceptTarget};
use sf_coords::WorldPos;
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;

use crate::concerns::AiConcernBoard;
use crate::discovery::{AiDiscoverySystems, AiNoticed};
use crate::rest::{NoticeStage, notices_awake};
use crate::sight::AiPerceptClock;

// Listed in [`crate::concerns::CONCERN_TUNABLES`] and bound here, by [`crate::AiConcernPlugin`].
pub const GLANCE_S: Def<f32> = def!(float "ai.notice.glance_s" = 3.0)
    .range(0.5, 30.0)
    .unit(Unit::Seconds)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live)
    .help("Seconds an NPC keeps looking at a concern it glanced at (a dark lamp, an open door) before its head goes back (AI20g)");

/// The glance tunables from the store.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct AiGlanceConfig {
    /// [`GLANCE_S`].
    pub glance_s: f32,
}

impl Default for AiGlanceConfig {
    fn default() -> Self {
        Self { glance_s: GLANCE_S.default_value() }
    }
}

/// One body's glance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glance {
    /// The concern's place.
    pub at: WorldPos,
    /// Perception-clock seconds at which it ends.
    pub until_s: f64,
}

/// Every body's running glance (module docs). Not saved.
#[derive(Resource, Clone, Debug, Default)]
pub struct AiGlances {
    by_body: BTreeMap<Entity, Glance>,
}

impl AiGlances {
    /// The place `body` looks at, while its glance lasts.
    #[must_use]
    pub fn at(&self, body: Entity) -> Option<WorldPos> {
        self.by_body.get(&body).map(|g| g.at)
    }

    /// `body`'s glance.
    #[must_use]
    pub fn get(&self, body: Entity) -> Option<&Glance> {
        self.by_body.get(&body)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.by_body.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_body.is_empty()
    }
}

/// The glance step on `FixedUpdate`, after [`AiDiscoverySystems`].
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AiGlanceSystems;

/// Registers the glance step and its tunable (called by [`crate::AiConcernPlugin`]).
pub(crate) fn add(app: &mut App) {
    app.init_resource::<AiGlanceConfig>()
        .init_resource::<AiGlances>()
        .configure_sets(FixedUpdate, (AiGlanceSystems.in_set(crate::AiThinkSystems).after(AiDiscoverySystems), NoticeStage.after(AiDiscoverySystems).run_if(notices_awake)))
        .add_systems(FixedUpdate, track_glances.in_set(AiGlanceSystems).in_set(NoticeStage));
    let _ = app.add_tunable(&GLANCE_S).bind_resource(|c: &mut AiGlanceConfig, v| c.glance_s = v);
}

/// Perception-clock seconds now.
fn now_s(clock: &AiPerceptClock) -> f64 {
    #[allow(clippy::cast_precision_loss)] // a tick count far below 2^52
    let ticks = clock.tick as f64;
    ticks * f64::from(clock.tick_s)
}

/// Ends the glances that ran out, then starts this tick's (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn track_glances(
    mut noticed: MessageReader<AiNoticed>,
    board: Res<AiConcernBoard>,
    clock: Res<AiPerceptClock>,
    cfg: Res<AiGlanceConfig>,
    mut glances: ResMut<AiGlances>,
) {
    let now = now_s(&clock);
    glances.by_body.retain(|_, g| now < g.until_s);
    for n in noticed.read() {
        let Some(body) = n.entity else { continue };
        if n.noticed.act != NoticeAct::Glance {
            continue;
        }
        let about_player = board
            .board
            .get(n.noticed.concern)
            .is_some_and(|c| matches!(c.object, Some(ConcernObject::Actor(PerceptTarget::Player(_)))));
        if about_player {
            glances.by_body.remove(&body);
            continue;
        }
        let until_s = now + f64::from(cfg.glance_s);
        glances.by_body.insert(body, Glance { at: n.noticed.at.pos, until_s });
    }
}
