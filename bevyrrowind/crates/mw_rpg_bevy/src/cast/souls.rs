//! Soul Trap (crafting-adapter.md "Soul capture"): a creature that dies while someone's trap is on it leaves its soul in the
//! smallest empty gem of their bag that is large enough ([`mw_rpg::trap_soul`]). Off (`magic.souls.enabled`, the default
//! until the owner has tried it) nothing is trapped, and no gem recharges anything ([`crate::recharge`]).
//!
//! - **A death** is `Depleted` of an actor's health, told once when it happens: a corpse that streams in or is loaded tells
//!   nothing. One that is up again before its soul went keeps it.
//! - **[`GRACE_TICKS`]:** what a killing blow casts lands after the death, so the dead are watched for a few ticks more.
//! - **Whose:** the caster of the trap that landed first and has a gem for it, player or not; one death, one soul. A
//!   creature or NPC has a bag only once it has a store.
//! - **People** have no soul, nor has a creature whose record gives it none.
//!
//! Ported from `OpenMW` `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f` `apps/openmw/mwmechanics/actors.cpp` `soulTrap` 166-230 and
//! `killDeadActors` 1831-1833. Not as there: the grace, and no particles or sound yet.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use mw_effects::SOUL_TRAP;
use sf_character_bevy::Character;
use sf_effects_bevy::sf_effects::EffectKey;
use sf_effects_bevy::{EffectIndex, EffectSystems, Effects};
use sf_stats_bevy::sf_stats::{Role, StatEvent, StatOwner};
use sf_stats_bevy::{StatIndex, StatMessage, StatSystems, StatTableRes, StatTick, Stats};
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, def};
use sf_ui_bevy::Toasts;

use super::EffectsOff;
use super::strikes::loadout_of;
use crate::dialogue::{Rpg, gmst_text};
use crate::inventory::ItemRecords;

pub const ENABLED: Def<bool> = def!(bool "magic.souls.enabled" = false)
    .help("A creature that dies under Soul Trap leaves its soul in the caster's smallest gem that is large enough, and Use on a filled gem recharges an item; off: neither")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// Soul Trap's tunables (the game catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED];

/// How long after a death a trap still counts.
// tunables: const (the order of the fixed tick: a strike's effects land one or two ticks after the blow that killed)
const GRACE_TICKS: u32 = 4;

/// The live values of [`TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoulSettings {
    pub enabled: bool,
}

impl Default for SoulSettings {
    fn default() -> Self {
        Self { enabled: ENABLED.default_value() }
    }
}

/// Registers the trap ([`super::add`] calls it).
pub(super) fn add(app: &mut App) {
    app.init_resource::<SoulSettings>()
        .init_resource::<EffectsOff>()
        .register_tunables(TUNABLES)
        .add_systems(FixedUpdate, trap_souls.after(EffectSystems::Out).after(StatSystems::Events));
    let _ = app.add_tunable(&ENABLED).bind_resource(|s: &mut SoulSettings, v| s.enabled = v).bind_resource(|off: &mut EffectsOff, v| off.set(EffectKey::new(SOUL_TRAP), !v));
}

/// The souls of this tick's dead, and of those of the last few (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn trap_souls(
    mut events: MessageReader<StatMessage>,
    (settings, tick): (Res<SoulSettings>, Res<StatTick>),
    (table, index, sheets): (Option<Res<StatTableRes>>, Option<Res<StatIndex>>, Query<&Stats>),
    effects: Res<EffectIndex>,
    victims: Query<(&Effects, &Character)>,
    records: Option<Res<ItemRecords>>,
    rpg: Option<ResMut<Rpg>>,
    mut toasts: Option<ResMut<Toasts>>,
    mut dying: Local<Vec<(StatOwner, u32)>>,
) {
    let (true, Some(table), Some(records), Some(mut rpg)) = (settings.enabled, table, records, rpg) else {
        events.clear();
        dying.clear();
        return;
    };
    let health = table.0.role(Role::Health);
    for StatMessage(event) in events.read() {
        if let StatEvent::Depleted { owner: owner @ StatOwner::Actor(_), pool, .. } = event
            && Some(*pool) == health
            && !dying.iter().any(|(o, _)| o == owner)
        {
            dying.push((*owner, tick.0));
        }
    }
    let trap = EffectKey::new(SOUL_TRAP);
    dying.retain(|(owner, died)| {
        let Some((fx, character)) = effects.get(*owner).and_then(|e| victims.get(e).ok()) else { return false };
        let Character::Record { id, .. } = character else { return false };
        let Some((_, creature)) = mw_actors::leveled_pick(&records.0, id) else { return false };
        if mw_rpg::soul_size(&records.0, &creature).is_none() || !super::is_dead(*owner, Some(&table), index.as_deref(), &sheets) {
            return false;
        }
        let trapped = fx.active.sources().iter().filter(|s| s.effects.iter().any(|e| e.effect == trap && e.phase.is_live()));
        for caster in trapped.filter_map(|s| s.caster) {
            match loadout_of(&mut rpg.state, caster).and_then(|bag| mw_rpg::trap_soul(&records.0, bag, &creature)) {
                Some(Ok(gem)) => {
                    info!("soul trap: {creature} in {gem:?} of {caster:?}");
                    if matches!(caster, StatOwner::Player(_))
                        && let Some(toasts) = toasts.as_mut()
                    {
                        toasts.push(gmst_text(&records.0, "sSoultrapSuccess", "Your spell has successfully trapped a soul."));
                    }
                    return false;
                }
                Some(Err(e)) => warn!("soul trap: {creature} for {caster:?}: {e:?}"),
                None => {}
            }
        }
        tick.0.saturating_sub(*died) < GRACE_TICKS
    });
}
