//! The host's concern board (`AI19c`; world-reactions.md "Pipeline" 2-3): the world's lasting changes
//! (`sf_interaction`'s [`WorldChange`]s) become [`sf_ai::Concern`]s NPCs may notice, through the data
//! table of [`sf_ai::concern_feed`] ([`AiConcernFeeds`]), on the fixed tick in [`AiConcernSystems`].
//!
//! - **In** ([`AiConcernInbox`]): the host pushes each tick's changes (the game forwards `WorldChanged`),
//!   with their worldspace (`None` = the board's active one, [`AiConcernBoard::active`]).
//! - **Feed** (per change, in inbox order): the change kind's row (none: no concern). `resolve` counts the
//!   matching concern on the same object down (a relit lamp ends `darkened`); `raise` raises one, unless the
//!   row is `owned_only` and the object has no owner or the culprit owns it (a group owner always counts:
//!   the framework does not know who belongs), or `witnessed_only` and no witness saw.
//! - **Attribution at event time:** a change with a culprit asks [`AiWitnesses`] (`AI19b`) once; the
//!   witnesses that saw are the concern's `known_by` and the culprit is kept only if one did (to everyone
//!   else it is unknown). A culprit-less change (a rule, a script) is unknown.
//! - **Room:** the change's `home` placement, folded to 64 bits; it merges only kinds whose record says
//!   `merge_by_room`.
//! - **Expiry:** every tick after the raises.
//! - **Tunables** (`ai.concern.*`, [`CONCERN_TUNABLES`]): the per-cell cap, the cell size and how many
//!   witnesses a concern remembers, bound to the board; `ai.notice.*` (`AI20b`) bound to [`AiNoticeConfig`].
//!
//! Not here: an actor's lasting states (a drawn weapon, sneaking; [`crate::actor_concerns`], `AI28b`, the same
//! table and step), discovery by NPCs who were not witnesses and what they do about it ([`crate::discovery`], `AI21`,
//! added by [`AiConcernPlugin`]), saves (concerns are rebuilt, never saved). The board is host-only.

use std::collections::BTreeMap;
use std::marker::PhantomData;

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use sf_ai::{
    ActorKey, ConcernBoard, ConcernConfig, ConcernFeeds, ConcernIn, ConcernObject, ConcernRules, Feed, NoticeConfig, PerceptTarget,
};
use sf_controller::GroundProbe;
use sf_coords::WorldPos;
use sf_interaction::{ChangeOwner, TagId, UserKey, WorldChange};
use sf_records::RecordDb;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_world::{PlacementId, WorldspaceId};

use crate::sight::{AiPerceptClock, AiPerceptionSystems};
use crate::witness::AiWitnesses;

/// The board's worldspace for changes that name none, until the host sets the active one.
// tunables: const (an id, not a trade-off)
pub const ACTIVE_SPACE: &str = "sf.active";

pub const CAP_PER_CELL: Def<u32> = def!(count "ai.concern.cap_per_cell" = 16)
    .range(1, 256)
    .unit(Unit::Count)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Concerns one board cell holds at most; a full cell drops its least severe (UE-style bounded stimulus sources, AI19)");
pub const CELL_SHIFT: Def<i64> = def!(int "ai.concern.cell_shift" = -1)
    .range(-4, 4)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Concern board cell size as a partition shift: edge = world grid cell x 2^shift (-1 = 128 m)");
pub const KNOWN_CAP: Def<u32> = def!(count "ai.concern.known_cap" = 32)
    .range(0, 256)
    .unit(Unit::Count)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Witnesses a concern remembers as knowing the culprit at most (as ai.perception.witness_max)");

pub const NOTICE_REPEAT_S: Def<f32> = def!(float "ai.notice.repeat_s" = 30.0)
    .range(0.5, 600.0)
    .unit(Unit::Seconds)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Seconds before an NPC notices the same concern again (a glance, a bark or an investigation; AI20b rate limit)");
// Game minutes: no `Unit` for them (the help names it).
pub const NOTICE_INVESTIGATE_MIN: Def<u32> = def!(count "ai.notice.investigate_min" = 10)
    .range(1, 240)
    .unit(Unit::None)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Game minutes an NPC spends investigating a concern before its routine resumes (AI20b)");

