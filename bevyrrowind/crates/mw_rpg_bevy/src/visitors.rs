//! Who breaks off a rest (`superfargoth/docs/specs/rest.md` "Visitors"), the game's side of `sf_rpg::visitors`: the facts the
//! records ask for, a region's own list of creatures (`Region::sleep_creature`), and the visitor's body in the world.
//!
//! - **Before the time passes** ([`expect`]): who comes and after how many hours, and where they will stand. With no place to
//!   stand nobody comes, and the rest goes on. Water deeper than `rest.visitors.wade_m` is no place ([`WaterOver`]).
//! - **After it** ([`arrive`]): each becomes a placement of the world's changes, as anything a game puts there, so a save keeps
//!   them; a line says that the player was woken. Whoever is left alone is gone when the place is loaded a day later
//!   (`world.reset.ephemeral.*`).
//! - **Told beforehand** ([`unsafe_here`]): the rest screen says so where somebody hostile is likely in a night.
//! - **To fight** ([`set_on`]): once the body is there and can perceive, by the order scripts use ([`ScriptFight::Start`]).
//! - **Off** (`rest.visitors.enabled`) until the owner has seen it.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use bevy_math::Quat;
use mw_game_core::player::{HOST_KEY, PlayerBody};
use mw_rpg::{LevelledRoll, levelled_creature};
use mw_walkers_bevy::script_fights::ScriptFight;
use mw_world::place::CellHere;
use sf_action_bevy::ActionBody;
use sf_ai::PerceptTarget;
use sf_ai_bevy::{AiActor, AiAwareness, AiHostilities, PerceivablePose};
use sf_coords::{WorldPos, WorldTransform};
use sf_physics_bevy::Physics;
use sf_player_bevy::{StandRoom, stand_place};
use sf_records::{RecordDb, RecordId};
use sf_rpg::ActorKey;
use sf_rpg::loot::{LootAsk, LootTables, seed};
use sf_rpg::rest::{RestKind, RestPlan};
use sf_rpg::rules::{FactKey, FactTable, FactValue, NoResolver};
use sf_rpg::visitors::{AREA_FACT, VisitorTables};
use sf_sky_bevy::{GameClock, SkyConfig};
use sf_sky_bevy::sf_ids::clock::{GameInstant, MS_PER_HOUR};
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_ui_bevy::{Toasts, UiLocalizer};
use sf_vfs::VfsPath;
use sf_world::{Placement, PlacementClass, PlacementFlags, PlacementId, RecordRef, ResetClass, WorldspaceId};
use sf_world_bevy::{ActiveWorldspace, WorldOverlay};
use tes3::esp::Region;

use crate::dialogue::WorldSheets;
use crate::inventory::{ItemRecords, player_level};
use crate::place::PlayerCell;
use crate::rest::hours_of;

/// Salt of a night's rolls, apart from the other users of the clock.
const NIGHT_SALT: u64 = 0x4E49_4748_5453; // tunables: const (seed layout: "NIGHTS")

// spec: superfargoth/docs/specs/rest.md
/// `rest.visitors.enabled`: somebody can break off a rest.
pub const ENABLED: Def<bool> = def!(bool "rest.visitors.enabled" = false)
    .help("Somebody may come by while the player sleeps or waits and break it off (records `sf.rpg.visitor`); off: nobody comes")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `rest.visitors.often`: how often they come, against what the records say.
pub const OFTEN: Def<f32> = def!(float "rest.visitors.often" = 1.0)
    .range(0.0, 20.0)
    .unit(Unit::Ratio)
    .help("Times the chance of every visitor's record; 0: nobody comes")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `rest.visitors.radius_m`: the room a visitor needs to stand and to come nearer.
pub const RADIUS_M: Def<f32> = def!(float "rest.visitors.radius_m" = 0.6)
    .range(0.2, 3.0)
    .unit(Unit::Meters)
    .help("Half the width of the way a visitor needs between them and the player")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `rest.visitors.step_m`: how steep the way may be.
pub const STEP_M: Def<f32> = def!(float "rest.visitors.step_m" = 0.8)
    .range(0.1, 2.0)
    .unit(Unit::Meters)
    .help("How far up or down one metre of the way between a visitor and the player may lead")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `rest.visitors.wade_m`: how deep the water on the way may be.
