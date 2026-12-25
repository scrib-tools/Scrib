//! What people know of deeds, in the running game (`AI13`, `AI43`; `docs/specs/ai-memory.md`): the host of [`sf_ai::memory`].
//!
//! - [`AiDeedDone`]: the host says that something was done, and where. Whoever saw it ([`crate::AiWitnesses`], asked at that
//!   moment) knows it from then on; seen by nobody, it is no news.
//! - [`AiMingles`]: somebody who passes news on. Two of them who stand together (`ai.gossip.company_m`) from one swap to the next
//!   (`ai.gossip.swap_period_s`) tell each other what they know; who only walks past hears nothing. Each talks to one other at
//!   a time, the one it has not talked to for longest, so word needs time to cross a crowd. No dice.
//! - [`AiNewsTold`]: somebody learned of a deed from somebody, for whoever shows it; [`AiNewsTold::cue`] makes it two people talking.
//! - [`AiMemory::recall`]: dialogue's view. [`memory_save`], [`memory_load`]: the `sf/aimemory` section.
//!
//! Off (`ai.memory.enabled`), nothing is recorded, nothing is told and dialogue finds nothing; what is known stays.
//! "Together" is by distance alone: a wall between two people is not seen, as spaces are not (`sight`). The date is
//! [`GameClock`]'s; without one no time passes, and nothing fades.

use std::collections::{BTreeMap, BTreeSet};
use std::marker::PhantomData;

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time};
use sf_action_bevy::ActionBody;
use sf_ai::memory::{Deed, FactId, FactKinds, MemoryConfig, MemoryRules, MemoryStore, Recall};
use sf_ai::{GameTime, PerceptTarget};
use sf_controller::GroundProbe;
use sf_controller_bevy::{Dormant, Mover};
use sf_coords::WorldPos;
use sf_ids::{ActorKey, GameClock};
use sf_records::RecordDb;
use sf_rpg::exchange::ChatCue;
use sf_rpg::recall::FactRef;
use sf_rpg::rules::{DialogueTick, FactValue, event};
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;

use crate::AiActor;
use crate::sight::AiPerceptionSystems;
use crate::witness::AiWitnesses;

macro_rules! gameplay {
    ($def:expr) => {
        $def.source(Source::Guess).scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Live)
    };
}

// spec: superfargoth/docs/specs/ai-memory.md
pub const ENABLED: Def<bool> = gameplay!(def!(bool "ai.memory.enabled" = false).help("People remember deeds they saw and tell each other"));
pub const PER_NPC: Def<u32> = gameplay!(def!(count "ai.memory.per_npc" = 32).range(4, 256).unit(Unit::Count).help("Deeds one person keeps in mind"));
pub const FACTS_MAX: Def<u32> = gameplay!(def!(count "ai.memory.facts_max" = 16384).range(1024, 262_144).unit(Unit::Count).help("Deeds the world keeps in all"));
pub const FORGET_BELOW: Def<f32> = gameplay!(def!(float "ai.memory.forget_below" = 0.05).range(0.0, 1.0).help("A deed worth less than this to tell is forgotten"));
pub const DESCRIBE_CONFIDENCE: Def<u32> =
    gameplay!(def!(count "ai.memory.describe_confidence" = 160).range(0, 255).unit(Unit::Count).help("How sure a witness is who hardly saw who did it (255: certain)"));
pub const CONFIDENCE_MUL: Def<f32> = gameplay!(def!(float "ai.gossip.confidence_mul" = 0.7).range(0.0, 1.0).help("How sure one is of what one is told, times how sure the teller is"));
pub const MAX_HOPS: Def<u32> = gameplay!(def!(count "ai.gossip.max_hops" = 3).range(0, 8).unit(Unit::Count).help("How many mouths a deed goes through at most, whatever its kind says"));
pub const SWAP_N: Def<u32> = gameplay!(def!(count "ai.gossip.swap_n" = 2).range(0, 16).unit(Unit::Count).help("Deeds each tells the other at one meeting"));
pub const MIN_SHARE: Def<u32> = gameplay!(def!(count "ai.gossip.min_share_confidence" = 64).range(0, 255).unit(Unit::Count).help("Less sure than this, one does not pass it on"));
pub const SWAP_PERIOD_S: Def<f32> =
    gameplay!(def!(float "ai.gossip.swap_period_s" = 20.0).range(0.1, 600.0).unit(Unit::Seconds).help("Real seconds from one exchange of news to the next while people stand together"));
