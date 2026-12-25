//! Magic effects on the player, NPCs and creatures (effects.md E4, effects-adapter.md "Crates"):
//! `sf_effects_bevy` with Morrowind's MGEF table (`mw_effects`).
//!
//! - **Setup** ([`add`], called by [`crate::stats::add`]: effects need the sheets): the MGEF
//!   records as `EffectTableRes` (`MwEffects`; A1 defs only, the other indices land as
//!   `Rejected { UnknownEffect }`), the modern rules (`mw_effects::MwModernEffectRules`: casts
//!   never fizzle, `calcSpellCost` raised by Sound, Silence refuses; adapter A5a; the classic
//!   `OpenMwEffectRules` is built and unselected until a rule-set choice exists), every SPEL
//!   record as a source (`mw_effects::source_table`, `SourceTableRes`, adapter A3; the spells made in play join them,
//!   [`show_made_spells`]), and the
//!   `MwEffects` themselves as [`MwEffectsRes`] (potions map their ALCH on use, `item_use`),
//!   and the host's cast path ([`crate::cast`]).
//! - **Attach**: `Effects` sits beside every `Stats` the stats glue attaches (the player
//!   character, NPCs, creatures), same owner; see [`crate::stats`]. A new character learns its
//!   start spells ([`EffectLoad::learn`], lists from `mw_effects::start_spells`): abilities
//!   start their instance on the Permanent layer and their modifiers go on the sheet before it
//!   settles, so a new character's pools fill to the fortified maximum (`OpenMW` `buildPlayer`
//!   sets each current to the modified value after the spells).
//! - **Clock** ([`feed_clock`]): `EffectClock` follows the game clock (`GameMinutes::from` its
//!   instant, clock.md) every fixed tick, after it advanced; headless without a clock, the
//!   dialogue's [`crate::dialogue::Rpg::game_time`]. Durations count fixed ticks, not this clock.
//! - **Saves** (effects.md "Saves"): the player's in its `CharacterSave` ([`player_effects_save`],
//!   restored with the sheet by `stats::restore_player_sheet`), an NPC's or creature's in the
//!   placement's [`EFFECTS_BLOB`] beside its stats blob, written on unload and into the save's
//!   overlay copy, read when the placement spawns again ([`EffectLoad`]); timers resume where
//!   they stopped (no time passes while unloaded). Either way the restored set re-registers its
//!   modifiers on the loaded sheet before it settles (stats.md S8 load order): the sheet and its
//!   effects come back in one step, at `CHARACTERS` order for the player, at spawn for NPCs.

use std::sync::Arc;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::prelude::*;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_effects::{MwEffectGmst, MwEffects, MwModernEffectRules};
use mw_game_core::player::PlayerCharacter;
use sf_character_bevy::CharacterPlacement;
use sf_effects_bevy::sf_effects::{
    EffectCtx, EffectDef, EffectEnv, EffectEvent, EffectOp, EffectOut, EffectRules, EffectTable, EffectsSave,
    GameMinutes, Limits, MagicTables, SourceClass, SourceDef, SourceTable, SpellData, Words, WorldRules, compile, refuse_rings,
};
use sf_effects_bevy::{
    EffectClock, EffectIds, EffectRulesRes, EffectSystems, EffectTableRes, Effects, LoadTables,
    SfEffectsPlugin, SourceTableRes, WordLimits, stat_commands,
};
use sf_reactions_bevy::WorldRulesRes;
use sf_records::{RecordDb, RecordId};
use sf_stats_bevy::sf_stats::{Cause, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatTableRes, StatTick};
use sf_world::PlacementOverlay;
use tes3::esp::Spell;

use crate::dialogue::Rpg;
use crate::stats::MwStats;

/// Owner name of the per-placement effects blob (`PlacementOverlay::set_state`): a postcard
/// [`EffectsSave`].
pub const EFFECTS_BLOB: &str = "effects";
/// Its schema version (`sf_save_bevy::sections::BlobVersions`).
pub const EFFECTS_BLOB_VERSION: u32 = 1;

/// Morrowind's MGEF table (with each effect's `MwEffectInfo`), for mapping item and spell
/// records to effect sources (`crate::item_use`: potions).
#[derive(Resource, Clone)]
pub struct MwEffectsRes(pub Arc<MwEffects>);

/// The effect GMSTs the records gave (`MwEffectGmst::from_db`), for rules read outside the cast
/// model (`crate::cast::spell_skill_uses`: the school of a cast).
#[derive(Resource, Clone, Copy)]
pub struct MwEffectGmstRes(pub MwEffectGmst);

/// What [`SourceTableRes`] is made of: the content's own spells, those made of words ([`read_words`]), and the ones made in
/// play ([`show_made_spells`]).
#[derive(Resource)]
pub(crate) struct ContentSources {
    own: Arc<SourceTable>,
    /// `own` and the spells made of words.
    all: Arc<SourceTable>,
    made: Vec<SourceDef>,
    /// The sentences the player made: compiled as the table is built, so that a changed word changes them.
    made_of_words: Vec<(RecordId, SpellData)>,
    /// What the words were read from last.
    words: Option<(Limits, MagicTables)>,
}

impl ContentSources {
    /// The words of the content.
    pub(crate) fn words(&self) -> Option<&Words> {
        self.words.as_ref().map(|(_, magic)| &magic.words)
    }

