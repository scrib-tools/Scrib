//! Hostility in the app (`AI15a2`; ai-combat.md "Hostility"): who each actor fights and why, fed by the hits it
//! takes, forgotten on the perception clock, saved with the AI section. Nothing here fights yet: the combat drive
//! and its HTN root read [`AiHostilities`] (`AI15b`), the fighter glue presses combat's buttons (`AI15c`).
//!
//! - **Hits** ([`answer_hits`], [`AiCombatSystems`], after [`AiPerceptionSystems::Damage`]): each [`AiDamaged`]
//!   is answered by the victim's temperament through the `attacked` concern row ([`sf_ai::answer_attack`]):
//!   fight back adds or refreshes an `Attacked` hostile (threat += [`AiDamaged::harm`]); flee writes an
//!   [`AiFleeRequest`] (morale's flight reads it, `AI37`); cower adds nothing (the damage already raised awareness).
//!   A hit from no known source (a trap) makes no one hostile.
//! - **Forgetting** ([`tick_hostilities`]): a hostile the actor's meter placed again (sight, a revealing noise,
//!   another hit) is seen; threat halves every `ai.combat.threat_half_s`; one unplaced for `ai.combat.forget_s`
//!   is dropped. Actors without a body (tier 0) keep their list and its clock runs.
//! - **Concern**: sight and footsteps of a hostile target climb to Alerted ([`crate::concerned`], `MA4g`).
//! - **Store**: by actor key, as [`crate::AiDirectives`], so a hostile NPC that streams out and back is still
//!   hostile; [`crate::ai_save`] / [`crate::ai_load`] carry it (`sf/ai` v6). A load rebases the clock readings
//!   ([`sf_ai::Hostilities::rebase`]: the perception clock is per session).
//! - **Tunables** (`ai.combat.*`, [`COMBAT_TUNABLES`]): bound to [`AiCombatConfig`] by [`crate::AiConcernPlugin`].
//!   The drive and ring values (`retarget_s`, `commit_s`, `engage_m`, ...) are declared by the rows that read them.

use std::collections::BTreeMap;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use sf_ai::{ActorKey, AttackAnswer, CombatConfig, Hostilities, PerceptClock, PerceptTarget, answer_attack};
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;

use crate::damage::source_target;
use crate::discovery::AiRelations;
use crate::perception::{AiAwareness, Perceivable};
use crate::sight::{AiPerceptClock, AiPerceptionSystems};
use crate::{AiActor, AiConcernFeeds, AiConcernRules, AiDamaged};

/// The concern kind a hit raises for its victim (shipped in `sf_ai/data/concerns.ron`).
// tunables: const (a record id, not a trade-off)
pub const ATTACKED_KIND: &str = "attacked";

pub const MAX_HOSTILE: Def<u32> = def!(count "ai.combat.max_hostile" = 8)
    .range(1, 32)
    .unit(Unit::Count)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Hostile targets an NPC keeps at most; past it the weakest (least threat, longest unseen) is dropped");
pub const FORGET_S: Def<f32> = def!(float "ai.combat.forget_s" = 60.0)
    .range(5.0, 600.0)
    .unit(Unit::Seconds)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Seconds a hostile target can stay unseen and unheard before the NPC forgets the fight");