pub const WADE_M: Def<f32> = def!(float "rest.visitors.wade_m" = 0.5)
    .range(0.0, 3.0)
    .unit(Unit::Meters)
    .help("The deepest water a visitor stands in or comes through")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `rest.visitors.warn_from`: from which risk the rest screen calls a place unsafe.
pub const WARN_FROM: Def<f32> = def!(float "rest.visitors.warn_from" = 0.1)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("The rest screen warns where a night's sleep is broken off by somebody hostile at least this often")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `rest.visitors.warn_hours`: the night that the warning judges.
pub const WARN_HOURS: Def<i64> = def!(int "rest.visitors.warn_hours" = 8)
    .range(1, 24)
    .unit(Unit::Count)
    .help("How many hours of sleep from now on the rest screen's warning is about")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The visitors' tunables (the game catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED, &OFTEN, &RADIUS_M, &STEP_M, &WADE_M, &WARN_FROM, &WARN_HOURS];

/// The tunables' live values.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct VisitorSettings {
    pub enabled: bool,
    pub often: f32,
    pub room: StandRoom,
    pub wade: f32,
    pub warn_from: f32,
    pub warn_hours: u32,
}

impl Default for VisitorSettings {
    fn default() -> Self {
        let room = StandRoom { radius: RADIUS_M.default_value(), step: STEP_M.default_value() };
        Self { enabled: ENABLED.default_value(), often: OFTEN.default_value(), room, wade: WADE_M.default_value(), warn_from: WARN_FROM.default_value(), warn_hours: hours_of(WARN_HOURS.default_value()) }
    }
}

/// How deep the water over a point of a worldspace is, metres; `None`: there is none. Handed in by whoever has the game's
/// water; without it every place is dry.
#[derive(Resource, Clone, Copy)]
pub struct WaterOver(pub fn(&World, &WorldspaceId, WorldPos) -> Option<f32>);

/// Visitors who came to fight and have no body yet.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct ComingToFight(pub Vec<PlacementId>);

/// With `rest::add`.
pub(crate) fn add(app: &mut App) {
    app.init_resource::<VisitorSettings>().init_resource::<ComingToFight>().add_message::<ScriptFight>().register_tunables(TUNABLES);
    let _ = app.add_tunable(&ENABLED).bind_resource(|s: &mut VisitorSettings, v| s.enabled = v);
    let _ = app.add_tunable(&OFTEN).bind_resource(|s: &mut VisitorSettings, v| s.often = v);
    let _ = app.add_tunable(&RADIUS_M).bind_resource(|s: &mut VisitorSettings, v| s.room.radius = v);
    let _ = app.add_tunable(&STEP_M).bind_resource(|s: &mut VisitorSettings, v| s.room.step = v);
    let _ = app.add_tunable(&WADE_M).bind_resource(|s: &mut VisitorSettings, v| s.wade = v);
    let _ = app.add_tunable(&WARN_FROM).bind_resource(|s: &mut VisitorSettings, v| s.warn_from = v);
    let _ = app.add_tunable(&WARN_HOURS).bind_resource(|s: &mut VisitorSettings, v| s.warn_hours = hours_of(v));
    app.add_systems(Update, set_on.run_if(|c: Res<ComingToFight>| !c.0.is_empty()));
}

/// Who will be there when the rest is broken off.
#[derive(Clone, Debug, PartialEq)]
pub struct Expected {
    pub worldspace: WorldspaceId,
    pub who: Vec<(RecordId, WorldTransform)>,
    pub hostile: bool,
}

/// Where and when the player rests: what the records' conditions ask.
struct Night {
    now: GameInstant,
    day_ms: u64,
    level: u16,
    here: Option<CellHere>,
    worldspace: WorldspaceId,
}

impl Night {
    fn of(world: &mut World) -> Option<Self> {
        Some(Self {
            worldspace: world.get_resource::<ActiveWorldspace>()?.0.clone()?,
            now: world.get_resource::<GameClock>()?.now,
            day_ms: world.get_resource::<SkyConfig>().map_or_else(|| SkyConfig::default().day_ms(), SkyConfig::day_ms),
            level: player_level(&WorldSheets(world)),
            here: world.get_resource::<PlayerCell>().and_then(|c| c.0.clone()),
        })
    }