pub const COMPANY_M: Def<f32> = gameplay!(def!(float "ai.gossip.company_m" = 3.0).range(0.5, 20.0).unit(Unit::Meters).help("How near two people stand to be in company"));

/// This module's tunables (the game's catalog lists them).
pub const MEMORY_TUNABLES: &[&dyn AnyDef] =
    &[&ENABLED, &PER_NPC, &FACTS_MAX, &FORGET_BELOW, &DESCRIBE_CONFIDENCE, &CONFIDENCE_MUL, &MAX_HOPS, &SWAP_N, &MIN_SHARE, &SWAP_PERIOD_S, &COMPANY_M];

/// The values of [`MEMORY_TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct AiMemorySettings {
    pub enabled: bool,
    pub rules: MemoryConfig,
    pub describe_confidence: u8,
    pub swap_period_s: f32,
    pub company_m: f32,
}

impl Default for AiMemorySettings {
    fn default() -> Self {
        Self {
            enabled: ENABLED.default_value(),
            rules: MemoryConfig {
                per_npc: count(PER_NPC.default_value()),
                facts_max: count(FACTS_MAX.default_value()),
                forget_below: FORGET_BELOW.default_value(),
                confidence_mul: CONFIDENCE_MUL.default_value(),
                max_hops: byte(MAX_HOPS.default_value()),
                swap_n: count(SWAP_N.default_value()),
                min_share_confidence: byte(MIN_SHARE.default_value()),
            },
            describe_confidence: byte(DESCRIBE_CONFIDENCE.default_value()),
            swap_period_s: SWAP_PERIOD_S.default_value(),
            company_m: COMPANY_M.default_value(),
        }
    }
}

fn count(n: u32) -> usize {
    usize::try_from(n).unwrap_or(usize::MAX)
}

fn byte(n: u32) -> u8 {
    u8::try_from(n).unwrap_or(u8::MAX)
}

/// Who knows what, and the kinds of deed there are.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct AiMemory {
    pub store: MemoryStore,
    pub kinds: FactKinds,
}

impl AiMemory {
    /// The kinds of `db`; a refused one is an error in the log.
    #[must_use]
    pub fn from_db(db: &RecordDb) -> Self {
        let (kinds, refused) = FactKinds::from_db(db);
        for line in refused {
            log::error!(target: "sf_ai", "{line}");
        }
        Self { store: MemoryStore::default(), kinds }
    }

    /// What dialogue may speak of at `now`; `None` while memory is off.
    #[must_use]
    pub fn recall<'a>(&'a self, settings: &'a AiMemorySettings, now: GameTime) -> Option<Recall<'a>> {
        settings.enabled.then(|| Recall { store: &self.store, rules: self.rules(settings, now) })
    }

    fn rules<'a>(&'a self, settings: &'a AiMemorySettings, now: GameTime) -> MemoryRules<'a> {
        MemoryRules { kinds: &self.kinds, config: &settings.rules, now }
    }
}

/// Somebody did something at a place. A player's deed is seen by who sees the player; anybody else's by who sees that actor.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct AiDeedDone {
    pub deed: Deed,
    pub at: WorldPos,
}

/// `listener` learned of `fact` from `teller`.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AiNewsTold {
    pub teller: ActorKey,
    pub listener: ActorKey,
    pub fact: FactId,
}

/// The concept of the first line of news somebody passes on, before the kind of deed: `chat.gossip.<kind>` (dialogue-exchanges.md).
pub const NEWS_CONCEPT: &str = "chat.gossip.";

impl AiNewsTold {
    /// These two, talking about it for whoever stands near: the teller opens with a line of [`NEWS_CONCEPT`] and the kind. The line's
    /// rule may ask through how many mouths the teller had it (`event.hops`, 0: saw it) and whether anybody told them (`event.teller`).
    /// `None`: the teller has forgotten it since.
    #[must_use]
    pub fn cue(&self, memory: &AiMemory, settings: &AiMemorySettings, now: GameTime, tick: DialogueTick) -> Option<ChatCue> {
        let kind = &memory.store.fact(self.fact)?.deed.kind;
        let known = memory.store.known(self.teller, &memory.rules(settings, now)).into_iter().find(|k| k.fact == self.fact)?;
        let cue = ChatCue::new(self.teller, self.listener, format!("{NEWS_CONCEPT}{kind}"), tick);
        Some(cue.with(event::FACT, FactRef(self.fact.0).to_value()).with(event::TELLER, FactValue::Int(known.heard_from.is_some().into())).with(event::HOPS, FactValue::Int(known.hops.into())))
    }
}

