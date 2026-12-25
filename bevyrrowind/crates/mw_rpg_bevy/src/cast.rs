//! Spellcasting on the host (effects-adapter.md "Casting rules", slice A5a): a player's cast
//! request becomes the framework's `Cast` op on the player's effects, and touch casts land on
//! their contact. The player's input, readied spell and feedback: [`readied`].
//!
//! - **Request, then host** (effects.md "Co-op": clients send intents, the host makes ops): a
//!   [`CastRequest`] (player, spell id, the contact the caller found) becomes
//!   `EffectCommand(Player(HOST_KEY), [Cast { source, target, rolls }])` in
//!   [`apply_cast_requests`] (`Update`); the step checks the book, a power's recharge on
//!   `EffectClock`, then the game's cast model ([`crate::effects::add`]: modern,
//!   `mw_effects::MwModernEffectRules`), spends the cost from the magicka and lands the self
//!   entries on the caster at once, on the next fixed tick.
//! - **Delivery** ([`deliver_casts`], `EffectSystems::Requests`): touch entries come back as
//!   `EffectRequest::Touch { target, delivery }` and land on that target with the caster's seed
//!   (`Delivery::inflict`, one fixed tick later); target entries come back as
//!   `EffectRequest::Launch` and fly as one bolt, which lands them on whom it hits ([`bolts`]);
//!   what is seen of it: [`bolt_look`], and its particles, as those of every cast: [`fx`].
//! - **Outcome** ([`report_casts`]): the player's refused and failed casts are logged; the words on screen are
//!   [`readied`]'s.
//! - **Skill use** ([`spell_skill_uses`], `FixedUpdate` after `EffectSystems::Out`): a successful
//!   cast by the player of a source of class `Cast` (a SPEL of type Spell) without the always
//!   succeeds flag (`spellIncreasesSkill`, `OpenMW` `ca5e2576` `spellutil.cpp:332-335`) uses the
//!   school skill the cast chance picks (`mw_effects::spell_school`: the weakest school of its
//!   effects, `spellutil.cpp:225-262`), `Spellcast_Success` 0 (`spellcasting.cpp:374-375`).
//!   Powers, abilities and scrolls train nothing, as there.
//! - **Dev** ([`console_cast`]): the console's `cast <spell>` (`mw_devtools_bevy`) sends a
//!   request from the player at the click-selected actor, learning the spell first if the book
//!   lacks it (a dev shortcut; vanilla's console has `AddSpell` for that).
//!
//! - **Items** ([`items`]): an item whose enchantment is cast by hand is readied and cast the same way, on its charge.
//! - **Souls** ([`souls`]): a creature that dies under Soul Trap fills a gem of the caster.
//! - **Strikes** ([`strikes`]): a landed blow casts what its weapon carries.
//!
//! - **Words** ([`words`]): a spell made of words, on its own casting clock.
//!
//! Not yet: breaking Invisibility on a cast (A7), NPC casts (AI).

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_log::prelude::*;
use mw_game_core::player::HOST_KEY;
use sf_combat_bevy::CombatSystems;
use sf_effects_bevy::sf_effects::{EffectEvent, EffectOp, EffectRequest, RollSeed};
use sf_effects_bevy::{
    CastCommand, EffectCommand, EffectIndex, EffectMessage, EffectRequestMessage, EffectSystems, Effects,
    SourceTableRes, WordsEnabled,
};
use sf_records::RecordId;
use sf_rpg::PlayerId;
use sf_effects_bevy::sf_effects::{CastInput, CastQuery, EffectKey, SourceClass};
use sf_effects_bevy::EffectTableRes;
use sf_stats_bevy::sf_stats::{CauseKind, Role, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatIndex, StatTableRes, StatTick, Stats};
use sf_tunables_bevy::rest::when;

use crate::effects::{MwEffectGmstRes, MwEffectsRes};

pub mod bolt_look;
pub mod bolts;
pub mod fx;
pub mod harm;
pub mod items;
pub mod make;
pub mod readied;
pub mod souls;
pub mod strikes;
pub mod words;
pub mod world;

/// `Spellcast_Success`, the SKIL use kind of a school skill (`components/esm3/loadskil.hpp`).
// tunables: const (record format fact)
pub const SPELLCAST_SUCCESS: u8 = 0;

/// Salt bit of a cast's seed, so a cast and a drink on the same tick roll apart.
const CAST_SEED_SALT: u64 = 1 << 31;

/// A player casts a spell or power of their book at the release moment. `target` is the actor
/// the caller found in contact (touch entries land on it); `None` drops the touch entries.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct CastRequest {
    pub player: PlayerId,
    pub source: RecordId,
    pub target: Option<StatOwner>,
}