    /// The sources of what the player made of words. One the words no longer give stays, with nothing in it: the book would drop a
    /// spell without a source, and the word may come back.
    fn compiled(&self, effects: &EffectTable) -> Vec<SourceDef> {
        let Some((limits, magic)) = &self.words else { return Vec::new() };
        let sources = |(id, spell): &(RecordId, SpellData)| {
            compile(id, spell, &magic.words, effects, limits).unwrap_or_else(|e| {
                warn!("magic: made in play: {e}");
                vec![SourceDef::new(id.as_str(), SourceClass::Cast, <_>::default())]
            })
        };
        self.made_of_words.iter().flat_map(sources).collect()
    }
}

/// Re-registered modifiers: `(owner, op, cause)`.
pub type Modifiers = Vec<(StatOwner, StatOp, Cause)>;

/// The effects layer over `db`'s MGEF records (after the stats setup).
pub fn add(app: &mut App, db: &RecordDb) {
    let fx = MwEffects::from_db(db);
    if !fx.bad_records().is_empty() {
        warn!(
            "effects: MGEF records with indices outside the table ignored: {:?}",
            fx.bad_records()
        );
    }
    let missing = fx.missing().count();
    if missing > 0 {
        info!("effects: {missing} effect indices have no MGEF record (their entries are dropped)");
    }
    let (gmst, missing_gmst) = MwEffectGmst::from_db(db);
    if !missing_gmst.is_empty() {
        warn!(
            "effects: GMSTs missing, vanilla values used: {}",
            missing_gmst.join(", ")
        );
    }
    let (sources, notes) = mw_effects::source_table(&fx, &gmst, db.iter::<Spell>().map(|(_, s)| s));
    if !notes.is_empty() {
        info!(
            "effects: {} SPEL entries changed by the mapping (unknown effects dropped, bad arguments)",
            notes.len()
        );
    }
    if !app.is_plugin_added::<SfEffectsPlugin>() {
        app.add_plugins(SfEffectsPlugin);
    }
    crate::worn::add(app, db, &fx, gmst);
    let sources = Arc::new(sources);
    app.insert_resource(EffectTableRes(Arc::new(fx.table().clone())))
        .insert_resource(ContentSources { own: sources.clone(), all: sources.clone(), made: Vec::new(), made_of_words: Vec::new(), words: None })
        .insert_resource(SourceTableRes(sources))
        .insert_resource(MwEffectsRes(Arc::new(fx)))
        .insert_resource(MwEffectGmstRes(gmst))
        .insert_resource(EffectRulesRes(Arc::new(EffectRules::from_model(
            &MwModernEffectRules::default(),
        ))))
        .add_systems(FixedUpdate, feed_clock.after(sf_sky_bevy::SkySystems::Clock).before(EffectSystems::Commands));
    app.add_systems(PreUpdate, read_words.run_if(words_changed));
    read_words(app.world_mut());
    crate::cast::add(app);
}

fn words_changed(content: Res<ContentSources>, limits: Res<WordLimits>, live: Option<Res<LiveRecords>>) -> bool {
    content.words.as_ref().is_none_or(|(was, _)| *was != limits.0) || live.is_some_and(|l| l.is_changed())
}

/// The effects and spells of the text files (`sf.effects.*`) join the content's own tables, at the start and again when
/// the records or the limits of a sentence change. What the content has already keeps its name.
fn read_words(world: &mut World) {
    let live = world.get_resource::<LiveRecords>().map(|l| l.0.clone());
    let Some(db) = live.or_else(|| world.get_resource::<MwStats>().map(|s| s.db.clone())) else { return };
    let (Some(stats), Some(fx)) = (world.get_resource::<StatTableRes>().map(|t| t.0.clone()), world.get_resource::<MwEffectsRes>().map(|f| f.0.clone()))
    else {
        return;
    };
    let limits = world.resource::<WordLimits>().0;
    let Some(mut content) = world.get_resource_mut::<ContentSources>() else { return };
    let (mut magic, mut issues) = MagicTables::build(&db, &stats, &limits);
    let own = content.own.clone();
    issues.extend(magic.refuse_taken(&db, |key| fx.table().get(key).is_some(), |id| own.get(id).is_some()));
    // The records hold what the player made too; that is `show_made_spells`' to say.
    magic.sources.retain(|s| content.made_of_words.iter().all(|(id, _)| s.id.as_str().strip_prefix(id.as_str()).is_none_or(|rest| !rest.is_empty() && !rest.starts_with('/'))));
    let same = content.words.as_ref().map_or(magic == MagicTables::default(), |(_, was)| *was == magic);
    let defs: Vec<EffectDef> = fx.table().defs().map(|(_, d)| d.clone()).chain(magic.effects.iter().cloned()).collect();
    let mut all: Vec<SourceDef> = own.defs().iter().chain(&magic.sources).cloned().collect();
    issues.extend(refuse_rings(&mut all));
    for issue in &issues {
        warn!("magic: {}: {issue}", if issue.by.is_empty() { "content" } else { &issue.by });
    }
    content.words = Some((limits, magic));
    // What the world does with magic can change when the words do not.
    let (rules, wrong) = WorldRules::build(&db, |id| all.iter().any(|d| d.id == *id));
    for issue in &wrong {
        warn!("magic: {}: {issue}", if issue.by.is_empty() { "content" } else { &issue.by });
    }
    if world.get_resource::<WorldRulesRes>().map_or(!rules.is_empty(), |now| now.0 != rules) {
        world.insert_resource(WorldRulesRes(rules));
    }
    if same {
        return;
    }
    match (SourceTable::new(all), EffectTable::new(defs)) {
        (Ok(sources), Ok(effects)) => {
            world.resource_mut::<ContentSources>().all = Arc::new(sources);
            world.insert_resource(EffectTableRes(Arc::new(effects)));
            show_sources(world);
        }
        (sources, effects) => error!("magic: the words are left out: {:?} {:?}", sources.err(), effects.err()),
    }
}