/// The concern tunables (`ai.concern.*`, `ai.notice.*`), bound by [`AiConcernPlugin`].
pub const CONCERN_TUNABLES: &[&dyn AnyDef] = &[
    &CAP_PER_CELL,
    &CELL_SHIFT,
    &KNOWN_CAP,
    &NOTICE_REPEAT_S,
    &NOTICE_INVESTIGATE_MIN,
    &crate::loiter::LOITER_R_M,
    &crate::loiter::LOITER_S,
    &crate::personal_space::PERSONAL_R_M,
    &crate::personal_space::CROWD_S,
    &crate::personal_space::TAIL_R_M,
    &crate::personal_space::TAIL_S,
    &crate::personal_space::TAIL_TRAVEL_M,
    &crate::personal_space::PRESS_S,
    &crate::glance::GLANCE_S,
];

/// How NPCs notice concerns (`AI20b`, [`sf_ai::notice`]): the rate limit and the investigation length, from the
/// tunables store.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct AiNoticeConfig(pub NoticeConfig);

/// The board (module docs).
#[derive(Resource, Clone, Debug)]
pub struct AiConcernBoard {
    pub board: ConcernBoard,
    /// The worldspace of changes that name none (the host sets it as the player moves).
    pub active: WorldspaceId,
}

impl Default for AiConcernBoard {
    fn default() -> Self {
        Self {
            board: ConcernBoard::new(ConcernConfig::default()),
            // tunables: const (an id, not a trade-off)
            active: WorldspaceId::new(ACTIVE_SPACE),
        }
    }
}

impl AiConcernBoard {
    fn update_config(&mut self, f: impl FnOnce(&mut ConcernConfig)) {
        let mut cfg = self.board.config();
        f(&mut cfg);
        self.board.set_config(cfg);
    }
}

/// The loaded feed table and its rows by change tag (module docs).
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct AiConcernFeeds {
    pub table: ConcernFeeds,
    by_tag: BTreeMap<TagId, Feed>,
}

impl AiConcernFeeds {
    #[must_use]
    pub fn new(table: ConcernFeeds) -> Self {
        let by_tag = table.feeds().map(|(name, f)| (TagId::of(name), *f)).collect();
        Self { table, by_tag }
    }

    /// The row of a change kind.
    #[must_use]
    pub fn feed(&self, kind: TagId) -> Option<&Feed> {
        self.by_tag.get(&kind)
    }
}

impl Default for AiConcernFeeds {
    /// The framework defaults ([`sf_ai::DEFAULT_CONCERNS`]).
    fn default() -> Self {
        Self::new(ConcernFeeds::defaults())
    }
}

/// The loaded concern rules (`AI20a`, [`sf_ai::concern_rules`]): the rung an observer takes per concern kind,
/// relation and culprit knowledge.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct AiConcernRules(pub ConcernRules);

impl Default for AiConcernRules {
    /// The framework defaults ([`sf_ai::DEFAULT_CONCERNS`]).
    fn default() -> Self {
        Self(ConcernRules::defaults())
    }
}

/// Reads `db`'s concern kinds, feeds and rules into [`AiConcernFeeds`] and [`AiConcernRules`], its cover styles into
/// [`crate::AiCoverStyles`] and its call-outs into [`crate::AiCallouts`]; a refused row
/// logs one error line (target `sf_ai`). Returns the number refused. The host applies
/// [`sf_ai::DEFAULT_CONCERNS`] below its mods first (a db without them loads empty tables: no concerns).
pub fn load_concern_feeds(world: &mut World, db: &RecordDb) -> usize {
    let (table, mut errors) = ConcernFeeds::from_db(db);
    let (rules, rule_errors) = ConcernRules::from_db(db, &table);
    errors.extend(rule_errors);
    let (styles, style_errors) = sf_ai::CoverStyles::from_db(db);
    errors.extend(style_errors);
    errors.extend(world.get_resource_or_init::<crate::AiCallouts>().read(db));
    for e in &errors {
        log::error!(target: "sf_ai", "{e}");
    }
    world.insert_resource(AiConcernFeeds::new(table));
    world.insert_resource(AiConcernRules(rules));
    world.insert_resource(crate::cover::AiCoverStyles(styles));
    errors.len()
}

