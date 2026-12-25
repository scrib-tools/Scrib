//! The game's relation hook (`AI21c`; `mw_ai::relations`): who is owner, guard, faction-mate or stranger
//! to a concern, for the concern rules the notice step reads.
//!
//! - **Install**: [`add`] puts [`MwRelations`] in `sf_ai_bevy`'s [`AiRelations`] (replacing the framework's
//!   owner-or-stranger default).
//! - **Snapshot**: [`record_ties`], `FixedUpdate` before [`AiDiscoverySystems`], reads each newly spawned AI
//!   actor's NPC record (the leveled pick it shows, as `crate::door_openers::Opener::of`) into the hook:
//!   its class (guard) and faction. A creature or a recipe character has no tie (a stranger to everything
//!   it does not own).
//! - **Temperament** (`AI49`): with `mw.rules.ai.temperament` on (Modern), the tie also carries the NPC's pick from
//!   the loaded concern rules' temperaments (`sf_ai_bevy::AiConcernRules`; the rows `sf.ai.temperament_of` of
//!   `bevyrrowind/base/records/temperaments.ron`: its record's row, else its class's); off (Classic) picks none, so
//!   Morrowind's own Fight/Flee stays the only temperament. The rules reloading or the switch changing re-ties every
//!   actor (temperament ids are table indices). An actor that carries [`GivenTemperament`] (a test level's word) has that one.
//! - **Cover** ([`name_covers`]; superfargoth ranged-cover.md): the same keys pick the NPC's cover style out of the rows
//!   `sf.ai.cover_of` (`bevyrrowind/base/records/cover.ron`), unless the actor carries a [`GivenCover`]. No row, or a creature: none.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use mw_ai::relations::{ActorTie, MwRelations, temperament_keys};
use sf_ai::Temperaments;
use sf_ai_bevy::{AiActor, AiConcernRules, AiCoverStyles, AiDiscoverySystems, AiRelations, AiUsesCover};
use sf_character_bevy::Character;
use sf_records::{RecordDb, RecordId};
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, def};
use tes3::esp::Npc;

use crate::walkers::WalkerContent;

pub const TEMPERAMENT: Def<bool> = def!(bool "mw.rules.ai.temperament" = true)
    .help("NPCs answer what they notice by their own temperament (a scholar flees, a guard walks up); off = the concern table alone, Morrowind's Fight/Flee being the Classic temperament")
    .source(Source::Owner("owner 2026-11-25 (gta6.md GX2): yes in Modern, by temperament and role; Classic keeps Fight/Flee"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The relation hook's tunables (the game's catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&TEMPERAMENT];

/// Whether ties carry a temperament, bound from [`TEMPERAMENT`].
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct TemperamentRule(pub bool);

impl Default for TemperamentRule {
    fn default() -> Self {
        Self(TEMPERAMENT.default_value())
    }
}

/// Installs the game's hook, its snapshot system and the temperament switch.
pub fn add(app: &mut App) {
    app.insert_resource(AiRelations(Box::new(MwRelations::default()))).init_resource::<TemperamentRule>();
    let _ = app.add_tunable(&TEMPERAMENT).bind_resource(|r: &mut TemperamentRule, v| r.0 = v);
    app.add_systems(FixedUpdate, (record_ties, name_covers).before(AiDiscoverySystems));
}

/// A temperament given to this one body by name, before its record's and its class's (a test level's actor that must not hit back).
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct GivenTemperament(pub String);

/// A cover style given to this one body by name, before its record's and its class's (a test level's actor).
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct GivenCover(pub String);

/// The NPC record `character` shows (its leveled pick) and its id; `None`: not an NPC record.
fn npc_of<'a>(db: &'a RecordDb, character: &Character) -> Option<(RecordId, &'a Npc)> {
    let Character::Record { id, .. } = character else { return None };
    let id = mw_actors::leveled_pick(db, id).map_or_else(|| id.clone(), |(_, picked)| picked);
    let npc = db.get::<Npc>(&id)?;
    Some((id, npc))
}