/// [`SourceTableRes`] from [`ContentSources`]: a spell made in play stands ahead of a content one of the same id.
fn show_sources(world: &mut World) {
    let Some(content) = world.get_resource::<ContentSources>() else { return };
    let of_words = world.get_resource::<EffectTableRes>().map(|t| content.compiled(&t.0)).unwrap_or_default();
    let made: Vec<&SourceDef> = content.made.iter().chain(&of_words).collect();
    let sources = if made.is_empty() {
        content.all.clone()
    } else {
        let theirs = content.all.defs().iter().filter(|d| made.iter().all(|m| m.id != d.id));
        match SourceTable::new(theirs.chain(made.iter().copied()).cloned().collect()) {
            Ok(table) => Arc::new(table),
            Err(e) => {
                error!("the spells made in play are no sources: {e:?}");
                return;
            }
        }
    };
    if world.get_resource::<SourceTableRes>().is_none_or(|now| !Arc::ptr_eq(&now.0, &sources)) {
        world.insert_resource(SourceTableRes(sources));
    }
}

/// The spells made in play are `made` from now on, and no others: each a source under its record's id (the record's own `id`
/// is empty, `created.rs`), ahead of a content spell of the same id. Built whole each time, so that a load leaves none of
/// the last game's behind. Called by [`crate::created`] as it hands out the records: on a load that is before the
/// characters, whose book drops a spell the table lacks (`sf_effects::save`).
pub(crate) fn show_made_spells(world: &mut World, made: &[(RecordId, Spell)], of_words: Vec<(RecordId, SpellData)>) {
    let (Some(fx), Some(gmst)) = (world.get_resource::<MwEffectsRes>(), world.get_resource::<MwEffectGmstRes>()) else { return };
    let mut defs = Vec::new();
    for (id, spell) in made {
        let (mut source, notes) = mw_effects::map_spell(&fx.0, &gmst.0, spell);
        if !notes.is_empty() {
            warn!("the spell {id} made in play lost something to the content: {notes:?}");
        }
        source.id = id.clone();
        defs.push(source.source_def(&fx.0));
    }
    let Some(mut content) = world.get_resource_mut::<ContentSources>() else { return };
    (content.made, content.made_of_words) = (defs, of_words);
    show_sources(world);
}

/// `EffectClock` = the game clock in whole minutes (see the module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn feed_clock(game: Option<Res<sf_sky_bevy::GameClock>>, rpg: Option<Res<Rpg>>, mut clock: ResMut<EffectClock>) {
    let now = match (game, rpg) {
        (Some(game), _) => GameMinutes::from(game.now),
        (None, Some(rpg)) => GameMinutes(rpg.game_time().total_minutes()),
        (None, None) => return,
    };
    if clock.0 != now {
        clock.0 = now;
    }
}

/// What restoring a character's effects reads and writes, as a system parameter (the NPC attach).
#[derive(SystemParam)]
pub struct EffectLoad<'w> {
    defs: Option<Res<'w, EffectTableRes>>,
    sources: Res<'w, SourceTableRes>,
    rules: Res<'w, EffectRulesRes>,
    clock: Res<'w, EffectClock>,
    stats: Option<Res<'w, StatTableRes>>,
    tick: Res<'w, StatTick>,
    ids: ResMut<'w, EffectIds>,
    out: MessageWriter<'w, StatCommand>,
}

