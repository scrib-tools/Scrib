//! Water (a level's `water` or `sea`): the engine's swimming and breath (`sf_swim_bevy`) on it. The sample's own part: where the water is, who
//! drowns and who sinks (`sample.swimmer`, `records/swimming.ron`; without a record one swims and needs no air), what drowning does to
//! health, and the breath on the HUD. The query, the drawn pool and the sea with its shore are the engine's (`sf_water_host_bevy`). A level without water runs none of this.

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use sf_action::Forced;
use sf_action_bevy::{ActionCharacter, ActionSystems};
use sf_combat::{Side, Tier};
use sf_combat_bevy::{CombatData, CombatSystems, Combatant, CombatantDied};
use sf_controller_bevy::ControllerSystems;
use sf_level::Level;
use sf_physics_bevy::PhysicsSystems;
use sf_records::{RecordDb, RecordId};
use sf_swim_bevy::breath::Breath;
use sf_swim_bevy::{BreathPlugin, Drowning, Drowns, Sinks, SwimPlugin, breath, swim};
use sf_tunables_bevy::TunablesAppExt;
use sf_ui_bevy::UiLocalizer;
use sf_ui_screens::HudBar;
use sf_water::{Cascades, DefaultWaterSource, SeaWind, SeaWindSettings, ShoreSettings, WaterBody, WaterKind, WaterShape, WaterWorld, WaveTerms, WorldspaceWater};
use sf_water_host_bevy::level::sea_of;
use sf_water_host_bevy::{Pool, Pools, Sea, Water, WaterHostSystems, WaterLook, sea_parts, standing, tunables, volumes};
use sf_world::WorldspaceId;

use crate::fight::{Creature, PLAYER, Placed};
use crate::Player;

/// The waves of the sample's sea: any number, the same at every start.
const SEA_SEED: u32 = 1; // tunables: const (a seed)

/// The record kind of how one is in water.
pub const SWIMMER_KIND: &str = "sample.swimmer";

/// How a creature or the player is in water (`sample.swimmer`, its id the creature's or `sample/player`).
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Swimmer {
    /// It needs air.
    pub drowns: bool,
    /// It never swims: it stands on the ground under the water.
    pub sinks: bool,
}

#[derive(Resource)]
struct Swimmers(BTreeMap<RecordId, Swimmer>);

/// # Errors
/// A `sample.swimmer` record is nobody's.
pub(crate) fn check(records: &RecordDb, creatures: &BTreeMap<RecordId, Creature>) -> Result<(), String> {
    let nobody = records.iter::<Swimmer>().find(|(id, _)| id.as_str() != PLAYER && !creatures.contains_key(id));
    nobody.map_or(Ok(()), |(id, _)| Err(format!("{id}: `{SWIMMER_KIND}`, but there is no such creature, nor is it `{PLAYER}`")))
}

/// The level's ground from above: the least and the greatest (x, z) of its objects.
fn ground(level: &Level) -> (Vec2, Vec2) {
    level.objects.iter().fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |(lo, hi), o| {
        let ((w, l), (sin, cos)) = (o.shape.footprint(), o.yaw.to_radians().sin_cos());
        let half = 0.5 * Vec2::new((w * cos).abs() + (l * sin).abs(), (w * sin).abs() + (l * cos).abs());
        (lo.min(Vec2::new(o.at.x, o.at.z) - half), hi.max(Vec2::new(o.at.x, o.at.z) + half))
    })
}

/// The level's still pool, as wide as its ground.
fn still(app: &mut App, level: &Level, id: WorldspaceId, height: f32) {
    let (lo, hi) = ground(level);
    // An outline, not `Bounds`: who falls off the level falls, and does not swim beside it.
    let outline = [(lo.x, lo.y), (hi.x, lo.y), (hi.x, hi.y), (lo.x, hi.y)].map(|(x, z)| Vec2::new(x, z).as_dvec2()).to_vec();
    let body = WaterBody {
        id: RecordId::new("sample/water"), // content: code (the one water of a level, named nowhere else)
        worldspace: id.clone(),
        kind: WaterKind::Pool,
        shape: WaterShape::Polygon { outline, holes: Vec::new() },
        level: height.into(),
        priority: 0,
        optics: None,
        waves: WaveTerms::FLAT,
        flow: None,
    };
    let mut world = WaterWorld::new();
    world.insert(id.clone(), WorldspaceWater::new(vec![body]));
    // As wide as the outline, no wider: it is seen where it is felt.
    let drawn = Pool { level: height, look: WaterLook::default(), bounds: Some([lo, hi]) };
    sf_water_host_bevy::add(app, world, Pools::new([(id, drawn)].into_iter().collect()));
}

