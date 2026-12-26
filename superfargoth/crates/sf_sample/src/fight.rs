//! Fighting: a `placed` line of the level names a creature (`records/creatures.ron`), who stands there and can be beaten; one
//! with `senses` attacks (`foes.rs`). Both
//! it and the player fight on the engine's combat (`sf_combat_bevy`): what they can do is a moveset sheet (`combat/*.ron`), how
//! long it lasts `animation/slots.ron`, and since there are no clips, where the weapon and the body go meanwhile
//! `animation/weapon.ron` and `animation/body.ron`. What a creature throws is an item (`shots.rs`). Who has no health left, or fell out of the level, is dead ([`fall`]).

use std::collections::BTreeMap;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use sf_ai::PerceptionProfile;
use sf_action::{ActionClass, ActionState, BASE_RULES, CharacterId, CharacterParams, ClassSet, MovesetKey, Origin, RuleKey, RuleSetBuilder, SlotInfo, SlotKey, SlotTable, WindowKind};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionRules, ActionSystems};
use sf_camera_bevy::Lockable;
use sf_combat::lint::{SheetWarning, TelegraphFloors, telegraph};
use sf_combat::npc::Tactics;
use sf_combat::projectile::{PROJECTILE_KIND, ProjectileSpec};
use sf_combat::{CompiledSheet, Defense, Fighter, HitSource, HurtShape, Offense, Pool, PoiseSpec, Side, SocketSource, SocketTracks, Tier, Vitals, WeaponShape};
use sf_combat_bevy::npc::TacticsBook;
use sf_combat_bevy::projectile::ClearProjectiles;
use sf_ai_bevy::{AiCombatSystems, AiHostilities};
use sf_combat_bevy::{CombatData, CombatSystems, Combatant, CombatantDied, SfCombatPlugin, StandardCombat};
use sf_death_bevy::SfDeathPlugin;
use sf_controller::{Locomotion, MoverParams};
use sf_ids::ActorKey;
use sf_ui_bevy::UiLocalizer;
use sf_ui_screens::{HudBar, HudView, ScreenSystems};
use sf_coords::WorldPos;
use sf_level::Material;
use sf_interaction_bevy::InteractionUser;
use sf_physics_bevy::{BodyFellOut, CorpseShape, lie_down, report_fallen};
use sf_records::{RecordDb, RecordId};
use sf_swim_bevy::breath::Breath;
use sf_tunables_bevy::TunablesAppExt;
use sf_world::PlacementId;

use crate::items::{self, Held, Item};
use crate::search::Search;
use crate::shots::{self, Flights, Throws};
use crate::{ActiveLevel, Feel, Player, foes, pool};

/// The record kind of a creature.
pub const CREATURE_KIND: &str = "sample.creature";
/// The record kind of how the player fights.
pub const PLAYER_KIND: &str = "sample.player";
/// The player's own record.
pub(crate) const PLAYER: &str = "sample/player"; // content: code (the one record of its kind this module reads)
/// The character id of the level's first `placed` line; the player's is below it.
const FIRST: u64 = 2;

/// What the attack button asks for.
pub(crate) const SWINGS: ClassSet = ClassSet::of(&[ActionClass::Light]);

/// How one fights.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fight {
    /// The `id` of a moveset sheet in `combat/`.
    pub moveset: String,
    pub health: f32,
    /// What the moves' `stamina` and `cost` are taken from.
    pub stamina: f32,
    /// Damage of a hit of motion value 1.
    pub attack: f32,
    /// Hits only make it flinch once they have used this up (`combat.poise.per_mv` each); 0: every hit does.
    #[serde(default)]
    pub poise: f32,
    /// What its sheet's hits of `source: Shot` throw; only creatures do.
    #[serde(default)]
    pub throws: Option<Throw>,
}

/// What one throws, and how many of it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Throw {
    /// A `sample.item`; the `sf.combat.projectile` record of the same id says how it flies.
    pub item: String,
    pub count: u32,
}

/// How the player fights (`sample.player`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PlayerFight(pub Fight);