/// The tie an NPC character's record gives (module docs), with its temperament from `temperaments` when given;
/// `None`: not an NPC record.
#[must_use]
pub fn tie_of(db: &RecordDb, character: &Character, temperaments: Option<&Temperaments>) -> Option<ActorTie> {
    npc_of(db, character).map(|(id, npc)| match temperaments {
        Some(t) => ActorTie::with_temperament(&npc.class, &npc.faction, id.as_str(), t),
        None => ActorTie::of(&npc.class, &npc.faction),
    })
}

/// Newly spawned AI actors, or ones whose character or given temperament changed.
type Spawned = Or<(Added<AiActor>, Changed<Character>, Changed<GivenTemperament>)>;
type Tied = (&'static AiActor, &'static Character, Option<&'static GivenTemperament>);

/// `FixedUpdate`: each newly spawned AI actor's tie into the hook, every actor's when the rules or the switch
/// changed (module docs).
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn record_ties(
    content: Option<Res<WalkerContent>>,
    rules: Option<Res<AiConcernRules>>,
    rule: Res<TemperamentRule>,
    mut relations: ResMut<AiRelations>,
    spawned: Query<Tied, Spawned>,
    all: Query<Tied>,
) {
    let Some(content) = content else { return };
    let refresh = rule.is_changed() || rules.as_ref().is_some_and(DetectChanges::is_changed);
    if spawned.is_empty() && !refresh {
        return;
    }
    let temperaments = rules.as_ref().filter(|_| rule.0).map(|r| r.0.temperaments());
    let Some(hook) = relations.hook_mut::<MwRelations>() else { return };
    let actors: Box<dyn Iterator<Item = (&AiActor, &Character, Option<&GivenTemperament>)>> = if refresh { Box::new(all.iter()) } else { Box::new(spawned.iter()) };
    for (actor, character, given) in actors {
        if let Some(mut tie) = tie_of(&content.db, character, temperaments) {
            if let Some(id) = given.zip(temperaments).and_then(|(g, t)| t.id(&g.0)) {
                tie.temperament = Some(id);
            }
            hook.set(actor.0, tie);
        }
    }
}

/// AI actors whose cover style is not picked yet, or whose character or given style changed.
type Uncovered = Or<(Added<AiActor>, Changed<Character>, Changed<GivenCover>)>;
type Coverable = (Entity, &'static Character, Option<&'static GivenCover>, Option<&'static AiUsesCover>);

/// `FixedUpdate`: each newly spawned AI actor's cover style, every actor's when the styles changed (module docs).
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn name_covers(
    content: Option<Res<WalkerContent>>,
    styles: Option<Res<AiCoverStyles>>,
    spawned: Query<Entity, (With<AiActor>, Uncovered)>,
    all: Query<Coverable, With<AiActor>>,
    mut commands: Commands,
) {
    let (Some(content), Some(styles)) = (content, styles) else { return };
    let refresh = styles.is_changed();
    if spawned.is_empty() && !refresh {
        return;
    }
    let which: Vec<Entity> = if refresh { all.iter().map(|a| a.0).collect() } else { spawned.iter().collect() };
    for (entity, character, given, had) in all.iter_many(which).flatten() {
        let named = given.and_then(|g| {
            let id = styles.0.id(&g.0);
            if id.is_none() {
                bevy_log::error!("{}: no cover style {:?} (records of kind {})", entity, g.0, sf_ai::COVER_KIND);
            }
            id
        });
        let own = || npc_of(&content.db, character).and_then(|(id, npc)| styles.0.pick(temperament_keys(id.as_str(), &npc.class).iter().map(String::as_str)));
        let now = named.or_else(own).map(AiUsesCover);
        match now {
            Some(now) if had != Some(&now) => _ = commands.entity(entity).try_insert(now),
            None if had.is_some() => _ = commands.entity(entity).try_remove::<AiUsesCover>(),
            _ => {}
        }
    }
}
