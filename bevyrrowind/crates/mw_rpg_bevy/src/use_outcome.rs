//! The game's part of a use's record (`IN49b`; superfargoth `interaction-outcomes.md`): what `sf.interact.outcome`
//! asks of the host for the player, and why a use was refused.
//!
//! - **Pay first** ([`afford`], the last gate): a use whose `takes` the player cannot pay is refused; nothing changes.
//!   Two uses of one frame share what is in the bag.
//! - **Carry out** ([`carry_out`]): `takes`, `gives`, `stats` (pools only), `say` as a toast, `sound`. An item, pool or
//!   sound nobody knows is logged once and left out.
//! - **Refusals** ([`tell`]): the record's text, else the game's for a lock, a trap and an unpaid price.
//! - Anyone but the player: nothing here (states and noise are the shell's). Not built: `effect`, `clip`, `opens`
//!   (logged once per record).

use std::collections::{BTreeMap, BTreeSet};

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_log::warn;
use mw_game_core::player::HOST_KEY;
use sf_audio_bevy::{AudioBank, AudioCues, PlaySound, SoundAt};
use sf_interaction_bevy::sf_interaction::TagId;
use sf_interaction_bevy::{
    ActivationSystems, InteractionData, InteractionDefs, OutcomeRequested, OutcomeSystems, PendingUses, UseRefused,
};
use sf_records::RecordId;
use sf_rpg::{Attrs, Holder, PlayerId, RpgCommand};
use sf_script_bevy::PLAYER;
use sf_stats_bevy::StatCommand;
use sf_stats_bevy::sf_stats::{CauseKind, StatKind, StatOp, StatOwner};
use sf_ui_bevy::{Toasts, UiLocalizer};
use sf_world::PlacementId;

use crate::dialogue::Rpg;
use crate::inventory::{ItemRecords, TakeKind, give, gold_as_001};
use crate::stats::MwStats;

/// The refusals the game words itself: reason and text key.
const REASONS: [(&str, &str); 3] =
    [("locked", "use-refused-locked"), ("trap_sprung", "use-refused-trap"), (UNPAID, UNPAID)];
const UNPAID: &str = "use-refused-unpaid";

pub fn add(app: &mut App) {
    app.add_message::<PlaySound>()
        .add_message::<StatCommand>()
        .add_systems(Update, afford.in_set(ActivationSystems::Gates).after(OutcomeSystems::Gate))
        .add_systems(Update, (carry_out.after(OutcomeSystems::Apply), tell.after(ActivationSystems::Default)));
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn afford(data: Res<InteractionData>, defs: Res<InteractionDefs>, rpg: Option<Res<Rpg>>, mut pending: ResMut<PendingUses>) {
    let mut spent: BTreeMap<RecordId, u64> = BTreeMap::new();
    for u in pending.uses_mut().iter_mut().filter(|u| u.activation.actor == PLAYER && u.refused().is_none()) {
        let Some((def, verb)) = defs.get(PlacementId(u.activation.target.0)).zip(u.verb) else { continue };
        let Some(outcome) = data.outcome(def, verb) else { continue };
        let takes = || outcome.host.takes.iter().map(|(item, n)| (gold_as_001(&RecordId::new(item)), u64::from(*n)));
        let has = |item: &RecordId| rpg.as_ref().map_or(0, |r| r.state.pc.loadout.count(item));
        if takes().any(|(item, n)| has(&item) < n + spent.get(&item).copied().unwrap_or(0)) {
            u.refuse(TagId::of(UNPAID));
        } else {
            takes().for_each(|(item, n)| *spent.entry(item).or_default() += n);
        }
    }
}

type Texts<'w> = (Option<ResMut<'w, Toasts>>, Option<Res<'w, UiLocalizer>>);

fn toast((toasts, localizer): &mut Texts<'_>, key: &str) {
    if let (Some(t), Some(l)) = (toasts.as_mut(), localizer.as_ref()) {
        t.push(l.0.format(key, None).into_owned());
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn tell(mut refused: MessageReader<UseRefused>, data: Res<InteractionData>, mut texts: Texts) {
    for r in refused.read().filter(|r| r.activation.actor == PLAYER) {
        let own = || REASONS.iter().find(|(reason, _)| TagId::of(reason) == r.reason).map(|(_, key)| *key);
        if let Some(key) = data.reason_text(r.reason).or_else(own) {
            toast(&mut texts, key);
        }
    }
}

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::type_complexity)] // system parameters
fn carry_out(
    mut asked: MessageReader<OutcomeRequested>,
    (items, stats, cues, bank): (Option<Res<ItemRecords>>, Option<Res<MwStats>>, Option<Res<AudioCues>>, Option<Res<AudioBank>>),
    mut rpg: Option<ResMut<Rpg>>,
    mut texts: Texts,
    mut sounds: MessageWriter<PlaySound>,
    mut pools: MessageWriter<StatCommand>,
    mut logged: Local<BTreeSet<(RecordId, String)>>,
) {
    for o in asked.read().filter(|o| o.actor == PLAYER) {
        let mut issue = |what: String| {
            if logged.insert((o.outcome.clone(), what.clone())) {
                warn!("interact: sf.interact.outcome {}: {what}", o.outcome);
            }
        };
        let e = &o.effects;
        if let Some(rpg) = rpg.as_mut() {
            for (item, count) in &e.takes {
                let item = gold_as_001(&RecordId::new(item));
                let holder = Holder::Player(PlayerId::HOST);
                if let Err(e) = rpg.state.pc.apply(RpgCommand::RemoveItem { holder, item, count: *count }) {
                    issue(format!("takes: {e:?}"));
                }
            }
            for (name, count) in &e.gives {
                let item = RecordId::new(name);
                if items.as_ref().is_some_and(|r| r.kind(&item) == Some(TakeKind::Item)) {
                    give(&mut rpg.state, PlayerId::HOST, &item, *count, Attrs::new());
                } else {
                    issue(format!("gives: no item {name:?}"));
                }
            }
        }
        let mut ops = Vec::new();
        for (name, delta) in &e.stats {
            let table = stats.as_ref().map(|s| &s.table.table);
            match table.and_then(|t| t.find(name).filter(|i| matches!(t.def(*i).kind, StatKind::Pool { .. }))) {
                Some(pool) => ops.push(StatOp::PoolAdjust { pool, delta: *delta, below_zero: false, above_max: false }),
                None => issue(format!("stats: no pool {name:?}")),
            }
        }
        if !ops.is_empty() {
            pools.write(StatCommand::new(StatOwner::Player(HOST_KEY), CauseKind::Rules, ops));
        }
        if let Some(key) = &e.say {
            toast(&mut texts, key);
        }
        if let Some(name) = &e.sound {
            let cue = RecordId::new(name);
            if cues.as_ref().is_some_and(|c| c.0.groups.contains_key(&cue)) || bank.as_ref().is_some_and(|b| b.0.get(&cue).is_some()) {
                sounds.write(PlaySound { cue, at: SoundAt::Listener });
            } else {
                issue(format!("sound: no cue {name:?}"));
            }
        }
        for (field, value) in [("effect", &e.effect), ("clip", &e.clip), ("opens", &e.opens)] {
            if let Some(name) = value {
                issue(format!("{field}: {name:?} is not carried out by the game yet"));
            }
        }
    }
}