/// Somebody who passes on what they know (module docs). Needs [`AiActor`] and a body: a `Mover`, an `ActionBody` or [`AiStands`].
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AiMingles;

/// The body of somebody no mover moves: where they stand and how they face. Whoever moves or turns them writes it.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct AiStands {
    pub feet: WorldPos,
    pub yaw: f32,
    /// Meters. Its body is solid to sight as the world is, so its look starts at the edge of it (0: no such body).
    pub radius: f32,
}

/// The game's date, as people remember it.
#[must_use]
pub fn today(clock: Option<&GameClock>) -> GameTime {
    clock.map_or_else(GameTime::default, |c| GameTime::from_instant(c.now))
}

/// Memory over ground probe `G` (module docs). Needs [`crate::AiSightPlugin`] of the same probe.
pub struct AiMemoryPlugin<G>(PhantomData<fn() -> G>);

impl<G> Default for AiMemoryPlugin<G> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<G: GroundProbe + Resource> Plugin for AiMemoryPlugin<G> {
    fn build(&self, app: &mut App) {
        app.init_resource::<AiMemory>().init_resource::<AiMemorySettings>().add_message::<AiDeedDone>().add_message::<AiNewsTold>();
        let _ = app.add_tunable(&ENABLED).bind_resource(|s: &mut AiMemorySettings, v| s.enabled = v);
        let _ = app.add_tunable(&PER_NPC).bind_resource(|s: &mut AiMemorySettings, v| s.rules.per_npc = count(v));
        let _ = app.add_tunable(&FACTS_MAX).bind_resource(|s: &mut AiMemorySettings, v| s.rules.facts_max = count(v));
        let _ = app.add_tunable(&FORGET_BELOW).bind_resource(|s: &mut AiMemorySettings, v| s.rules.forget_below = v);
        let _ = app.add_tunable(&DESCRIBE_CONFIDENCE).bind_resource(|s: &mut AiMemorySettings, v| s.describe_confidence = byte(v));
        let _ = app.add_tunable(&CONFIDENCE_MUL).bind_resource(|s: &mut AiMemorySettings, v| s.rules.confidence_mul = v);
        let _ = app.add_tunable(&MAX_HOPS).bind_resource(|s: &mut AiMemorySettings, v| s.rules.max_hops = byte(v));
        let _ = app.add_tunable(&SWAP_N).bind_resource(|s: &mut AiMemorySettings, v| s.rules.swap_n = count(v));
        let _ = app.add_tunable(&MIN_SHARE).bind_resource(|s: &mut AiMemorySettings, v| s.rules.min_share_confidence = byte(v));
        let _ = app.add_tunable(&SWAP_PERIOD_S).bind_resource(|s: &mut AiMemorySettings, v| s.swap_period_s = v);
        let _ = app.add_tunable(&COMPANY_M).bind_resource(|s: &mut AiMemorySettings, v| s.company_m = v);
        let on = |s: Res<AiMemorySettings>| s.enabled;
        app.add_systems(FixedUpdate, (note::<G>.run_if(on_message::<AiDeedDone>), mingle).chain().run_if(on).after(AiPerceptionSystems::Sight));
    }
}

/// Who sees a deed done knows it.
fn note<G: GroundProbe + Resource>(
    mut done: MessageReader<AiDeedDone>,
    who: AiWitnesses<G>,
    settings: Res<AiMemorySettings>,
    clock: Option<Res<GameClock>>,
    mut memory: ResMut<AiMemory>,
) {
    for AiDeedDone { deed, at } in done.read() {
        let culprit = deed.subject.as_player().map_or(PerceptTarget::Actor(deed.subject), PerceptTarget::Player);
        // Whom it was done to is dead or knows it otherwise; the host tells them (`MemoryStore::told`).
        let saw: Vec<_> = who.witnesses(*at, Some(culprit), None).into_iter().filter(|w| w.saw && Some(w.actor) != deed.about).collect();
        if saw.is_empty() {
            continue;
        }
        let AiMemory { store, kinds } = &mut *memory;
        let rules = MemoryRules { kinds, config: &settings.rules, now: today(clock.as_deref()) };
        let Some(fact) = store.record(deed.clone(), &rules) else {
            log::error!(target: "sf_ai", "no kind of deed `{}`", deed.kind);
            continue;
        };
        for w in saw {
            store.witness(w.actor, fact, sure(w.visibility, settings.describe_confidence), &rules);
        }
    }
}