impl EffectLoad<'_> {
    /// `owner`'s effects from `save` and the modifiers for its own sheet; other owners' modifiers
    /// (an absorb's caster side) go out as `StatCommand`s. No save, or no tables: none active.
    pub fn restore(&mut self, owner: StatOwner, save: Option<EffectsSave>) -> (Effects, Modifiers) {
        let (Some(save), Some(defs), Some(stats)) = (save, &self.defs, &self.stats) else {
            return (Effects::new(owner), Vec::new());
        };
        let tables = LoadTables {
            defs: &defs.0,
            sources: &self.sources.0,
            stats: &stats.0,
        };
        let (effects, ops) = Effects::restore(owner, save, tables, self.tick.0, &mut self.ids.0);
        let (own, others): (Modifiers, Modifiers) =
            ops.into_iter().partition(|(o, _, _)| *o == owner);
        self.out.write_batch(stat_commands(others));
        (effects, own)
    }

    /// A new character's effects: `spells` learned in order (`Learn`; abilities, diseases and
    /// curses start their instance with the owner as caster, resistances ignored), and the
    /// modifiers they put on its own sheet, to apply before the sheet settles. Refusals (an
    /// unknown source) are warned. No tables: none learned.
    pub fn learn(&mut self, owner: StatOwner, spells: &[RecordId]) -> (Effects, Modifiers) {
        let mut effects = Effects::new(owner);
        let (Some(defs), Some(stats)) = (&self.defs, &self.stats) else {
            return (effects, Vec::new());
        };
        if spells.is_empty() {
            return (effects, Vec::new());
        }
        let env = EffectEnv::new(
            &defs.0,
            &stats.0,
            &self.sources.0,
            &self.rules.0,
            None,
            self.clock.0,
        );
        // `dt` turns durations into ticks; book sources live with the book and have none.
        let mut ctx = EffectCtx {
            target: owner,
            tick: self.tick.0,
            dt: 0.0,
            ids: &mut self.ids.0,
        };
        let ops: Vec<EffectOp> = spells
            .iter()
            .map(|s| EffectOp::Learn { source: s.clone() })
            .collect();
        let mut out = EffectOut::default();
        sf_effects_bevy::sf_effects::apply_book(
            &env,
            &mut effects.active,
            &mut effects.book,
            &ops,
            &mut ctx,
            &mut out,
        );
        for event in &out.events {
            if matches!(
                event,
                EffectEvent::BookRejected { .. } | EffectEvent::Rejected { .. }
            ) {
                warn!("effects: {owner:?}: start spell refused: {event:?}");
            }
        }
        let (own, others): (Modifiers, Modifiers) =
            out.stat_ops.into_iter().partition(|(o, _, _)| *o == owner);
        self.out.write_batch(stat_commands(others));
        (effects, own)
    }
}

/// [`EffectLoad::restore`] from exclusive world access (the character section's `set`).
pub fn restore_in_world(
    world: &mut World,
    owner: StatOwner,
    save: Option<EffectsSave>,
) -> (Effects, Modifiers) {
    with_load(world, owner, |load| load.restore(owner, save))
}

/// [`EffectLoad::learn`] from exclusive world access (the player character's spawn).
pub fn learn_in_world(
    world: &mut World,
    owner: StatOwner,
    spells: &[RecordId],
) -> (Effects, Modifiers) {
    with_load(world, owner, |load| load.learn(owner, spells))
}

fn with_load(
    world: &mut World,
    owner: StatOwner,
    f: impl FnOnce(&mut EffectLoad) -> (Effects, Modifiers),
) -> (Effects, Modifiers) {
    if !world.contains_resource::<EffectIds>() {
        return (Effects::new(owner), Vec::new());
    }
    let mut state = bevy_ecs::system::SystemState::<EffectLoad>::new(world);
    let restored = match state.get_mut(world) {
        Ok(mut load) => f(&mut load),
        Err(e) => {
            warn!("effects: {owner:?}: not restored: {e}");
            (Effects::new(owner), Vec::new())
        }
    };
    state.apply(world);
    restored
}

/// The placement's saved effects, if its blob decodes.
pub fn saved_effects(
    overlay: &PlacementOverlay,
    placement: &CharacterPlacement,
) -> Option<EffectsSave> {
    let bytes = overlay.state(placement.0, EFFECTS_BLOB)?;
    postcard::from_bytes(bytes)
        .map_err(|e| {
            warn!(
                "effects: placement {:032x}: bad {EFFECTS_BLOB} blob: {e}",
                placement.0.0
            );
        })
        .ok()
}

/// Writes a character's effects into `overlay` as its placement's [`EFFECTS_BLOB`] at fixed tick
/// `tick`: when something is active or the book is not empty, or over an older blob (so effects
/// that ended since do not come back; the overlay has no blob removal).
pub fn write_effects(
    overlay: &mut PlacementOverlay,
    placement: &CharacterPlacement,
    effects: &Effects,
    tick: u32,
) {
    let save = match effects.to_save(tick) {
        Some(save) => save,
        None if overlay.state(placement.0, EFFECTS_BLOB).is_some() => EffectsSave::default(),
        None => return,
    };
    match postcard::to_stdvec(&save) {
        Ok(bytes) => overlay.set_state(placement.0, EFFECTS_BLOB, bytes),
        Err(e) => warn!("effects: {:?} not saved: {e}", effects.owner),
    }
}

/// The player's effects for its `CharacterSave` (`None`: no effects). Saved even when empty:
/// `None` on load means "from before abilities" and learns the start spells
/// (`stats::restore_player_sheet`), so a book emptied in play must not read as `None`.
pub fn player_effects_save(world: &World, key: sf_rpg::PlayerKey) -> Option<EffectsSave> {
    let tick = world.get_resource::<StatTick>().map_or(0, |t| t.0);
    let mut q = world.try_query::<(&PlayerCharacter, &Effects)>()?;
    q.iter(world)
        .find(|(p, _)| p.key == key)
        .map(|(_, fx)| EffectsSave::capture(&fx.active, &fx.book, tick))
}

#[cfg(test)]
mod tests;