/// The changes the host reports this tick (module docs).
#[derive(Resource, Clone, Debug, Default)]
pub struct AiConcernInbox(pub Vec<(WorldChange, Option<WorldspaceId>)>);

impl AiConcernInbox {
    pub fn push(&mut self, change: WorldChange, space: Option<WorldspaceId>) {
        self.0.push((change, space));
    }
}

/// The concern step on `FixedUpdate`, after [`AiPerceptionSystems::Sight`] (this tick's clock); hosts
/// fill [`AiConcernInbox`] before it.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AiConcernSystems;

/// The concern board over ground probe `G` (the witnesses' rays). Needs [`crate::AiSightPlugin`]`<G>`.
pub struct AiConcernPlugin<G> {
    probe: PhantomData<fn() -> G>,
}

impl<G> Default for AiConcernPlugin<G> {
    fn default() -> Self {
        Self { probe: PhantomData }
    }
}

impl<G: GroundProbe + Resource> Plugin for AiConcernPlugin<G> {
    fn build(&self, app: &mut App) {
        app.init_resource::<AiConcernBoard>()
            .init_resource::<AiConcernFeeds>()
            .init_resource::<AiConcernRules>()
            .init_resource::<AiNoticeConfig>()
            .init_resource::<AiConcernInbox>()
            .init_resource::<crate::AiActorConcerns>()
            .init_resource::<crate::AiLoiterConfig>()
            .init_resource::<crate::AiPersonalSpaceConfig>()
            .configure_sets(FixedUpdate, AiConcernSystems.in_set(crate::AiThinkSystems).after(AiPerceptionSystems::Sight))
            .add_systems(
                FixedUpdate,
                (
                    raise_concerns::<G>.run_if(crate::rest::board_awake),
                    crate::loiter::track_loiter.run_if(crate::rest::loiter_awake),
                    crate::personal_space::track_personal_space,
                    crate::actor_concerns::raise_actor_concerns::<G>.run_if(crate::rest::states_awake),
                )
                    .chain()
                    .in_set(AiConcernSystems),
            );
        let _ = app
            .add_tunable(&CAP_PER_CELL)
            .bind_resource(|b: &mut AiConcernBoard, v| b.update_config(|c| c.cap_per_cell = u16::try_from(v).unwrap_or(u16::MAX)));
        let _ = app
            .add_tunable(&CELL_SHIFT)
            .bind_resource(|b: &mut AiConcernBoard, v| b.update_config(|c| c.cell_shift = i32::try_from(v).unwrap_or(-1)));
        let _ = app
            .add_tunable(&KNOWN_CAP)
            .bind_resource(|b: &mut AiConcernBoard, v| b.update_config(|c| c.known_cap = u16::try_from(v).unwrap_or(u16::MAX)));
        let _ = app.add_tunable(&NOTICE_REPEAT_S).bind_resource(|n: &mut AiNoticeConfig, v| n.0.repeat_s = v);
        let _ = app.add_tunable(&NOTICE_INVESTIGATE_MIN).bind_resource(|n: &mut AiNoticeConfig, v| n.0.investigate_min = v);
        let _ = app.add_tunable(&crate::loiter::LOITER_R_M).bind_resource(|c: &mut crate::AiLoiterConfig, v| c.radius_m = v);
        let _ = app.add_tunable(&crate::loiter::LOITER_S).bind_resource(|c: &mut crate::AiLoiterConfig, v| c.after_s = v);
        bind_personal_space(app);
        crate::discovery::add(app);
        crate::barks::add(app);
        crate::glance::add(app);
        crate::combat::add(app);
        crate::on_sight::add(app);
        crate::fighter::add(app);
        crate::chase::add(app);
        crate::cover::add::<G>(app);
        crate::flight::add(app);
        crate::callouts::add(app);
    }
}