/// A kind of creature (`sample.creature`).
#[derive(Component, Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Creature {
    /// Meters.
    pub height: f32,
    pub radius: f32,
    #[serde(default)]
    pub material: Material,
    pub fight: Fight,
    /// How it notices the player, whom it then attacks (each number times the engine's `ai.perception.*`); without it, it
    /// minds nobody.
    #[serde(default)]
    pub senses: Option<PerceptionProfile>,
    /// What it has on it, found once it lies dead; without it, there is nothing to search.
    #[serde(default)]
    pub search: Option<Search>,
    /// What killing it is to those who see it: an `sf.ai.fact_kind`; without it, nobody minds.
    #[serde(default)]
    pub deed: Option<RecordId>,
}

impl Creature {
    /// Its body: the character's parameters at its own size.
    pub(crate) fn params(&self, feel: &Feel) -> (CharacterParams, MoverParams) {
        Feel { height: self.height, radius: self.radius, ..*feel }.params()
    }
}

/// How long a slot's clip lasts (`animation/slots.ron`).
#[derive(Clone, Copy, Debug, Deserialize)]
pub enum SlotTime {
    Loop,
    Once(f32),
}

/// The text of the files moves are made from.
#[derive(Clone, Debug, Default)]
pub struct MoveFiles {
    pub slots: BTreeMap<String, SlotTime>,
    /// The moveset sheets, by path.
    pub sheets: BTreeMap<String, String>,
    /// The tables creatures pick their moves by, by path.
    pub tactics: BTreeMap<String, String>,
    /// Where the weapon (the sheet's socket) goes in a slot, and where the body does.
    pub weapon: String,
    pub body: String,
}

/// Where a drawn body goes in each slot that moves it.
#[derive(Resource)]
pub(crate) struct BodyPaths(SocketTracks);

/// Who fights, and with what.
pub(crate) struct Fights {
    rules: ActionRules,
    data: CombatData,
    body: BodyPaths,
    book: TacticsBook,
    cast: Cast,
    flights: Flights,
}

/// The creatures and the player as the records define them.
#[derive(Resource)]
pub(crate) struct Cast {
    pub creatures: BTreeMap<RecordId, Creature>,
    pub player: Fight,
}

fn list(errors: &[impl ToString]) -> String {
    errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ")
}