/// Synthetic records for headless tests of the stats and effects glue without an install (this
/// crate's and `mw_saves_bevy`'s): the 27 SKIL records, the MGEF records of Fortify and Drain
/// Attribute and Restore Health, two potions ([`RESTORE_HEALTH_POTION`],
/// [`FORTIFY_STRENGTH_POTION`]), a misc item ([`MISC_ITEM`]), and creatures with Strength
/// `strength`; [`spell_db`] adds start spells (a race, a birthsign, a `player` and an NPC).
#[doc(hidden)]
pub mod test_records {
    use std::sync::Arc;

    use sf_combat::projectile::{Impacts, PROJECTILE_KIND, ProjectileSpec};
    use sf_records::{RecordDb, RecordId, SourceId};
    use tes3::esp::{
        Alchemy, AttributeId2, Birthsign, Class, ClassData, Creature, Effect, EffectId, EffectId2, EffectRange, EffectSchool,
        Clothing, ClothingData, ClothingType, Ingredient, IngredientData, MagicEffect, MagicEffectData, MiscItem, Npc, NpcData, NpcFlags, NpcStats, Race, RaceData, Skill,
        SkillData, SkillId, SkillId2, Spell, SpellData, SpellFlags, SpellType, Weapon, WeaponData,
        WeaponType,
    };

    /// ALCH: Restore Health 10 points a second for 5 seconds.
    pub const RESTORE_HEALTH_POTION: &str = "p_test_restore_health";
    /// ALCH: Fortify Strength 10 points for 1 second.
    pub const FORTIFY_STRENGTH_POTION: &str = "p_test_fortify_strength";
    /// INGR: first effect Restore Health.
    pub const INGREDIENT: &str = "ingred_test_restore";
    /// INGR: no effect at all.
    pub const INGREDIENT_EMPTY: &str = "ingred_test_empty";
    /// MISC: a bottle.
    pub const MISC_ITEM: &str = "misc_test_bottle";
    /// WEAP: a one-handed short blade (carried right).
    pub const WEAPON_ITEM: &str = "test_dagger";
    /// CLOT: a shirt.
    pub const SHIRT_ITEM: &str = "test_shirt";
    /// SPEL ability: Resist Fire 50 (the race's).
    pub const RACE_ABILITY: &str = "test_race_resist_fire";
    /// SPEL power: Fortify Strength 20 for 60 s (the race's).
    pub const RACE_POWER: &str = "test_race_power";
    /// SPEL ability: Fortify Strength 10 and Fortify Maximum Magicka 0.5 x Int (magnitude 5;
    /// the birthsign's, as The Mage's).
    pub const SIGN_ABILITY: &str = "test_sign_might";
    /// SPEL ability: Fortify Magicka 20 (in no list).
    pub const POOL_ABILITY: &str = "test_fortify_magicka";
    /// SPEL ability: Fortify Strength 5 (the NPC's own).
    pub const NPC_ABILITY: &str = "test_npc_might";
    /// SPEL spell: Resist Fire 10 for 10 s on self (the NPC's and the `player` record's).
    pub const NPC_SPELL: &str = "test_npc_spell";
    /// SPEL spell: Restore Health 10 points a second for 2 s on self, cost 5 (in no list).
    pub const HEAL_SPELL: &str = "test_heal";
    /// SPEL spell: Fortify Strength 10 for 10 s on touch, cost 5 (in no list).
    pub const TOUCH_SPELL: &str = "test_touch_might";
    /// SPEL spell: Drain Strength 10 for 10 s on touch, cost 5 (in no list): harmful.
    pub const HARM_SPELL: &str = "test_touch_drain";
    /// SPEL spell: Drain Strength 10 for 10 s on target, cost 5 (in no list): flies.
    pub const TARGET_SPELL: &str = "test_target_drain";
    /// SPEL spell: [`TARGET_SPELL`]'s entry after Fortify Strength 10 for 10 s on self (in no list).
    pub const MIXED_SPELL: &str = "test_self_and_target";
    /// SPEL spell: three drains for 10 s on target, cost 5 (in no list): Endurance 7 without an area, Strength 10 within
    /// 10 feet, Agility 5 within 20.
    pub const BURST_SPELL: &str = "test_target_burst";
    /// RACE: [`RACE_ABILITY`], [`RACE_POWER`].
    pub const RACE: &str = "test_race";
    /// BSGN: [`SIGN_ABILITY`].
    pub const SIGN: &str = "test_sign";
    /// NPC of [`RACE`] with [`NPC_ABILITY`], [`NPC_SPELL`], [`RACE_ABILITY`] again and an
    /// unknown id; attributes 40.
    pub const NPC: &str = "test_npc";
    /// An autocalc NPC of [`CASTER_RACE`] and [`CASTER_CLASS`] with [`NPC_SPELL`] ([`add_caster`] only).
    pub const CASTER: &str = "test_caster";
    /// RACE: attributes 50, [`RACE_POWER`].
    pub const CASTER_RACE: &str = "test_caster_race";
    /// CLAS: Restoration is a major skill.
    pub const CASTER_CLASS: &str = "test_caster_class";
    /// SPEL spell, autocalc: Restore Health 10 points a second for 2 s on self, cost 5 ([`add_caster`] only).
    pub const AUTO_SPELL: &str = "test_auto_heal";
    /// Every attribute of the `player` record and [`NPC`].
    pub const ATTRIBUTE: u8 = 40;