pub const THREAT_HALF_S: Def<f32> = def!(float "ai.combat.threat_half_s" = 20.0)
    .range(1.0, 300.0)
    .unit(Unit::Seconds)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Half-life of the threat a hostile built by hurting the NPC (its share of the NPC's max health)");
pub const THREAT_W: Def<f32> = def!(float "ai.combat.threat_w" = 0.5)
    .range(0.0, 1.0)
    .unit(Unit::None)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Weight of threat in the target score (0: distance and reach alone pick the target)");
pub const TARGET_MAX_M: Def<f32> = def!(float "ai.combat.target_max_m" = 40.0)
    .range(5.0, 200.0)
    .unit(Unit::Meters)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Distance where the target score's distance term reaches its floor");
pub const DIST_FLOOR: Def<f32> = def!(float "ai.combat.dist_floor" = 0.2)
    .range(0.0, 1.0)
    .unit(Unit::None)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("The target score's distance term at ai.combat.target_max_m and beyond");
pub const UNREACHABLE_MUL: Def<f32> = def!(float "ai.combat.unreachable_mul" = 0.3)
    .range(0.0, 1.0)
    .unit(Unit::None)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Target score factor for a hostile the NPC has no path to");
pub const KEEP_BONUS: Def<f32> = def!(float "ai.combat.keep_bonus" = 0.25)
    .range(0.0, 2.0)
    .unit(Unit::None)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Target score bonus of the current target (stickiness)");
pub const SWITCH_MARGIN: Def<f32> = def!(float "ai.combat.switch_margin" = 0.15)
    .range(0.0, 1.0)
    .unit(Unit::None)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("A new target's score must beat the current target's by this to take its place");

/// The hostility and target-choice tunables (`ai.combat.*`), bound by [`crate::AiConcernPlugin`].
pub const COMBAT_TUNABLES: &[&dyn AnyDef] =
    &[&MAX_HOSTILE, &FORGET_S, &THREAT_HALF_S, &THREAT_W, &TARGET_MAX_M, &DIST_FLOOR, &UNREACHABLE_MUL, &KEEP_BONUS, &SWITCH_MARGIN];

/// The combat core's values ([`CombatConfig`]), from the tunables store.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct AiCombatConfig(pub CombatConfig);

/// Every actor's hostilities by key (module docs).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct AiHostilities(BTreeMap<ActorKey, Hostilities>);

impl AiHostilities {
    /// `actor`'s list, if it is hostile to anyone.
    #[must_use]
    pub fn get(&self, actor: ActorKey) -> Option<&Hostilities> {
        self.0.get(&actor)
    }

    /// `actor`'s list, made if absent (an empty one is dropped on the next tick).
    pub fn entry(&mut self, actor: ActorKey) -> &mut Hostilities {
        self.0.entry(actor).or_default()
    }

    /// Whether `actor` is hostile to `target`.
    #[must_use]
    pub fn hostile(&self, actor: ActorKey, target: PerceptTarget) -> bool {
        self.get(actor).is_some_and(|h| h.get(target).is_some())
    }

    /// Drops `actor`'s list (it was deleted from the world, not unloaded).
    pub fn remove(&mut self, actor: ActorKey) -> Option<Hostilities> {
        self.0.remove(&actor)
    }

    /// Every non-empty list, in key order.
    pub fn iter(&self) -> impl Iterator<Item = (ActorKey, &Hostilities)> {
        self.0.iter().filter(|(_, h)| !h.is_empty()).map(|(k, h)| (*k, h))
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.values().all(Hostilities::is_empty)
    }

    /// Replaces every list with a loaded section's, rebased to `now_tick` (module docs).
    pub fn restore<'a>(&mut self, saved: impl IntoIterator<Item = (ActorKey, &'a Hostilities)>, now_tick: u64) {
        self.0.clear();
        for (actor, h) in saved {
            let mut h = h.clone();
            h.rebase(now_tick);
            self.0.insert(actor, h);
        }
    }
}

/// A victim chose to get away from a hit (its temperament answered Flee): morale's flight starts from it (`AI37`).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AiFleeRequest {
    pub victim: Entity,
    pub actor: ActorKey,
    /// Who hit it, when known.
    pub from: Option<PerceptTarget>,
}

/// The hostility step on `FixedUpdate`, after [`AiPerceptionSystems::Damage`] (this tick's hits are perceived).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AiCombatSystems;

