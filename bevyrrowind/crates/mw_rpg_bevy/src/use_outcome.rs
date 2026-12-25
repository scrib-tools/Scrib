//! The game's part of a use's record (`IN49b`; superfargoth `interaction-outcomes.md`): what `sf.interact.outcome`
//! asks of the host, and why a use was refused.
//!
//! - **Pay first** ([`afford`], the last gate): a use whose `takes` the player cannot pay is refused; nothing changes.
//!   Two uses of one frame share what is in the bag. A script's use passes the same gate.
//! - **The player's part** ([`exchange`]): `takes`, `gives`, `stats` (pools only), `say` as a toast. Anyone else's use:
//!   nothing of these.
//! - **For all to notice** ([`present`]), whoever used it: `sound` and `effect`, at the object. The player's own hand on it
//!   (not a link's use) asks for the gesture (`clip`, or a reach: `mw_player_bevy::use_gesture`).
//! - **A use that goes on** (`held`): its `sound` is a loop until it ends ([`crate::use_loop`]), its gesture lasts as long.
//! - **Screens** (`opens`): only the player's own hand opens one, as [`UseScreenAsked`]. Each screen gives its name
//!   ([`add_screen`]) and reads the message in its own file, where its own rules may still refuse, on screen.
//! - **Refusals** ([`tell`]): the record's text, else the game's for a lock, a trap and an unpaid price.
//! - A name nobody knows is logged once per record and left out; an unknown item in `takes` can never be paid.

use std::collections::{BTreeMap, BTreeSet};

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_log::warn;
use bevy_math::IVec3;
use mw_game_core::player::HOST_KEY;
use mw_interaction_bevy::ride::RideWord;
use mw_player_bevy::Focus;
use mw_player_bevy::use_gesture::UseGestureAsked;
use sf_audio_bevy::{AudioBank, AudioCues, PlaySound, SoundAt};
use mw_rpg::gold_as_001;
use sf_coords::WorldPos;
use sf_fx::{FX_USES, FxPlace, FxRequest, PlayFx};
use sf_interaction_bevy::sf_interaction::{HostEffects, TagId};
use sf_interaction_bevy::{
    ActivationSystems, InteractionData, InteractionDefs, InteractionFrames, InteractionStateTags, OutcomeRequested, OutcomeSystems,
    PendingUses, UseRefused, meant_verb,
};
use sf_records::RecordId;
use sf_rpg::{Attrs, Holder, PlayerId, RpgCommand};
use sf_script_bevy::PLAYER;
use sf_stats_bevy::StatCommand;
use sf_stats_bevy::sf_stats::{CauseKind, StatKind, StatOp, StatOwner};
use sf_ui_bevy::{Toasts, UiLocalizer};
use sf_tunables_bevy::TunablesAppExt;
use sf_world::PlacementId;
use sf_world_bevy::WorldOrigin;
use sf_world_bevy::coords::origin_relative;

use crate::dialogue::Rpg;
use crate::inventory::{ItemRecords, TakeKind, give};
use crate::stats::MwStats;

/// The refusals the game words itself: reason and text key (`move_*`, `climb_*`: `mw_interaction_bevy`).
const REASONS: [(&str, &str); 15] = [
    ("locked", "use-refused-locked"),
    ("trap_sprung", "use-refused-trap"),
    (UNPAID, UNPAID),
    ("move_seated", "use-refused-move-seated"),
    ("move_in_use", "use-refused-move-in-use"),
    ("move_too_heavy", "use-refused-move-heavy"),
    ("move_stuck", "use-refused-move-stuck"),
    ("climb_carrying", "use-refused-climb-carrying"),
    ("climb_seated", "use-refused-move-seated"),
    ("climb_in_use", "use-refused-climb-in-use"),
    ("climb_climbing", "use-refused-climb-climbing"),
    ("ride_carrying", "use-refused-ride-carrying"),
    ("ride_seated", "use-refused-move-seated"),
    ("ride_climbing", "use-refused-climb-climbing"),
    ("ride_riding", "use-refused-ride-riding"),
];
const UNPAID: &str = "use-refused-unpaid";

/// The player's own use of an object whose record `opens` a screen: that screen's owner opens it, or says why not.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct UseScreenAsked {
    pub player: PlayerId,
    /// The name the record gives: one of [`UseScreens`].
    pub screen: String,
    pub target: PlacementId,
}