impl Fights {
    /// # Errors
    /// A file is wrong, or a sheet or a record names something that isn't there. What is only odd comes back beside the fights.
    pub(crate) fn read(files: &MoveFiles, records: &RecordDb) -> Result<(Self, Vec<String>), String> {
        let len = |slot: &str| if let Some(SlotTime::Once(s)) = files.slots.get(slot) { Some(*s) } else { None };
        let sockets = SocketTracks::from_ron(&files.weapon, &len).map_err(|e| format!("animation/weapon.ron: {e}"))?;
        let body = SocketTracks::from_ron(&files.body, &len).map_err(|e| format!("animation/body.ron: {e}"))?;
        let mut slots = files.slots.iter().fold(SlotTable::new(), |table, (name, time)| {
            table.with(name, match time {
                SlotTime::Loop => SlotInfo::looping(),
                SlotTime::Once(seconds) => SlotInfo::once(*seconds),
            })
        });
        let mut rules = RuleSetBuilder::new();
        rules.add_ron(&Origin::Framework, &BASE_RULES);
        let mut data = CombatData { sockets, ..CombatData::default() };
        for (path, text) in &files.sheets {
            let sheet = sf_combat::load(text, &len).map_err(|e| format!("{path}: {}", list(&e)))?;
            // A slot nobody timed is only a warning there: a game with clips may lack one.
            if !sheet.warnings.is_empty() {
                return Err(format!("{path}: {} (animation/slots.ron)", list(&sheet.warnings)));
            }
            // A shot is no part of the weapon's way.
            let hits = |slot: &str, info: &SlotInfo| {
                let mut moves = sheet.moves.moves.values().filter(|m| m.slots.iter().any(|s| s.key == SlotKey::of(slot)));
                moves.any(|m| info.windows.iter().any(|w| matches!(w.kind, WindowKind::Hit(n) if m.hits.get(usize::from(n)).is_some_and(|h| h.source != HitSource::Shot))))
            };
            if let Some((slot, _)) = sheet.slots.iter().find(|(slot, info)| hits(slot, info) && data.sockets.socket(SlotKey::of(slot)).is_none()) {
                return Err(format!("{path}: slot `{slot}` hits, but has no path in animation/weapon.ron"));
            }
            sheet.add_rules(&mut rules, &Origin::Framework);
            slots = sheet.fill(slots);
            data.movesets.insert(sheet);
        }
        let (mut book, mut odd) = (TacticsBook::default(), Vec::new());
        for (path, text) in &files.tactics {
            let table = Tactics::from_ron(text).map_err(|e| format!("{path}: {e}"))?;
            let sheet = data.movesets.sheets.get(&MovesetKey::of(&table.sheet)).ok_or_else(|| format!("{path}: no moveset `{}` in combat/", table.sheet))?;
            let (missing, short): (Vec<_>, Vec<_>) = telegraph(path, &table, sheet, &TelegraphFloors::default()).into_iter().partition(|w| matches!(w, SheetWarning::MoveMissing { .. }));
            if !missing.is_empty() {
                return Err(list(&missing));
            }
            odd.extend(short.iter().map(ToString::to_string));
            book.insert(sheet, table);
        }
        let sheet = |who: &str, fight: &Fight| {
            data.movesets.sheets.get(&MovesetKey::of(&fight.moveset)).ok_or_else(|| format!("{who}: no moveset `{}` in combat/", fight.moveset))
        };
        let player = records.iter::<PlayerFight>().find(|(id, _)| id.as_str() == PLAYER).map(|(_, p)| p.0.clone());
        let player = player.ok_or_else(|| format!("no `{PLAYER_KIND}` record `{PLAYER}`"))?;
        if player.throws.is_some() || shoots(sheet(PLAYER, &player)?) {
            return Err(format!("{PLAYER}: only creatures throw (`throws`, and a sheet with a hit of `source: Shot`)"));
        }
        let creatures: BTreeMap<_, _> = records.iter::<Creature>().map(|(id, c)| (id.clone(), c.clone())).collect();
        let mut flights = Flights::default();
        for (id, creature) in &creatures {
            let sheet = sheet(id.as_str(), &creature.fight)?;
            match (&creature.fight.throws, shoots(sheet)) {
                (Some(throws), true) => {
                    let (item, spec) = flight(throws, records).map_err(|e| format!("{id}: throws: {e}"))?;
                    flights.0.insert(item, spec);
                }
                (Some(_), false) => return Err(format!("{id}: it `throws`, but moveset `{}` has no hit of `source: Shot`", creature.fight.moveset)),
                (None, true) => return Err(format!("{id}: moveset `{}` has a hit of `source: Shot`, but the record says not what it `throws`", creature.fight.moveset)),
                (None, false) => {}
            }
            if let Some(senses) = &creature.senses {
                senses.validate().map_err(|e| format!("{id}: senses: {e:?}"))?;
                if !book.tables.contains_key(&sheet.key) {
                    return Err(format!("{id}: it has senses, but no table in tactics/ is for moveset `{}`", creature.fight.moveset));
                }
            }
            // Dead is seen by the body alone.
            let death = sheet.reactions.lookup(Tier::Death, Side::Front).and_then(|mov| sheet.moves.moves.get(&mov));
            if !death.is_some_and(|m| m.slots.iter().all(|s| body.socket(s.key).is_some())) {
                return Err(format!("{id}: moveset `{}` has no (Death, Front) reaction with a path in animation/body.ron", creature.fight.moveset));
            }
        }
        let rules = ActionRules { rules: rules.build().map_err(|e| format!("move rules: {e:?}"))?, slots: Box::new(slots) };
        Ok((Self { rules, data, body: BodyPaths(body), book, cast: Cast { creatures, player }, flights }, odd))
    }

    pub(crate) fn creatures(&self) -> &BTreeMap<RecordId, Creature> {
        &self.cast.creatures
    }

    /// Needs the engine's action plugin.
    pub(crate) fn add(self, app: &mut App) {
        for def in sf_combat::ALL_TUNABLES.iter().filter(|d| obeyed(d.name())) {
            app.register_tunables(&[*def]);
        }
        foes::add(app, self.book);
        shots::add(app, self.flights);
        app.add_plugins((SfCombatPlugin::<StandardCombat>::default(), SfDeathPlugin))
            .init_resource::<StandardCombat>()
            .init_resource::<Returned>()
            .insert_resource(self.rules)
            .insert_resource(self.data)
            .insert_resource(self.body)
            .insert_resource(self.cast)
            .add_systems(FixedUpdate, ((report_fallen, fall.after(AiCombatSystems)).chain().after(CombatSystems::Apply), let_go.after(ActionSystems::Command).before(CombatSystems::Gate)))
            .add_systems(Update, (wield, sway, hold_back, show_health.before(ScreenSystems::Sync)));
    }
}