/// How sure somebody is who saw the culprit this well, 0 to 1.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to a byte
fn sure(visibility: f32, least: u8) -> u8 {
    ((visibility * 255.0).round().clamp(0.0, 255.0) as u8).max(least)
}

type Pair = (ActorKey, ActorKey);

/// Who has stood with whom.
#[derive(Default)]
struct Company {
    /// Seconds since the last exchange.
    waited: f32,
    exchange: u64,
    /// In company at the last exchange, and at which exchange they talked last (0: never).
    pairs: BTreeMap<Pair, u64>,
}

type People<'w, 's> =
    Query<'w, 's, (&'static AiActor, AnyOf<(&'static Mover, &'static ActionBody, &'static AiStands)>), (With<AiMingles>, Without<Dormant>)>;

/// People in company tell each other their news (module docs).
fn mingle(
    time: Res<Time<Fixed>>,
    settings: Res<AiMemorySettings>,
    clock: Option<Res<GameClock>>,
    people: People,
    mut company: Local<Company>,
    mut memory: ResMut<AiMemory>,
    mut told: MessageWriter<AiNewsTold>,
) {
    company.waited += time.delta_secs();
    if company.waited < settings.swap_period_s {
        return;
    }
    company.waited = 0.0;
    company.exchange += 1;
    let feet = |(mover, fighter, stands): (Option<&Mover>, Option<&ActionBody>, Option<&AiStands>)| {
        mover.map(|m| m.loco.position).or(fighter.map(|f| f.loco.position)).or(stands.map(|s| s.feet))
    };
    let there: Vec<_> = people.iter().filter_map(|(who, body)| Some((who.0, feet(body)?))).collect();
    let now = together(there, settings.company_m);
    // Together at both ends of the wait; the longest silent first.
    let mut talk: Vec<(u64, Pair)> = now.iter().filter_map(|p| Some((*company.pairs.get(p)?, *p))).collect();
    talk.sort_unstable();
    let mut busy = BTreeSet::new();
    company.pairs = now.into_iter().map(|p| (p, company.pairs.get(&p).copied().unwrap_or(0))).collect();
    let AiMemory { store, kinds } = memory.bypass_change_detection();
    let rules = MemoryRules { kinds, config: &settings.rules, now: today(clock.as_deref()) };
    let mut news = Vec::new();
    for (_, (a, b)) in talk {
        if busy.contains(&a) || busy.contains(&b) {
            continue;
        }
        busy.extend([a, b]);
        let exchange = company.exchange;
        company.pairs.insert((a, b), exchange);
        news.extend(store.swap(a, b, &rules).into_iter().map(|(listener, fact)| AiNewsTold { teller: if listener == a { b } else { a }, listener, fact }));
    }
    if !news.is_empty() {
        memory.set_changed();
        told.write_batch(news);
    }
}

/// The pairs within `near_m` of each other, the lower key first.
fn together(mut there: Vec<(ActorKey, WorldPos)>, near_m: f32) -> BTreeSet<Pair> {
    let x = |p: &WorldPos| p.to_f64().x;
    there.sort_by(|a, b| x(&a.1).total_cmp(&x(&b.1)).then(a.0.cmp(&b.0)));
    let mut pairs = BTreeSet::new();
    for (i, (a, at)) in there.iter().enumerate() {
        for (b, other) in there[i + 1..].iter().take_while(|(_, o)| x(o) - x(at) <= f64::from(near_m)) {
            if at.delta_f32(*other).length() <= near_m {
                pairs.insert((*a.min(b), *a.max(b)));
            }
        }
    }
    pairs
}

/// `get` of the `sf/aimemory` section: `None` while nobody ever did anything.
#[must_use]
pub fn memory_save(world: &World) -> Option<MemoryStore> {
    world.get_resource::<AiMemory>().map(|m| m.store.clone()).filter(|s| *s != MemoryStore::default())
}

/// `set` of the `sf/aimemory` section.
pub fn memory_load(world: &mut World, store: MemoryStore) {
    world.get_resource_or_init::<AiMemory>().store = store;
}