/// The screens a record's `opens` can name: each owner's own word ([`add_screen`]).
#[derive(Resource, Clone, Debug, Default)]
pub struct UseScreens(BTreeSet<&'static str>);

/// Bound live from `fx.uses.enabled`: whether a use shows its record's `effect`.
#[derive(Resource)]
pub(crate) struct UsesShow(bool);

/// `screen` can be named by a record; who calls this reads [`UseScreenAsked`].
pub fn add_screen(app: &mut App, screen: &'static str) {
    app.add_message::<UseScreenAsked>().init_resource::<UseScreens>();
    app.world_mut().resource_mut::<UseScreens>().0.insert(screen);
}

pub fn add(app: &mut App) {
    crate::use_loop::add(app);
    app.insert_resource(UsesShow(FX_USES.default_value()));
    let _ = app.add_tunable(&FX_USES).bind_resource(|s: &mut UsesShow, v| s.0 = v);
    app.init_resource::<UseScreens>()
        .add_message::<UseScreenAsked>()
        .add_message::<RideWord>()
        .add_message::<PlaySound>()
        .add_message::<StatCommand>()
        .add_message::<FxRequest>()
        .add_message::<UseGestureAsked>()
        .add_systems(Update, afford.in_set(ActivationSystems::Gates).after(OutcomeSystems::Gate))
        .add_systems(Update, ((exchange, present).after(OutcomeSystems::Apply), tell.after(ActivationSystems::Default)));
}

/// What was logged already, by record.
type Logged<'s> = Local<'s, BTreeSet<(RecordId, String)>>;

fn issue(logged: &mut BTreeSet<(RecordId, String)>, outcome: &RecordId, what: String) {
    if logged.insert((outcome.clone(), what.clone())) {
        warn!("interact: sf.interact.outcome {outcome}: {what}");
    }
}

/// What `effects` takes, by item: two names of one item (gold) are one price.
fn price(effects: &HostEffects) -> BTreeMap<RecordId, u32> {
    let mut price = BTreeMap::new();
    for (item, n) in &effects.takes {
        let sum = price.entry(gold_as_001(&RecordId::new(item))).or_insert(0_u32);
        *sum = sum.saturating_add(*n);
    }
    price
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn afford(
    (data, defs, items): (Res<InteractionData>, Res<InteractionDefs>, Option<Res<ItemRecords>>),
    rpg: Option<Res<Rpg>>,
    mut pending: ResMut<PendingUses>,
    mut logged: Logged,
    state: Res<InteractionStateTags>,
) {
    let mut spent: BTreeMap<RecordId, u64> = BTreeMap::new();
    for u in pending.uses_mut().iter_mut().filter(|u| u.activation.actor == PLAYER && u.refused().is_none()) {
        let target = PlacementId(u.activation.target.0);
        let Some(def) = defs.get(target) else { continue };
        let verb = meant_verb(u.verb, def, state.tags(target));
        let Some(outcome) = verb.and_then(|v| data.outcome(def, v)) else { continue };
        let price = price(&outcome.host);
        for item in price.keys().filter(|i| items.as_ref().is_some_and(|r| r.kind(i) != Some(TakeKind::Item))) {
            issue(&mut logged, &outcome.id, format!("takes: no item \"{item}\""));
        }
        let has = |item: &RecordId| rpg.as_ref().map_or(0, |r| r.state.pc.loadout.count(item));
        if price.iter().any(|(item, n)| has(item) < u64::from(*n) + spent.get(item).copied().unwrap_or(0)) {
            u.refuse(TagId::of(UNPAID));
        } else {
            for (item, n) in price {
                *spent.entry(item).or_default() += u64::from(n);
            }
        }
    }
}

pub(crate) type Texts<'w> = (Option<ResMut<'w, Toasts>>, Option<Res<'w, UiLocalizer>>);

pub(crate) fn toast((toasts, localizer): &mut Texts<'_>, key: &str) {
    if let (Some(t), Some(l)) = (toasts.as_mut(), localizer.as_ref()) {
        t.push(l.0.format(key, None).into_owned());
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn tell(mut refused: MessageReader<UseRefused>, mut mounts: MessageReader<RideWord>, data: Res<InteractionData>, mut texts: Texts) {
    for word in mounts.read() {
        toast(&mut texts, word.0);
    }
    for r in refused.read().filter(|r| r.activation.actor == PLAYER) {
        let own = || REASONS.iter().find(|(reason, _)| TagId::of(reason) == r.reason).map(|(_, key)| *key);
        if let Some(key) = data.reason_text(r.reason).or_else(own) {
            toast(&mut texts, key);
        }
    }
}

/// The player's part (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn exchange(
    mut asked: MessageReader<OutcomeRequested>,
    (items, stats): (Option<Res<ItemRecords>>, Option<Res<MwStats>>),
    mut rpg: Option<ResMut<Rpg>>,
    mut texts: Texts,
    mut pools: MessageWriter<StatCommand>,
    mut logged: Logged,
) {
    for o in asked.read().filter(|o| o.actor == PLAYER) {
        let e = &o.effects;
        let price = price(e);
        if !price.is_empty() || !e.gives.is_empty() {
            let Some(rpg) = rpg.as_mut() else { continue };
            if price.iter().any(|(item, n)| rpg.state.pc.loadout.count(item) < u64::from(*n)) {
                issue(&mut logged, &o.outcome, "a use the player cannot pay does nothing for them".into());
                continue;
            }
            for (item, count) in price {
                let holder = Holder::Player(PlayerId::HOST);
                if let Err(e) = rpg.state.pc.apply(RpgCommand::RemoveItem { holder, item, count }) {
                    issue(&mut logged, &o.outcome, format!("takes: {e:?}"));
                }
            }
            for (name, count) in &e.gives {
                let item = RecordId::new(name);
                if items.as_ref().is_some_and(|r| r.kind(&item) == Some(TakeKind::Item)) {
                    give(&mut rpg.state, PlayerId::HOST, &item, *count, Attrs::new());
                } else {
                    issue(&mut logged, &o.outcome, format!("gives: no item {name:?}"));
                }
            }
        }
        let mut ops = Vec::new();
        for (name, delta) in &e.stats {
            let table = stats.as_ref().map(|s| &s.table.table);
            match table.and_then(|t| t.find(name).filter(|i| matches!(t.def(*i).kind, StatKind::Pool { .. }))) {
                Some(pool) => ops.push(StatOp::PoolAdjust { pool, delta: *delta, below_zero: false, above_max: false }),
                None => issue(&mut logged, &o.outcome, format!("stats: no pool {name:?}")),
            }
        }
        if !ops.is_empty() {
            pools.write(StatCommand::new(StatOwner::Player(HOST_KEY), CauseKind::Rules, ops));
        }
        if let Some(key) = &e.say {
            toast(&mut texts, key);
        }
    }
}

/// What anyone near notices (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn present(
    mut asked: MessageReader<OutcomeRequested>,
    (cues, bank): (Option<Res<AudioCues>>, Option<Res<AudioBank>>),
    (frames, origin): (Res<InteractionFrames>, Option<Res<WorldOrigin>>),
    (focus, shows): (Option<Res<Focus>>, Res<UsesShow>),
    (mut sounds, mut effects, mut gestures): (MessageWriter<PlaySound>, MessageWriter<FxRequest>, MessageWriter<UseGestureAsked>),
    (screens, mut opened): (Res<UseScreens>, MessageWriter<UseScreenAsked>),
    (mut commands, mut logged): (Commands, Logged),
) {
    for o in asked.read() {
        let e = &o.effects;
        let place = frames.current(o.target).map(|f| WorldPos::from_f64(f.translation.as_dvec3()));
        if let Some(name) = &e.sound {
            let cue = RecordId::new(name);
            let known = cues.as_ref().is_some_and(|c| c.0.groups.contains_key(&cue)) || bank.as_ref().is_some_and(|b| b.0.get(&cue).is_some());
            if !known {
                issue(&mut logged, &o.outcome, format!("sound: no cue {name:?}"));
            } else if let Some(held) = o.held {
                crate::use_loop::start(&mut commands, cue, held, o.target);
            } else if let Some(place) = place {
                let cell = origin.as_ref().map_or(IVec3::ZERO, |o| o.cell);
                sounds.write(PlaySound { cue, at: SoundAt::Point(origin_relative(cell, place)) });
            }
        }
        if let (true, Some(name), Some(place)) = (shows.0, &e.effect, place) {
            effects.write(PlayFx::new(RecordId::new(name), FxPlace::World(place)).into());
        }
        if o.actor == PLAYER && o.by_hand {
            // Where the eye rests on it, else where it stands.
            let seen = focus.as_ref().filter(|f| f.hit.is_some_and(|h| h.handle.0 == o.target.0)).and_then(|f| f.at);
            if let Some(at) = seen.or(place) {
                gestures.write(UseGestureAsked { clip: e.clip.clone(), at, held: o.held });
            }
        }
        if let Some(name) = &e.opens {
            if !screens.0.contains(name.as_str()) {
                issue(&mut logged, &o.outcome, format!("opens: no screen {name:?} (known: {:?})", screens.0));
            } else if o.actor == PLAYER && o.by_hand {
                opened.write(UseScreenAsked { player: PlayerId::HOST, screen: name.clone(), target: o.target });
            }
        }
    }
}

#[cfg(test)]
#[path = "use_outcome_tests.rs"]
mod tests;