/// Effects that are built but switched off in this run. Whoever offers magic says of them what it says of one not built
/// ([`crate::magic_window`]). The switch of an effect keeps its entry.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct EffectsOff(std::collections::BTreeSet<EffectKey>);

impl EffectsOff {
    pub(crate) fn has(&self, effect: &EffectKey) -> bool {
        self.0.contains(effect)
    }

    pub(crate) fn set(&mut self, effect: EffectKey, off: bool) {
        if off {
            self.0.insert(effect);
        } else {
            self.0.remove(&effect);
        }
    }
}

/// Fixed tick: what only listens to the effects of the tick; it starts when there was one.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct HearsEffects;

/// The request, delivery and reports (on the effects layer: [`crate::effects::add`] calls it).
pub fn add(app: &mut App) {
    app.add_message::<CastRequest>()
        .add_systems(Update, (apply_cast_requests.run_if(when(on_message::<CastRequest>)), report_casts))
        .add_systems(FixedUpdate, deliver_casts.in_set(EffectSystems::Requests).before(CombatSystems::Launch).run_if(when(on_message::<EffectRequestMessage>)))
        .configure_sets(FixedUpdate, HearsEffects.after(EffectSystems::Out).run_if(when(on_message::<EffectMessage>)))
        .add_systems(FixedUpdate, spell_skill_uses.in_set(HearsEffects));
    bolts::add(app);
    bolt_look::add(app);
    fx::add(app);
    harm::add(app);
    items::add(app);
    strikes::add(app);
    souls::add(app);
    readied::add(app);
    words::add(app);
    make::add(app);
    world::add(app);
}

/// The effect tables a cast's school is read from.
#[derive(bevy_ecs::system::SystemParam)]
pub struct CastSchool<'w> {
    sources: Option<Res<'w, SourceTableRes>>,
    defs: Option<Res<'w, EffectTableRes>>,
    fx: Option<Res<'w, MwEffectsRes>>,
    gmst: Option<Res<'w, MwEffectGmstRes>>,
    table: Option<Res<'w, StatTableRes>>,
    index: Option<Res<'w, StatIndex>>,
}

/// The player's successful spell casts train their school (module docs, "Skill use").
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn spell_skill_uses(
    mut events: MessageReader<EffectMessage>,
    school: CastSchool,
    sheets: Query<&Stats>,
    mut out: MessageWriter<StatCommand>,
) {
    let player = StatOwner::Player(HOST_KEY);
    let (Some(sources), Some(defs), Some(fx), Some(gmst), Some(table), Some(index)) =
        (&school.sources, &school.defs, &school.fx, &school.gmst, &school.table, &school.index)
    else {
        events.clear();
        return;
    };
    for EffectMessage(event) in events.read() {
        let EffectEvent::CastSucceeded { caster, source, tick } = event else { continue };
        if *caster != player {
            continue;
        }
        let Some(def) = sources.0.get(source) else { continue };
        if def.class != SourceClass::Cast || def.flags.always_succeeds {
            continue;
        }
        let Some(stats) = index.get(player).and_then(|e| sheets.get(e).ok()) else { continue };
        let q = CastQuery {
            defs: &defs.0,
            source,
            class: def.class,
            entries: &def.effects,
            cost: def.cost,
            pool: None,
            always_succeeds: false,
            cooldown: def.cooldown,
            ready_at: None,
            tick: *tick,
            caster: stats.sheet.view(&table.0),
            skill: None,
        };
        let Some(skill) = mw_effects::spell_school(&fx.0, gmst.0, &q).and_then(|k| table.0.find(k.as_str())) else {
            continue;
        };
        let op = StatOp::UseSkill { skill, use_kind: SPELLCAST_SUCCESS, scale: 1.0 };
        out.write(StatCommand::new(player, CauseKind::Rules, vec![op]));
    }
}

/// Whether `owner`'s health is depleted; without stats nobody is dead.
fn is_dead(owner: StatOwner, table: Option<&StatTableRes>, index: Option<&StatIndex>, sheets: &Query<&Stats>) -> bool {
    let dead = || {
        let (table, sheet) = (table?, sheets.get(index?.get(owner)?).ok()?);
        Some(sheet.view(&table.0).is_depleted(table.0.role(Role::Health)?))
    };
    dead().unwrap_or(false)
}

