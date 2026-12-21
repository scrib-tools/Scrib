//! Consumables mid-fight (C32; combat.md "Consumables mid-fight (C32)"): an item-use move (a sheet
//! move with `use_item: (sip: s)`) spends and applies the host's item at its sip tick
//! ([`CombatEvent::ItemUse`]); a move that ends before the sip (a forced reaction, death) sends
//! [`CombatEvent::ItemUseCancelled`]. With [`SPEND_ON_START`] the item is spent on the start tick
//! instead and only applied at the sip. The framework never names items: which stack a use takes
//! is host state.
//!
//! A casting move (`cast: (release: s)`, class `Cast`) runs on the same track: [`CombatEvent::CastStart`]
//! on its first tick, [`CombatEvent::CastRelease`] at the release, [`CombatEvent::CastCancelled`] when it
//! ends before. What is cast, its cost and whether it succeeds are host state too.

use serde::{Deserialize, Serialize};
use sf_action::{ClockTime, RuleKey};
use sf_tunables::{Def, Net, Source, def};

use crate::step::{CombatCtx, CombatEvent, CombatOutput, Unit};

pub const SPEND_ON_START: Def<bool> = def!(bool "combat.use.spend_on_start" = false)
    .help("An item-use move spends its item when it starts (an interrupted drink loses it); off: spent at the sip, an interrupted drink keeps it")
    .source(Source::Owner("2026-11-30 decision 22: lost after the sip tick by default"))
    .net(Net::Gameplay);

/// The pipeline's item-use rule (`Movesets::use_item`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UseTuning {
    pub spend_on_start: bool,
}

impl Default for UseTuning {
    fn default() -> Self {
        Self { spend_on_start: SPEND_ON_START.default_value() }
    }
}

/// What a [`UseRun`] does at its tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum UseKind {
    #[default]
    Item,
    Cast,
}

/// An item-use or casting move in progress, until its sip or release (`FightState::using`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UseRun {
    pub mov: RuleKey,
    /// The item was already spent (on the start tick).
    pub spent: bool,
    /// Move time of the sip (a cast: the release).
    pub sip: ClockTime,
    #[serde(default)]
    pub kind: UseKind,
}

/// Pipeline item 4b, before contacts (a sip and a hit on the same tick: the sip lands): ends a
/// run whose move stopped playing before its sip or release, starts one on such a move's start tick,
/// and sends the sip or release when this tick's clock reaches it.
pub(crate) fn track(ctx: &CombatCtx<'_>, u: &mut Unit<'_>, out: &mut CombatOutput) {
    let who = u.fighter.id;
    if let Some(run) = u.fight.using
        && (u.fighter.dead() || u.output.started || run.mov != u.action.mov)
    {
        u.fight.using = None;
        out.events.push(match run.kind {
            UseKind::Item => CombatEvent::ItemUseCancelled { who },
            UseKind::Cast => CombatEvent::CastCancelled { who },
        });
    }
    if u.fighter.dead() {
        return;
    }
    if u.output.started
        && let Some(spec) = ctx.movesets.spec(u.fighter.moveset, u.action.mov)
        && let Some((kind, sip)) = spec.sip.map(|t| (UseKind::Item, t)).or(spec.release.map(|t| (UseKind::Cast, t)))
    {
        let spent = kind == UseKind::Item && ctx.movesets.use_item.spend_on_start;
        if kind == UseKind::Cast {
            out.events.push(CombatEvent::CastStart { who });
        } else if spent {
            out.events.push(CombatEvent::ItemUse { who, spend: true, apply: false });
        }
        u.fight.using = Some(UseRun { mov: u.action.mov, spent, sip, kind });
    }
    if let Some(run) = u.fight.using
        && u.output.clock.1 >= run.sip
    {
        u.fight.using = None;
        out.events.push(match run.kind {
            UseKind::Item => CombatEvent::ItemUse { who, spend: !run.spent, apply: true },
            UseKind::Cast => CombatEvent::CastRelease { who },
        });
    }
}