    fn potion(id: &str, effect: Effect) -> Alchemy {
        Alchemy {
            id: id.into(),
            name: id.into(),
            effects: vec![effect],
            ..Alchemy::default()
        }
    }

    fn on_self(
        magic_effect: EffectId2,
        attribute: AttributeId2,
        magnitude: u32,
        duration: u32,
    ) -> Effect {
        Effect {
            magic_effect,
            skill: SkillId2::None,
            attribute,
            range: EffectRange::OnSelf,
            area: 0,
            duration,
            min_magnitude: magnitude,
            max_magnitude: magnitude,
        }
    }

    const SKILLS: [SkillId; 27] = [
        SkillId::Block,
        SkillId::Armorer,
        SkillId::MediumArmor,
        SkillId::HeavyArmor,
        SkillId::BluntWeapon,
        SkillId::LongBlade,
        SkillId::Axe,
        SkillId::Spear,
        SkillId::Athletics,
        SkillId::Enchant,
        SkillId::Destruction,
        SkillId::Alteration,
        SkillId::Illusion,
        SkillId::Conjuration,
        SkillId::Mysticism,
        SkillId::Restoration,
        SkillId::Alchemy,
        SkillId::Unarmored,
        SkillId::Security,
        SkillId::Sneak,
        SkillId::Acrobatics,
        SkillId::LightArmor,
        SkillId::ShortBlade,
        SkillId::Marksman,
        SkillId::Mercantile,
        SkillId::Speechcraft,
        SkillId::HandToHand,
    ];

    fn ability(id: &str, spell_type: SpellType, effects: Vec<Effect>) -> Spell {
        Spell {
            id: id.into(),
            name: id.into(),
            effects,
            data: SpellData {
                spell_type,
                cost: 5,
                flags: SpellFlags::empty(),
            },
            ..Spell::default()
        }
    }

    fn npc(id: &str, spells: &[&str]) -> Npc {
        Npc {
            id: id.into(),
            name: id.into(),
            race: RACE.into(),
            spells: spells.iter().map(|&s| s.to_owned()).collect(),
            data: NpcData {
                level: 1,
                stats: Some(NpcStats {
                    attributes: [ATTRIBUTE; 8],
                    skills: [10; 27],
                    health: 50,
                    magicka: 80,
                    fatigue: 100,
                }),
                ..NpcData::default()
            },
            ..Npc::default()
        }
    }

    /// The records, with one creature per `(id, strength)`.
    pub fn db(creatures: &[(&str, u32)]) -> Arc<RecordDb> {
        build(creatures, false)
    }

    /// [`db`] plus the start-spell records: MGEF Resist Fire, Fortify Health / Magicka / Fatigue
    /// and Fortify Maximum Magicka, the SPEL
    /// constants above, [`RACE`], [`SIGN`], a `player` of [`RACE`] whose own list
    /// ([`NPC_SPELL`]) a new player does not learn, and [`NPC`].
    pub fn spell_db(creatures: &[(&str, u32)]) -> Arc<RecordDb> {
        build(creatures, true)
    }

    /// [`spell_db`] with a rat, the shipped words and spells, how a bolt flies, and `more` files after them.
    pub fn words_db(more: &[&str]) -> Arc<RecordDb> {
        let mut shared = build(&[("rat", 200)], true);
        let db = Arc::get_mut(&mut shared).expect("not shared yet");
        sf_effects_bevy::sf_effects::register_kinds(db).expect("the magic kinds register");
        sf_effects_bevy::sf_effects::page::register_kinds(db).expect("the group kind registers");
        let shipped = mw_base::GAME.text("records/magic_words.ron");
        for (n, file) in std::iter::once(&*shipped).chain(more.iter().copied()).enumerate() {
            let src = db.add_source(format!("words-{n}"), &[]);
            let outcome = sf_records::apply_record_file(db, src, file, sf_records::RecordFormat::Ron).expect("the file reads");
            assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        }
        shared
    }

    /// [`spell_db`] with what a player can be: [`CASTER_RACE`], good at hand-to-hand (+7), and [`CASTER_CLASS`], good at nothing.
    pub fn people_db() -> Arc<RecordDb> {
        let mut shared = spell_db(&[]);
        let db = Arc::get_mut(&mut shared).expect("not shared yet");
        let src = db.add_source("people", &[]);
        let mut race = Race { id: CASTER_RACE.into(), name: "Reed Folk".into(), ..Default::default() };
        (race.data.skill_bonuses.skill_0, race.data.skill_bonuses.bonus_0) = (SkillId::HandToHand, 7);
        db.define(src, RecordId::new(CASTER_RACE), race).expect("race");
        db.define(src, RecordId::new(CASTER_CLASS), Class { id: CASTER_CLASS.into(), name: "Weaver".into(), ..Default::default() }).expect("class");
        shared
    }