/// Host side of [`CastRequest`] (see the module docs). Only the host player casts here, and only alive: a heal
/// from a dead caster would bring them back (BG-372).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn apply_cast_requests(
    mut requests: MessageReader<CastRequest>,
    tick: Option<Res<StatTick>>,
    table: Option<Res<StatTableRes>>,
    index: Option<Res<StatIndex>>,
    sheets: Query<&Stats>,
    mut commands: MessageWriter<EffectCommand>,
) {
    let tick = tick.map_or(0, |t| t.0);
    let owner = StatOwner::Player(HOST_KEY);
    let dead = is_dead(owner, table.as_deref(), index.as_deref(), &sheets);
    for (n, request) in requests.read().enumerate() {
        if request.player != PlayerId::HOST {
            warn!("cast: player {:?} is not on this host", request.player);
            continue;
        }
        if dead {
            info!("cast: {} refused, the caster is dead", request.source);
            continue;
        }
        let rolls = RollSeed((u64::from(tick) << 32) | CAST_SEED_SALT | n as u64);
        let op = EffectOp::Cast {
            source: request.source.clone(),
            target: request.target,
            rolls,
        };
        commands.write(EffectCommand::new(owner, vec![op]));
    }
}

/// Touch entries land on their contact; target entries leave as a bolt.
pub fn deliver_casts(
    mut requests: MessageReader<EffectRequestMessage>,
    mut commands: MessageWriter<EffectCommand>,
    mut launcher: bolts::Launcher,
) {
    for EffectRequestMessage(request) in requests.read() {
        match request {
            EffectRequest::Touch { target, delivery } => {
                commands.write(EffectCommand::new(*target, vec![delivery.inflict()]));
            }
            EffectRequest::Launch(d) => {
                if let Err(why) = launcher.launch(d) {
                    info!("cast: {} of {:?} does not fly: {why}", d.source.record, d.caster);
                }
            }
            EffectRequest::Effect { .. } => {}
        }
    }
}

/// The player's cast outcomes in the log (on screen: [`readied`]).
pub fn report_casts(mut events: MessageReader<EffectMessage>) {
    let player = StatOwner::Player(HOST_KEY);
    for EffectMessage(event) in events.read() {
        match event {
            EffectEvent::CastFailed {
                caster,
                source,
                reason,
                ..
            } if *caster == player => info!("cast: {source} failed: {reason:?}"),
            EffectEvent::CastSucceeded { caster, source, .. } if *caster == player => {
                info!("cast: {source}");
            }
            _ => {}
        }
    }
}

/// The dev console's `cast <spell>`: a [`CastRequest`] from the host player at `selected` (the
/// console's click selection, when it has effects and is not the player). Learns the spell
/// first when the book lacks it. Returns the line to print.
pub fn console_cast(
    world: &mut World,
    spell: &str,
    selected: Option<Entity>,
) -> Result<String, String> {
    let id = RecordId::new(spell);
    let sources = world
        .get_resource::<SourceTableRes>()
        .ok_or("no effects in this run")?;
    let def = sources.0.get(&id).ok_or_else(|| format!("no spell {spell:?}"))?;
    let clocked = words::is_word(def);
    if clocked && !world.get_resource::<WordsEnabled>().is_some_and(|w| w.0) {
        return Err("spells made of words are off (magic.words.enabled)".to_owned());
    }
    let player = StatOwner::Player(HOST_KEY);
    let entity = world
        .get_resource::<EffectIndex>()
        .and_then(|i| i.get(player))
        .ok_or("the player has no effects")?;
    let knows = world
        .get::<Effects>(entity)
        .is_some_and(|fx| fx.book.knows(&id));
    let target = selected
        .and_then(|e| world.get::<Effects>(e))
        .map(|fx| fx.owner)
        .filter(|o| *o != player);
    if !knows {
        world.write_message(EffectCommand::new(
            player,
            vec![EffectOp::Learn { source: id.clone() }],
        ));
    }
    if clocked {
        // Its clock looks into the book before this tick's ops run.
        if !knows {
            return Ok(format!("learned {spell}; ready it and hold the cast key, or cast it here again"));
        }
        for input in [CastInput::Press(id), CastInput::LetGo] {
            world.write_message(CastCommand { caster: player, input, target });
        }
        return Ok(format!("cast {spell} as a tap; the outcome is in the log"));
    }
    world.write_message(CastRequest {
        player: PlayerId::HOST,
        source: id,
        target,
    });
    let at = target.map_or_else(|| "no touch target".to_owned(), |t| format!("at {t:?}"));
    let learned = if knows { "" } else { " (learned first)" };
    Ok(format!(
        "cast {spell}{learned}, {at}; the outcome is in the log"
    ))
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod bolts_tests;
#[cfg(test)]
mod bolts_burst_tests;
#[cfg(test)]
pub(crate) mod bolt_look_tests;
#[cfg(test)]
mod fx_tests;
#[cfg(test)]
mod strikes_tests;
#[cfg(test)]
mod souls_tests;
#[cfg(test)]
pub(crate) mod items_tests;