/// Whether a move of `sheet` lets something fly.
fn shoots(sheet: &CompiledSheet) -> bool {
    sheet.moves.moves.values().flat_map(|m| &m.hits).any(|h| h.source == HitSource::Shot)
}

/// What flies, and how.
fn flight(throws: &Throw, records: &RecordDb) -> Result<(RecordId, ProjectileSpec), String> {
    let id = RecordId::new(&throws.item);
    records.get::<Item>(&id).ok_or_else(|| format!("no item `{}`", throws.item))?;
    let spec = records.get::<ProjectileSpec>(&id).ok_or_else(|| format!("no `{PROJECTILE_KIND}` record `{}` says how it flies", throws.item))?;
    if spec.speed_at(1.0) <= 0.0 {
        return Err(format!("its `{PROJECTILE_KIND}` record `{}` has no `speed`", throws.item));
    }
    Ok((id, spec.clone()))
}

/// Whether a tunable of the engine's combat changes something here, where nothing is locked on: how a creature picks its moves
/// and aims what it throws, the bar over who is fought, what a gamepad feels, the lean of a sheet that has one. The engine's plugins follow the values.
fn obeyed(name: &str) -> bool {
    const GROUPS: [&str; 6] = ["combat.npc.", "combat.hud.", "combat.feel.rumble.enabled", "combat.feel.thud.", "combat.lean.enabled", "combat.lean.rate_deg_s"];
    GROUPS.iter().any(|n| name.starts_with(n))
}

/// `fight` on a body of this size, with the moves it names.
fn combatant(id: CharacterId, fight: &Fight, sheet: &CompiledSheet, (radius, height): (f32, f32), hostile: bool) -> Combatant {
    Combatant::new(Fighter {
        id,
        moveset: sheet.key,
        vitals: Vitals { health: Pool::full(fight.health), stamina: Pool::full(fight.stamina), poise: (fight.poise > 0.0).then(|| Pool::full(fight.poise)) },
        weapon: sheet.weapon,
        hurt: HurtShape::from_capsule(radius, height),
        offense: Offense { attack: fight.attack },
        defense: Defense { absorb: 0.0, guard_absorb: 0.0, guard_stability: 0.0 },
        hostile,
        min_tier: Tier::Small,
        poise: PoiseSpec::default(),
    })
}

/// The weapon a fighter swings, a child of its body, there only while it swings.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Blade(pub WeaponShape);

/// The drawn body of one who fights, a child of the one that moves.
#[derive(Component)]
pub struct Figure;

/// The character's combat side; gives its state the moves its record names.
pub(crate) fn arm(cast: &Cast, data: &CombatData, id: CharacterId, state: &mut ActionState, size: (f32, f32)) -> Option<(Combatant, Blade)> {
    let sheet = data.movesets.sheets.get(&MovesetKey::of(&cast.player.moveset))?;
    state.mode.moveset = Some(sheet.key);
    let mut combatant = combatant(id, &cast.player, sheet, size, false);
    // The click that chose to come back is no swing.
    combatant.withheld = SWINGS;
    Some((combatant, Blade(sheet.weapon)))
}

pub(crate) fn blade(commands: &mut Commands, body: Entity, blade: Blade) {
    commands.entity(body).with_child((blade, Transform::default(), Visibility::Hidden));
}

/// The line of the level that places a creature, and which one that is.
#[derive(Component)]
pub(crate) struct Placed(pub PlacementId, pub RecordId);

/// A load's dead, by their line: where each lies and its yaw. [`place`] takes them.
#[derive(Resource, Default)]
pub(crate) struct Returned(pub Option<BTreeMap<PlacementId, (WorldPos, f32)>>);