    /// [`spell_db`] plus the shipped groups of the magic window and `more`.
    pub fn magic_db(more: impl IntoIterator<Item = Spell>) -> Arc<RecordDb> {
        let mut shared = build(&[], true);
        let db = Arc::get_mut(&mut shared).expect("not shared yet");
        sf_effects_bevy::sf_effects::page::register_kinds(db).expect("the group kind registers");
        let src = db.add_source("groups", &[]);
        let file = mw_base::GAME.text("records/magic_window.ron");
        let outcome = sf_records::apply_record_file(db, src, &file, sf_records::RecordFormat::Ron).expect("the shipped groups");
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        // A magic effect of Mysticism, and one nothing in the game does yet.
        for (id, effect_id, school) in [("dispel", EffectId::Dispel, EffectSchool::Mysticism), ("mark", EffectId::Mark, EffectSchool::Mysticism)] {
            let data = MagicEffectData { school, ..MagicEffectData::default() };
            db.define(src, RecordId::new(id), MagicEffect { effect_id, data, ..MagicEffect::default() }).expect("mgef");
        }
        for spell in more {
            db.define(src, RecordId::new(&spell.id), spell).expect("spel");
        }
        shared
    }

    fn build(creatures: &[(&str, u32)], spells: bool) -> Arc<RecordDb> {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).expect("kinds register");
        let src = db.add_source("test", &[]);
        fill(&mut db, src, creatures, spells);
        Arc::new(db)
    }

    /// The records of [`spell_db`] into a table of the caller's, with [`CASTER`], its race, its class and [`AUTO_SPELL`].
    pub fn add_caster(db: &mut RecordDb, src: SourceId) {
        fill(db, src, &[], true);
        let heal = MagicEffectData { base_cost: 5.0, school: EffectSchool::Restoration, ..MagicEffectData::default() };
        let later = db.add_source("caster", &[]);
        db.define(later, RecordId::new("restorehealth"), MagicEffect { effect_id: EffectId::RestoreHealth, data: heal, ..MagicEffect::default() })
            .expect("mgef");
        let mut spell = ability(AUTO_SPELL, SpellType::Spell, vec![on_self(EffectId2::RestoreHealth, AttributeId2::None, 10, 2)]);
        (spell.data.flags, spell.data.cost) = (SpellFlags::AUTO_CALCULATE, 0);
        db.define(later, RecordId::new(AUTO_SPELL), spell).expect("spel");
        let fifty = [50, 50];
        let race = Race {
            id: CASTER_RACE.into(),
            spells: vec![RACE_POWER.into()],
            data: RaceData {
                strength: fifty,
                intelligence: fifty,
                willpower: fifty,
                agility: fifty,
                speed: fifty,
                endurance: fifty,
                personality: fifty,
                luck: fifty,
                ..RaceData::default()
            },
            ..Race::default()
        };
        db.define(later, RecordId::new(CASTER_RACE), race).expect("race");
        let class = Class { id: CASTER_CLASS.into(), data: ClassData { major1: SkillId::Restoration, ..ClassData::default() }, ..Class::default() };
        db.define(later, RecordId::new(CASTER_CLASS), class).expect("class");
        let caster = Npc {
            npc_flags: NpcFlags::AUTO_CALCULATE,
            race: CASTER_RACE.into(),
            class: CASTER_CLASS.into(),
            data: NpcData { level: 10, ..NpcData::default() },
            ..npc(CASTER, &[NPC_SPELL])
        };
        db.define(later, RecordId::new(CASTER), caster).expect("npc");
    }

    #[allow(clippy::too_many_lines, reason = "one flat list of records")]
    fn fill(db: &mut RecordDb, src: SourceId, creatures: &[(&str, u32)], spells: bool) {
        db.register_serde::<ProjectileSpec>(PROJECTILE_KIND).expect("the projectile kind registers");
        for (i, skill_id) in SKILLS.into_iter().enumerate() {
            let skill = Skill {
                skill_id,
                data: SkillData {
                    actions: [1.0; 4],
                    ..SkillData::default()
                },
                ..Skill::default()
            };
            db.define(src, RecordId::new(&format!("skill{i}")), skill)
                .expect("skill");
        }
        for (id, effect_id) in [
            ("fortifyattribute", EffectId::FortifyAttribute),
            ("drainattribute", EffectId::DrainAttribute),
            ("restorehealth", EffectId::RestoreHealth),
        ] {
            db.define(
                src,
                RecordId::new(id),
                MagicEffect {
                    effect_id,
                    data: MagicEffectData { speed: 1.0, ..MagicEffectData::default() },
                    ..MagicEffect::default()
                },
            )
            .expect("mgef");
        }
        let restore = on_self(EffectId2::RestoreHealth, AttributeId2::None, 10, 5);
        let fortify = on_self(EffectId2::FortifyAttribute, AttributeId2::Strength, 10, 1);
        for p in [
            potion(RESTORE_HEALTH_POTION, restore),
            potion(FORTIFY_STRENGTH_POTION, fortify),
        ] {
            db.define(src, RecordId::new(&p.id), p).expect("alch");
        }
        for (id, first) in [(INGREDIENT, EffectId::RestoreHealth), (INGREDIENT_EMPTY, EffectId::None)] {
            let data = IngredientData { effects: [first, EffectId::None, EffectId::None, EffectId::None], ..IngredientData::default() };
            db.define(src, RecordId::new(id), Ingredient { id: id.into(), name: id.into(), data, ..Ingredient::default() }).expect("ingr");
        }
        let misc = MiscItem {
            id: MISC_ITEM.into(),
            name: "Bottle".into(),
            ..MiscItem::default()
        };
        db.define(src, RecordId::new(MISC_ITEM), misc)
            .expect("misc");
        let weapon = Weapon {
            id: WEAPON_ITEM.into(),
            name: "Dagger".into(),
            data: WeaponData { weapon_type: WeaponType::ShortBladeOneHand, ..WeaponData::default() },
            ..Weapon::default()
        };
        db.define(src, RecordId::new(WEAPON_ITEM), weapon).expect("weap");
        let shirt = Clothing {
            id: SHIRT_ITEM.into(),
            name: "Shirt".into(),
            data: ClothingData { clothing_type: ClothingType::Shirt, ..ClothingData::default() },
            ..Clothing::default()
        };
        db.define(src, RecordId::new(SHIRT_ITEM), shirt).expect("clot");
        for &(id, strength) in creatures {
            let mut c = Creature {
                id: id.into(),
                name: id.into(),
                ..Creature::default()
            };
            c.data.strength = strength;
            c.data.health = 50;
            db.define(src, RecordId::new(id), c).expect("creature");
        }
        if !spells {
            return;
        }
        for (id, effect_id) in [
            ("resistfire", EffectId::ResistFire),
            ("fortifyhealth", EffectId::FortifyHealth),
            ("fortifymagicka", EffectId::FortifyMagicka),
            ("fortifyfatigue", EffectId::FortifyFatigue),
            ("fortifymaximummagicka", EffectId::FortifyMagickaMultiplier),
        ] {
            let m = MagicEffect {
                effect_id,
                ..MagicEffect::default()
            };
            db.define(src, RecordId::new(id), m).expect("mgef");
        }
        let resist = |magnitude, duration| {
            on_self(
                EffectId2::ResistFire,
                AttributeId2::None,
                magnitude,
                duration,
            )
        };
        let strength = |magnitude, duration| {
            on_self(
                EffectId2::FortifyAttribute,
                AttributeId2::Strength,
                magnitude,
                duration,
            )
        };
        let magicka = on_self(EffectId2::FortifyMagicka, AttributeId2::None, 20, 0);
        let heal = on_self(EffectId2::RestoreHealth, AttributeId2::None, 10, 2);
        let touch = Effect {
            range: EffectRange::OnTouch,
            ..strength(10, 10)
        };
        let drain = Effect { range: EffectRange::OnTouch, ..on_self(EffectId2::DrainAttribute, AttributeId2::Strength, 10, 10) };
        let bolt = Effect { range: EffectRange::OnTarget, ..drain.clone() };
        let burst = |attribute, magnitude, area| Effect {
            range: EffectRange::OnTarget,
            area,
            ..on_self(EffectId2::DrainAttribute, attribute, magnitude, 10)
        };
        let burst = vec![burst(AttributeId2::Endurance, 7, 0), burst(AttributeId2::Strength, 10, 10), burst(AttributeId2::Agility, 5, 20)];
        let max_magicka = on_self(
            EffectId2::FortifyMagickaMultiplier,
            AttributeId2::None,
            5,
            0,
        );
        for s in [
            ability(RACE_ABILITY, SpellType::Ability, vec![resist(50, 0)]),
            ability(RACE_POWER, SpellType::Power, vec![strength(20, 60)]),
            ability(
                SIGN_ABILITY,
                SpellType::Ability,
                vec![strength(10, 0), max_magicka],
            ),
            ability(POOL_ABILITY, SpellType::Ability, vec![magicka]),
            ability(NPC_ABILITY, SpellType::Ability, vec![strength(5, 0)]),
            ability(NPC_SPELL, SpellType::Spell, vec![resist(10, 10)]),
            ability(HEAL_SPELL, SpellType::Spell, vec![heal]),
            ability(TOUCH_SPELL, SpellType::Spell, vec![touch]),
            ability(HARM_SPELL, SpellType::Spell, vec![drain]),
            ability(TARGET_SPELL, SpellType::Spell, vec![bolt.clone()]),
            ability(BURST_SPELL, SpellType::Spell, burst),
            ability(MIXED_SPELL, SpellType::Spell, vec![strength(10, 10), bolt]),
        ] {
            db.define(src, RecordId::new(&s.id), s).expect("spel");
        }
        let flight = ProjectileSpec { radius: 0.15, speed: (0.0, 0.0), gravity_scale: 0.0, drag: 0.0, life_s: 2.0, owner_grace_s: 0.25, impact: Impacts::default() };
        db.define(src, RecordId::new(crate::cast::bolts::DEFAULT_BOLT), flight).expect("projectile");
        let race = Race {
            id: RACE.into(),
            name: RACE.into(),
            spells: vec![RACE_ABILITY.into(), RACE_POWER.into()],
            ..Race::default()
        };
        db.define(src, RecordId::new(RACE), race).expect("race");
        let sign = Birthsign {
            id: SIGN.into(),
            name: SIGN.into(),
            spells: vec![SIGN_ABILITY.into()],
            ..Birthsign::default()
        };
        db.define(src, RecordId::new(SIGN), sign).expect("bsgn");
        db.define(src, RecordId::new("player"), npc("player", &[NPC_SPELL]))
            .expect("player");
        let list = [NPC_ABILITY, NPC_SPELL, RACE_ABILITY, "test_no_such_spell"];
        db.define(src, RecordId::new(NPC), npc(NPC, &list))
            .expect("npc");
    }
}