    /// A fact's value `after` hours from now.
    fn value(&self, facts: &FactTable, key: FactKey, after: u32) -> FactValue {
        let here = self.here.as_ref();
        match facts.text(key) {
            #[expect(clippy::cast_possible_truncation, reason = "an hour of the day")]
            "world.hour" => FactValue::Float(self.now.plus(u64::from(after) * MS_PER_HOUR).hour_of_day(self.day_ms) as f32),
            "world.inside" => FactValue::Int(here.is_some_and(|h| h.interior).into()),
            AREA_FACT => here.and_then(|h| h.region.as_deref()).map_or(FactValue::Missing, |r| FactValue::Id(RecordId::new(r))),
            "world.place" => FactValue::Id(here.map_or_else(|| RecordId::new(self.worldspace.as_str()), |h| RecordId::new(&h.name))),
            "player.level" => FactValue::Int(self.level.into()),
            other => {
                warn!("visitors: nothing answers `{other}`");
                FactValue::Missing
            }
        }
    }

    /// The region's own list ([`own_list`]).
    fn own_list(&self, db: &RecordDb) -> Option<RecordId> {
        own_list(db, self.here.as_ref()?.region.as_deref()?)
    }
}

/// The records of a load, read; what is wrong is logged.
fn tables(db: &RecordDb) -> (LootTables, VisitorTables) {
    let (lists, wrong) = LootTables::build(db, |id| is_actor(db, id), &NoResolver);
    let (visitors, odd) = VisitorTables::build(db, |id| lists.contains(id), &NoResolver);
    wrong.iter().map(ToString::to_string).chain(odd).for_each(|e| warn!("visitors: {e}"));
    (lists, visitors)
}

/// Whether a night's sleep here is likely to be broken off by somebody hostile (`rest.visitors.warn_from`).
pub fn unsafe_here(world: &mut World) -> bool {
    let Some(settings) = world.get_resource::<VisitorSettings>().copied().filter(|s| s.enabled) else { return false };
    let Some(db) = world.get_resource::<ItemRecords>().map(|r| r.0.clone()) else { return false };
    let Some(night) = Night::of(world) else { return false };
    let (_, visitors) = tables(&db);
    let own = night.own_list(&db).is_some();
    let plan = RestPlan::new(settings.warn_hours, RestKind::Sleep, settings.warn_hours);
    let risk = visitors.risk(&plan, settings.often, |v| v.hostile && (v.who.is_some() || own), &mut |key, after| night.value(visitors.facts(), key, after));
    risk > 0.0 && risk >= settings.warn_from
}

/// Draws who breaks off `plan` and shortens it to the hour they come (module docs).
pub fn expect(world: &mut World, plan: &mut RestPlan) -> Option<Expected> {
    let settings = world.get_resource::<VisitorSettings>().copied().filter(|s| s.enabled)?;
    let db = world.get_resource::<ItemRecords>()?.0.clone();
    let night = Night::of(world)?;
    let (feet, yaw) = {
        let body = world.query_filtered::<&ActionBody, With<PlayerBody>>().iter(world).next()?;
        (body.loco.position, body.loco.motion.yaw)
    };

    let (lists, visitors) = tables(&db);
    let (level, rolls) = (night.level, seed(&[NIGHT_SALT, night.now.0]));
    let visit = visitors.draw(plan, settings.often, rolls, &mut |key, after| night.value(visitors.facts(), key, after))?;
    let (visitor, after) = (visit.visitor, visit.after);

    let mut roll = LevelledRoll::new(&[rolls]);
    let drawn = match &visitor.who {
        Some(list) => lists.draw(list, &mut LootAsk { level: level.into(), facts: &mut |key| night.value(lists.facts(), key, after), seed: rolls }),
        None => night.own_list(&db).map(|list| (list, 1)).into_iter().collect(),
    };
    let physics = world.get_resource::<Physics>()?;
    let water = world.get_resource::<WaterOver>().copied();
    let dry = |at| water.and_then(|w| (w.0)(world, &night.worldspace, at)).is_none_or(|deep| deep <= settings.wade);
    let mut taken: Vec<WorldPos> = Vec::new();
    let mut who = Vec::new();
    for (id, count) in drawn {
        for _ in 0..count {
            // A list of the game's own may name another, or nobody.
            let Some(id) = levelled_creature(&db, &id, level, &mut roll).filter(|id| is_actor(&db, id)) else { continue };
            let Some(pos) = stand_place(physics, feet, yaw, visitor.away, settings.room, &taken, dry) else { break };
            taken.push(pos);
            who.push((id, WorldTransform { pos, rotation: facing(pos, feet), ..WorldTransform::IDENTITY }));
        }
    }
    if who.is_empty() {
        info!("visitors: `{}` would come, but nobody is on the list or there is no place to stand", visitor.id);
        return None;
    }
    info!("visitors: `{}` after {after} h: {:?}", visitor.id, who.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>());
    plan.interrupt_at = Some(after);
    Some(Expected { worldspace: night.worldspace, who, hostile: visitor.hostile })
}