/// The level's creatures at their places, whole; those that are dead lie where they fell. After a load every body is new, the dead ones too.
#[allow(clippy::too_many_arguments)] // system parameters
pub(crate) fn place(
    mut commands: Commands,
    level: Res<ActiveLevel>,
    cast: Res<Cast>,
    data: Res<CombatData>,
    feel: Res<Feel>,
    paths: Res<BodyPaths>,
    mut returned: ResMut<Returned>,
    mut book: ResMut<AiHostilities>,
    there: Query<(Entity, &Placed, &Combatant)>,
    mut clears: MessageWriter<ClearProjectiles>,
) {
    // What was in the air belongs to the game before.
    clears.write(ClearProjectiles);
    let loaded = returned.0.take();
    let (dead, living): (Vec<_>, Vec<_>) = there.iter().partition(|(.., c)| loaded.is_none() && c.fighter.dead());
    for (entity, ..) in living {
        commands.entity(entity).despawn();
    }
    for ((id, placement, at), n) in items::placed(&level.0).zip(FIRST..) {
        let Some(creature) = cast.creatures.get(&id).filter(|_| dead.iter().all(|(_, line, _)| line.0 != placement)) else { continue };
        let Some(sheet) = data.movesets.sheets.get(&MovesetKey::of(&creature.fight.moveset)) else { continue };
        let lies = loaded.as_ref().and_then(|dead| dead.get(&placement)).copied();
        // Level yaw 0 faces -z; the mover's 0 faces +z.
        let (pos, yaw) = lies.unwrap_or((at.pos, at.rotation.to_euler(EulerRot::YXZ).0 + std::f32::consts::PI));
        let (params, mover) = creature.params(&feel);
        let mut state = ActionState::new(RuleKey::of("loco")); // content: code (the framework's base move)
        state.mode.moveset = Some(sheet.key);
        let place = Transform::from_translation(WorldPos::ORIGIN.delta_f32(pos)).with_rotation(Quat::from_rotation_y(yaw));
        let mut fighter = combatant(CharacterId(n), &creature.fight, sheet, (creature.radius, creature.height), true);
        let mut figure = Transform::default();
        if lies.is_some() {
            fighter.fighter.vitals.health.cur = 0.0;
            figure = fallen(sheet, &paths.0).unwrap_or_default();
        }
        let body = commands
            .spawn((
                Name::new(id.to_string()),
                Placed(placement, id.clone()),
                creature.clone(),
                ActionCharacter::new(CharacterId(n), state, params),
                ActionBody::new(Locomotion::new(pos, yaw), mover, WorldPos::ORIGIN),
                fighter,
                Lockable { aim_height: 0.5 * creature.height },
                place,
                Visibility::default(),
            ))
            .with_child((Figure, figure, Visibility::default()))
            .id();
        blade(&mut commands, body, Blade(sheet.weapon));
        if let Some(throws) = &creature.fight.throws {
            commands.entity(body).insert(Throws { item: RecordId::new(&throws.item), left: throws.count });
        }
        foes::calm(&mut book, ActorKey(placement.0));
        if lies.is_none() {
            foes::wake(&mut commands, body, ActorKey(placement.0), creature, (pos, yaw));
        }
    }
}

/// How a body lies at the end of its death.
fn fallen(sheet: &CompiledSheet, paths: &SocketTracks) -> Option<Transform> {
    let death = sheet.moves.moves.get(&sheet.reactions.lookup(Tier::Death, Side::Front)?)?;
    let at = paths.socket(death.slots.last()?.key)?.sample(f32::MAX);
    Some(Transform::from_translation(at.translation).with_rotation(at.rotation))
}

/// While the game waits for a screen, a click is the screen's.
fn hold_back(time: Res<Time<Virtual>>, mut players: Query<&mut Combatant, With<Player>>) {
    for mut player in players.iter_mut().filter(|_| time.is_paused()) {
        player.withheld = SWINGS;
    }
}

/// It stays the screen's until the button is let go: held on, it swings nothing once the game goes on.
pub(crate) fn let_go(mut players: Query<(&mut Combatant, &ActionCharacter), With<Player>>) {
    for (mut player, character) in &mut players {
        if !character.command.buttons.held.contains(ActionClass::Light) && player.withheld != ClassSet::EMPTY {
            player.withheld = ClassSet::EMPTY;
        }
    }
}