/// The level's sea under its own wind, on the shore and the bed of its land.
fn sea(app: &mut App, level: &Level, id: &WorldspaceId) {
    let Some((input, mask)) = sea_of(level, id) else { return };
    let (params, bodies) = sea_parts(&DefaultWaterSource, &input.place(), input.wind);
    let mut settings = ShoreSettings::default();
    tunables::bind_shore(app, &mut settings);
    let sea = Sea { place: input.place(), params, cascades: Cascades::default(), seed: SEA_SEED, shore: settings };
    let water = sea.water(bodies);
    let mut world = WaterWorld::new();
    world.insert(id.clone(), water);
    sf_water_host_bevy::add(app, world, Pools::default());
    sf_water_host_bevy::add_step(app);
    app.configure_sets(FixedUpdate, WaterHostSystems::Step.before(PhysicsSystems::Step));
    tunables::bind_sea_wind(app, input.wind.toward, None, Some(input.wind));
    let wind = SeaWind::new(input.wind, SeaWindSettings::default()).with_fixed(Some(input.wind));
    sf_water_host_bevy::add_sea(app, sea, Some(wind));
    if let Some(mask) = mask {
        sf_water_host_bevy::add_shore(app, Arc::new(mask), settings, None);
    }
}

/// Needs the engine's combat and action plugins.
pub(crate) fn add(app: &mut App, level: &Level, records: &RecordDb) {
    for list in tunables::LISTS {
        app.register_tunables(list);
    }
    app.register_tunables(sf_water::TUNABLES).register_tunables(sf_shore::TUNABLES);
    if level.water.is_none() && level.sea.is_none() && !volumes::any(level) {
        // Known all the same: a value in the records for one is no mistake.
        app.register_tunables(swim::TUNABLES).register_tunables(swim::SPEED_TUNABLES).register_tunables(swim::STROKE_TUNABLES);
        app.register_tunables(breath::TUNABLES);
        return;
    }
    let id = WorldspaceId::new(&level.name);
    if let Some(water) = level.water {
        still(app, level, id, water.level);
    } else if level.sea.is_some() {
        sea(app, level, &id);
    } else {
        sf_water_host_bevy::add(app, WaterWorld::new(), Pools::default());
    }
    volumes::add(app, level, &WorldspaceId::new(&level.name), WaterLook::default());
    standing::add(app, &Arc::new(level.clone()), &WorldspaceId::new(&level.name));
    app.insert_resource(Swimmers(records.iter::<Swimmer>().map(|(id, s)| (id.clone(), *s)).collect()))
        .configure_sets(FixedUpdate, ControllerSystems::Drive.after(ActionSystems::Move))
        .add_plugins((SwimPlugin::<Water>::default(), BreathPlugin::<Water>::default()))
        .add_observer(player_in)
        .add_observer(creature_in)
        .add_systems(
            FixedUpdate,
            (
                drown.after(CombatSystems::Step).before(CombatSystems::Apply).run_if(on_message::<Drowning>),
                sink_dead.after(CombatSystems::Apply).run_if(on_message::<CombatantDied>),
            ),
        );
}

fn mark(commands: &mut Commands, body: Entity, Swimmer { drowns, sinks }: Swimmer) {
    let mut body = commands.entity(body);
    if drowns {
        body.try_insert(Drowns);
    }
    if sinks {
        body.try_insert(Sinks);
    }
}

fn player_in(new: On<Insert<Player>>, swimmers: Res<Swimmers>, mut commands: Commands) {
    let how = swimmers.0.iter().find(|(id, _)| id.as_str() == PLAYER).map(|(_, s)| *s);
    mark(&mut commands, new.entity, how.unwrap_or_default());
}

/// One that a load brings back dead sinks, whatever it was.
fn creature_in(new: On<Insert<Placed>>, who: Query<(&Placed, &Combatant)>, swimmers: Res<Swimmers>, mut commands: Commands) {
    let Ok((placed, fighter)) = who.get(new.entity) else { return };
    let dead = Swimmer { drowns: false, sinks: true };
    mark(&mut commands, new.entity, if fighter.fighter.dead() { dead } else { swimmers.0.get(&placed.1).copied().unwrap_or_default() });
}

/// Drowning takes health; with none left one dies as of a blow that nobody struck.
fn drown(mut drowning: MessageReader<Drowning>, data: Res<CombatData>, mut bodies: Query<(&mut Combatant, &mut ActionCharacter)>, mut deaths: MessageWriter<CombatantDied>) {
    for d in drowning.read() {
        let Ok((mut combatant, mut character)) = bodies.get_mut(d.body) else { continue };
        let fighter = &mut combatant.fighter;
        if fighter.dead() {
            continue;
        }
        fighter.vitals.health.cur = (fighter.vitals.health.cur - d.damage).max(0.0);
        if fighter.dead() {
            let death = data.movesets.sheets.get(&fighter.moveset).and_then(|s| s.reactions.lookup(Tier::Death, Side::Front));
            character.state.forced = death.map(|rule| Forced { rule, side: Side::Front as u8 });
            deaths.write(CombatantDied { who: d.body, killer: None });
        }
    }
}

/// The dead need no air and do not swim: they sink to where they can lie.
fn sink_dead(mut deaths: MessageReader<CombatantDied>, mut commands: Commands) {
    for d in deaths.read() {
        commands.entity(d.who).try_remove::<(Drowns, Breath)>().try_insert(Sinks);
    }
}

/// The breath on the HUD, in whole percent, while it is short.
pub(crate) fn breath_bar(breath: Option<&Breath>, strings: &UiLocalizer) -> Option<HudBar> {
    let breath = breath.filter(|b| b.is_short())?;
    let label = strings.0.text("hud-breath").unwrap_or_default();
    Some(HudBar { id: "breath".into(), label, current: (100.0 * breath.share()).round(), max: 100.0 })
}