/// The personal-space tunables (`AI50`) into [`crate::AiPersonalSpaceConfig`].
fn bind_personal_space(app: &mut App) {
    use crate::AiPersonalSpaceConfig as C;
    use crate::personal_space::{CROWD_S, PERSONAL_R_M, PRESS_S, TAIL_R_M, TAIL_S, TAIL_TRAVEL_M};
    let _ = app.add_tunable(&PERSONAL_R_M).bind_resource(|c: &mut C, v| c.personal_r_m = v);
    let _ = app.add_tunable(&CROWD_S).bind_resource(|c: &mut C, v| c.crowd_s = v);
    let _ = app.add_tunable(&TAIL_R_M).bind_resource(|c: &mut C, v| c.tail_r_m = v);
    let _ = app.add_tunable(&TAIL_S).bind_resource(|c: &mut C, v| c.tail_s = v);
    let _ = app.add_tunable(&TAIL_TRAVEL_M).bind_resource(|c: &mut C, v| c.tail_travel_m = v);
    let _ = app.add_tunable(&PRESS_S).bind_resource(|c: &mut C, v| c.press_s = v);
}

/// The culprit as perception names it (the same keys).
fn target(user: UserKey) -> PerceptTarget {
    match user {
        UserKey::Player(p) => PerceptTarget::Player(p),
        UserKey::Actor(a) => PerceptTarget::Actor(a),
    }
}

/// The culprit's actor key (a player's character has one).
fn actor_of(user: UserKey) -> ActorKey {
    match user {
        UserKey::Player(p) => ActorKey::player(p),
        UserKey::Actor(a) => a,
    }
}

/// A placement folded to a room key.
#[allow(clippy::cast_possible_truncation)] // the fold keeps 64 bits on purpose
fn room_key(home: PlacementId) -> u64 {
    (home.0 as u64) ^ ((home.0 >> 64) as u64)
}

/// The concern's group-owner key of a [`ChangeOwner::Group`] tag (`AI21c`; `sf_ai::Concern::owner_group`):
/// the tag's value, so a host relation hook keys its groups with the same `TagId`.
#[must_use]
pub fn group_key(tag: TagId) -> u64 {
    u64::from(tag.0)
}

/// Whether the object has an owner other than the culprit (module docs).
fn owned_by_other(change: &WorldChange) -> bool {
    match change.owner {
        None => false,
        Some(ChangeOwner::Group(_)) => true,
        Some(ChangeOwner::Actor(owner)) => change.culprit.map(actor_of) != Some(owner),
    }
}

#[allow(clippy::needless_pass_by_value)]
pub(crate) fn raise_concerns<G: GroundProbe + Resource>(
    clock: Res<AiPerceptClock>,
    feeds: Res<AiConcernFeeds>,
    mut inbox: ResMut<AiConcernInbox>,
    mut board: ResMut<AiConcernBoard>,
    witnesses: AiWitnesses<G>,
) {
    let now = clock.clock();
    let AiConcernBoard { board, active } = &mut *board;
    for (change, space) in inbox.0.drain(..) {
        let Some(feed) = feeds.feed(change.kind) else { continue };
        let object = ConcernObject::Placement(change.object);
        if let Some(kind) = feed.resolve {
            let _ = board.resolve(kind, object);
        }
        let Some(raise) = feed.raise else { continue };
        if feed.owned_only && !owned_by_other(&change) {
            continue;
        }
        let at = WorldPos::from_f64(change.at.as_dvec3());
        let culprit = change.culprit.map(target);
        let known_by: Vec<ActorKey> = match culprit {
            Some(c) => witnesses.witnesses(at, Some(c), None).into_iter().filter(|w| w.saw).map(|w| w.actor).collect(),
            None => Vec::new(),
        };
        if feed.witnessed_only && known_by.is_empty() {
            continue;
        }
        let input = ConcernIn {
            kind: raise.kind,
            object: Some(object),
            room: change.home.map(room_key),
            owner: match change.owner {
                Some(ChangeOwner::Actor(a)) => Some(a),
                _ => None,
            },
            owner_group: match change.owner {
                Some(ChangeOwner::Group(tag)) => Some(group_key(tag)),
                _ => None,
            },
            space: space.unwrap_or_else(|| active.clone()),
            at,
            culprit: culprit.filter(|_| !known_by.is_empty()),
            known_by,
            severity: raise.severity,
            ttl_s: raise.ttl_s,
            merge_by_room: feeds.table.merges_by_room(raise.kind),
        };
        let _ = board.raise(&input, now);
    }
    let _ = board.expire(now);
}