/// Adds the store, the steps and the tunables (called by [`crate::AiConcernPlugin`], which needs the sight plugin).
pub(crate) fn add(app: &mut App) {
    type C = AiCombatConfig;
    app.init_resource::<AiCombatConfig>()
        .init_resource::<AiHostilities>()
        .add_message::<AiFleeRequest>()
        .configure_sets(FixedUpdate, AiCombatSystems.after(AiPerceptionSystems::Damage))
        .add_systems(FixedUpdate, (answer_hits, tick_hostilities).chain().in_set(AiCombatSystems));
    let _ = app.add_tunable(&MAX_HOSTILE).bind_resource(|c: &mut C, v| c.0.max_hostile = v);
    let _ = app.add_tunable(&FORGET_S).bind_resource(|c: &mut C, v| c.0.forget_s = v);
    let _ = app.add_tunable(&THREAT_HALF_S).bind_resource(|c: &mut C, v| c.0.threat_half_s = v);
    let _ = app.add_tunable(&THREAT_W).bind_resource(|c: &mut C, v| c.0.threat_w = v);
    let _ = app.add_tunable(&TARGET_MAX_M).bind_resource(|c: &mut C, v| c.0.target_max_m = v);
    let _ = app.add_tunable(&DIST_FLOOR).bind_resource(|c: &mut C, v| c.0.dist_floor = v);
    let _ = app.add_tunable(&UNREACHABLE_MUL).bind_resource(|c: &mut C, v| c.0.unreachable_mul = v);
    let _ = app.add_tunable(&KEEP_BONUS).bind_resource(|c: &mut C, v| c.0.keep_bonus = v);
    let _ = app.add_tunable(&SWITCH_MARGIN).bind_resource(|c: &mut C, v| c.0.switch_margin = v);
}

/// This tick's hits, answered by each victim's temperament (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
pub fn answer_hits(
    cfg: Res<AiCombatConfig>,
    clock: Res<AiPerceptClock>,
    feeds: Res<AiConcernFeeds>,
    rules: Res<AiConcernRules>,
    relations: Res<AiRelations>,
    mut damaged: MessageReader<AiDamaged>,
    victims: Query<&AiActor, With<AiAwareness>>,
    sources: Query<(Option<&Perceivable>, Option<&AiActor>)>,
    mut book: ResMut<AiHostilities>,
    mut flee: MessageWriter<AiFleeRequest>,
) {
    let Some(attacked) = feeds.table.kind(ATTACKED_KIND) else {
        damaged.clear();
        return;
    };
    let now = clock.clock();
    for d in damaged.read() {
        let Ok(actor) = victims.get(d.victim) else { continue };
        let from = d.by.filter(|&by| by != d.victim).and_then(|by| sources.get(by).ok()).and_then(|(p, a)| source_target(p, a));
        match answer_attack(&rules.0, attacked, relations.0.temperament(actor.0)) {
            AttackAnswer::FightBack => {
                if let Some(from) = from {
                    book.entry(actor.0).hit(from, d.harm, now, &cfg.0);
                }
            }
            AttackAnswer::Flee => {
                flee.write(AiFleeRequest { victim: d.victim, actor: actor.0, from });
            }
            AttackAnswer::Cower => {}
        }
    }
}

/// Seen hostiles refreshed from the meters, then threat decay and forgetting (module docs).
#[allow(clippy::needless_pass_by_value)]
pub fn tick_hostilities(
    cfg: Res<AiCombatConfig>,
    clock: Res<AiPerceptClock>,
    meters: Query<(&AiActor, &AiAwareness)>,
    mut book: ResMut<AiHostilities>,
) {
    if book.0.is_empty() {
        return;
    }
    let now = clock.clock();
    for (actor, meter) in &meters {
        let Some(h) = book.0.get_mut(&actor.0) else { continue };
        for a in meter.0.entries() {
            h.seen(a.target, PerceptClock::new(a.last_seen.tick, now.tick_s));
        }
    }
    for h in book.0.values_mut() {
        let _ = h.tick(now, &cfg.0);
    }
    book.0.retain(|_, h| !h.is_empty());
}