/// The player's health on the engine's HUD, and their breath under water.
fn show_health(players: Query<(&Combatant, Option<&Breath>), With<Player>>, strings: Res<UiLocalizer>, mut hud: ResMut<HudView>) {
    let bar = |c: &Combatant| {
        let Pool { cur, max } = c.fighter.vitals.health;
        HudBar { id: "health".into(), label: strings.0.text("hud-health").unwrap_or_default(), current: cur, max }
    };
    let bars: Vec<_> = players.iter().flat_map(|(c, breath)| std::iter::once(bar(c)).chain(pool::breath_bar(breath, &strings))).collect();
    if hud.bars != bars {
        hud.bars = bars;
    }
}

/// Who has not fallen yet.
type Standing = Without<CorpseShape>;

/// Who is dead uses nothing, lies where it stood and is in nobody's way. So is who fell out of the level.
fn fall(
    mut commands: Commands,
    mut fallen: MessageReader<BodyFellOut>,
    mut bodies: Query<(Entity, &mut Combatant, &ActionBody), Standing>,
    mut deaths: MessageWriter<CombatantDied>,
) {
    let fallen: Vec<_> = fallen.read().map(|f| f.entity).collect();
    for (entity, mut combatant, body) in &mut bodies {
        let out = fallen.contains(&entity);
        if out && !combatant.fighter.dead() {
            combatant.fighter.vitals.health.cur = 0.0;
            deaths.write(CombatantDied { who: entity, killer: None });
        }
        if !combatant.fighter.dead() {
            continue;
        }
        foes::sleep(&mut commands, entity);
        commands.entity(entity).remove::<InteractionUser>();
        if out || body.loco.grounded.is_some() {
            lie_down(&mut commands, entity, body);
        }
    }
}

/// Where `tracks` put a fighter's weapon or body in the move it plays.
fn pose(data: &CombatData, tracks: &SocketTracks, fighter: &Combatant, character: &ActionCharacter) -> Option<Transform> {
    let (slot, t) = data.movesets.spec(fighter.fighter.moveset, character.state.mov)?.slot_at(character.output.clock.1)?;
    let at = tracks.socket(slot)?.sample(t);
    Some(Transform::from_translation(at.translation).with_rotation(at.rotation))
}

/// The weapon follows its path while one swings, and so does the item in the hand; at rest the item is where it is held, and the dead hold none.
fn wield(
    data: Res<CombatData>,
    fighters: Query<(&Combatant, &ActionCharacter)>,
    mut blades: Query<(&ChildOf, &Blade, &mut Transform, &mut Visibility)>,
    mut held: Query<(&ChildOf, &Held, &mut Transform, &mut Visibility), Without<Blade>>,
) {
    let swing = |body: Entity| fighters.get(body).ok().and_then(|(fighter, c)| Some((pose(&data, &data.sockets, fighter, c)?, fighter.fighter.weapon)));
    let middle = |(at, w): (Transform, WeaponShape)| at * Transform::from_translation(w.a.midpoint(w.b));
    for (body, _, mut at, mut seen) in &mut blades {
        let now = swing(body.parent());
        seen.set_if_neq(if now.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        if let Some(now) = now {
            *at = middle(now);
        }
    }
    for (body, rest, mut at, mut seen) in &mut held {
        let dead = fighters.get(body.parent()).is_ok_and(|(f, _)| f.fighter.dead());
        seen.set_if_neq(if dead { Visibility::Hidden } else { Visibility::Inherited });
        at.set_if_neq(swing(body.parent()).map_or(Transform::from_translation(rest.0), middle));
    }
}

/// A drawn body follows its path in a move that has one; a dead one stays as its last move left it.
fn sway(data: Res<CombatData>, paths: Res<BodyPaths>, fighters: Query<(&Combatant, &ActionCharacter)>, mut figures: Query<(&ChildOf, &mut Transform), With<Figure>>) {
    for (body, mut at) in &mut figures {
        let Ok((fighter, character)) = fighters.get(body.parent()) else { continue };
        match pose(&data, &paths.0, fighter, character) {
            Some(now) => _ = at.set_if_neq(now),
            None if !fighter.fighter.dead() => _ = at.set_if_neq(Transform::IDENTITY),
            None => {}
        }
    }
}