fn is_actor(db: &RecordDb, id: &RecordId) -> bool {
    mw_world::source::resolve_base(db, id.as_str()).is_some_and(|b| b.class == PlacementClass::Actor)
}

/// The creatures Morrowind lets come to a sleeper in `region`.
fn own_list(db: &RecordDb, region: &str) -> Option<RecordId> {
    let region = db.get::<Region>(&RecordId::new(region))?;
    (!region.sleep_creature.is_empty()).then(|| RecordId::new(&region.sleep_creature))
}

/// Turned from `at` to `to`, upright (yaw 0 faces -z).
fn facing(at: WorldPos, to: WorldPos) -> Quat {
    let d = at.delta(to).as_vec3();
    Quat::from_rotation_y(f32::atan2(-d.x, -d.z))
}

/// Puts the visitors into the world and says so (module docs).
pub fn arrive(world: &mut World, expected: Expected, slept: bool) {
    let (Some(db), Some(overlay)) = (world.get_resource::<ItemRecords>().map(|r| r.0.clone()), world.get_resource::<WorldOverlay>().map(|o| o.0.clone())) else { return };
    let now = world.get_resource::<GameClock>().map_or(0, |c| c.now.0);
    let placed: Vec<Placement> = {
        let mut overlay = overlay.write().unwrap_or_else(std::sync::PoisonError::into_inner);
        let stand = |(id, transform): &(RecordId, WorldTransform)| {
            let base = mw_world::source::resolve_base(&db, id.as_str())?;
            let mut placement = Placement {
                id: PlacementId(0),
                base: RecordRef::new(base.tag, id.clone()),
                model: base.model.and_then(|m| VfsPath::new(&m).ok()),
                transform: *transform,
                class: base.class,
                flags: PlacementFlags::empty(),
            };
            placement.id = overlay.spawn(expected.worldspace.clone(), placement.clone());
            overlay.mark(placement.id, ResetClass::Ephemeral, now);
            Some(placement)
        };
        expected.who.iter().filter_map(stand).collect()
    };
    if expected.hostile {
        world.get_resource_or_init::<ComingToFight>().0 = placed.iter().map(|p| p.id).collect();
    }
    crate::breakable::spawn_live(world, &expected.worldspace, placed);
    let words = crate::chargen_screen::tr(world.get_resource::<UiLocalizer>().map(|l| &l.0), if slept { "rest-visitor-woke" } else { "rest-visitor-came" });
    if let Some(mut toasts) = world.get_resource_mut::<Toasts>() {
        toasts.push(words);
    }
}

/// Tells each visitor who came to fight to do so, once they are there; one who is gone, or of another game, is forgotten.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn set_on(
    mut coming: ResMut<ComingToFight>,
    bodies: Query<&AiActor, (With<AiAwareness>, With<PerceivablePose>)>,
    book: Option<Res<AiHostilities>>,
    overlay: Option<Res<WorldOverlay>>,
    mut orders: MessageWriter<ScriptFight>,
) {
    let target = PerceptTarget::Player(HOST_KEY);
    coming.0.retain(|id| {
        let actor = ActorKey(id.0);
        let there = overlay.as_ref().is_some_and(|o| o.0.read().unwrap_or_else(std::sync::PoisonError::into_inner).is_spawned(*id));
        if !there || book.as_ref().is_some_and(|b| b.hostile(actor, target)) {
            return false;
        }
        if bodies.iter().any(|a| a.0 == actor) {
            orders.write(ScriptFight::Start { actor, target });
        }
        true
    });
}

#[cfg(test)]
mod tests {
    use bevy_math::Vec3;

    use super::*;

    #[test]
    fn a_visitor_looks_at_the_player() {
        let at = WorldPos::ORIGIN.offset(Vec3::new(3.0, 0.0, 4.0));
        let looks = facing(at, WorldPos::ORIGIN) * Vec3::NEG_Z;
        assert!(looks.distance(Vec3::new(-0.6, 0.0, -0.8)) < 1e-5, "{looks}");
    }
}
