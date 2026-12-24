//! Water (a level's `water`): the engine's swimming and breath (`sf_swim_bevy`) on it. The sample's own part: where the water is, who
//! drowns and who sinks (`sample.swimmer`, `records/swimming.ron`; without a record one swims and needs no air), what drowning does to
//! health, and what is seen of it. A level without water runs none of this.

use std::collections::BTreeMap;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use sf_action::Forced;
use sf_action_bevy::{ActionCharacter, ActionSystems};
use sf_combat::{Side, Tier};
use sf_combat_bevy::{CombatData, CombatSystems, Combatant, CombatantDied};
use sf_controller_bevy::ControllerSystems;
use sf_level::Level;
use sf_records::{RecordDb, RecordId};
use sf_swim_bevy::breath::Breath;
use sf_swim_bevy::{BreathPlugin, Drowning, Drowns, Sinks, SwimPlugin, SwimWater, breath, swim};
use sf_tunables_bevy::TunablesAppExt;
use sf_ui_bevy::UiLocalizer;
use sf_ui_screens::HudBar;
use sf_water::{WaterBody, WaterKind, WaterQuery, WaterShape, WaterWorld, WaveTerms, WorldspaceWater};
use sf_world::WorldspaceId;

use crate::fight::{Creature, PLAYER, Placed};
use crate::tunables::WATER_OPACITY;
use crate::{ActiveLevel, Player};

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

/// The level's water.
#[derive(Resource)]
struct Water(WaterWorld);

impl SwimWater for Water {
    fn query(&self) -> &dyn WaterQuery {
        &self.0
    }
}

#[derive(Resource)]
struct Swimmers(BTreeMap<RecordId, Swimmer>);

/// How the water's surface is drawn, live from `sample.water.*`; there only where there is water.
#[derive(Resource)]
pub(crate) struct WaterLook {
    opacity: f32,
}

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

/// Needs the engine's combat and action plugins.
pub(crate) fn add(app: &mut App, level: &Level, records: &RecordDb) {
    let Some(water) = level.water else {
        // Known all the same: a value in the records for one is no mistake.
        app.register_tunables(swim::TUNABLES).register_tunables(swim::SPEED_TUNABLES).register_tunables(swim::STROKE_TUNABLES);
        app.register_tunables(breath::TUNABLES).register_tunables(&[&WATER_OPACITY]);
        return;
    };
    let (lo, hi) = ground(level);
    let id = WorldspaceId::new(&level.name);
    // An outline, not `Bounds`: who falls off the level falls, and does not swim beside it.
    let outline = [(lo.x, lo.y), (hi.x, lo.y), (hi.x, hi.y), (lo.x, hi.y)].map(|(x, z)| Vec2::new(x, z).as_dvec2()).to_vec();
    let body = WaterBody {
        id: RecordId::new("sample/water"), // content: code (the one water of a level, named nowhere else)
        worldspace: id.clone(),
        kind: WaterKind::Pool,
        shape: WaterShape::Polygon { outline, holes: Vec::new() },
        level: water.level.into(),
        priority: 0,
        optics: None,
        waves: WaveTerms::FLAT,
        flow: None,
    };
    let mut world = WaterWorld::new();
    world.insert(id, WorldspaceWater::new(vec![body]));
    app.insert_resource(Water(world))
        .insert_resource(Swimmers(records.iter::<Swimmer>().map(|(id, s)| (id.clone(), *s)).collect()))
        .insert_resource(WaterLook { opacity: WATER_OPACITY.default_value() })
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
    let _ = app.add_tunable(&WATER_OPACITY).bind_resource(|l: &mut WaterLook, v| l.opacity = v);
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

/// The drawn surface.
#[derive(Component)]
pub(crate) struct Surface;

/// The surface, seen from above and from below.
pub(crate) fn draw(
    mut commands: Commands,
    level: Res<ActiveLevel>,
    look: Res<WaterLook>,
    drawn: Query<&MeshMaterial3d<StandardMaterial>, With<Surface>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(water) = level.0.water else { return };
    let [r, g, b] = sf_level::Material::Blue.srgb();
    let base_color = Color::srgba(r, g, b, look.opacity);
    if let Ok(old) = drawn.single() {
        if let Some(mut old) = materials.get_mut(&old.0) {
            old.base_color = base_color;
        }
        return;
    }
    let (lo, hi) = ground(&level.0);
    let at = 0.5 * (lo + hi);
    commands.spawn((
        Surface,
        Name::new("water"),
        Mesh3d(meshes.add(Plane3d::new(Vec3::Y, 0.5 * (hi - lo)))),
        MeshMaterial3d(materials.add(StandardMaterial { base_color, alpha_mode: AlphaMode::Blend, cull_mode: None, double_sided: true, ..default() })),
        Transform::from_xyz(at.x, water.level, at.y),
    ));
}
