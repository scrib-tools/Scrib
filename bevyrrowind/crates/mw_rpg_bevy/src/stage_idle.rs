//! The living idle of the player on the Wear view's stage (superfargoth `inventory.md` "Idle on the stage"): while the stage
//! is up its copies follow a double of the body (`sf_character_bevy` [`StageDouble`]) that stands as an `inv.stage_idle` row
//! says, in real time, the game paused. The body in the world is only read.
//!
//! The stage shows what the player has equipped: a weapon is out there ([`StageReadiness`]) though the player opened the bag
//! with it put away; the double takes the stance of that, not of the world.

use std::collections::{BTreeMap, HashSet};

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use bevy_math::Vec2;
use bevy_time::{Real, Time};
use mw_actors_bevy::held::HeldRules;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_game_core::player::PlayerAvatar;
use sf_anim_bevy::{AnimSystems, Animator};
use sf_character::{Hand, Readiness};
use sf_character_bevy::{CharacterBody, CharacterSystems, HeldProps, StageCopySystems, StageDouble, StageReadiness};
use sf_records::{RecordDb, RecordId};
use sf_stage_bevy::StageView;
use sf_ui_inventory::{GraphValue, STAGE_IDLE, STAGE_IDLE_PACE};
use sf_ui_screens::InventoryScreen;

use crate::inventory::ItemRecords;

pub(crate) fn add(app: &mut App) {
    app.init_resource::<StageIdleSettings>()
        .init_resource::<StageIdles>()
        .add_systems(Update, (read_rows, pick_row).chain().after(crate::wear_camera::stage_the_body).after(CharacterSystems))
        .add_systems(PostUpdate, play.after(StageCopySystems).before(AnimSystems::Lod));
}

/// The tunables of the idle (`ui.inventory.stage_idle.*`).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct StageIdleSettings {
    pub on: bool,
    pub pace: f32,
}

impl Default for StageIdleSettings {
    fn default() -> Self {
        Self { on: STAGE_IDLE.default_value(), pace: STAGE_IDLE_PACE.default_value() }
    }
}

type Values = Vec<(String, f32)>;

/// What the graph would be told of the held things if the body stood in the world as it does on the stage.
type Stands = Option<[(&'static str, f32); 2]>;

fn stands(rules: Option<&HeldRules>, readiness: Readiness, held: Option<&HeldProps>) -> Stands {
    rules.map(|r| r.graph_params(readiness, held))
}

/// A parameter as the stage has it: the held things' from [`Stands`], the others from the body in the world.
fn now(world: &Animator, stands: &Stands, param: &str) -> Option<Vec2> {
    let id = world.param(param)?;
    let held = stands.iter().flatten().find(|(p, _)| *p == param);
    Some(held.map_or_else(|| Vec2::from_array(world.instance.params.get(id)), |(_, v)| Vec2::new(*v, 0.0)))
}

/// An `inv.stage_idle` row, its names turned into numbers.
#[derive(Clone, Debug, PartialEq)]
struct Row {
    id: RecordId,
    when: Values,
    follow: Vec<String>,
    set: Values,
    gestures: Vec<(Values, String)>,
    every_s: (f32, f32),
}

impl Row {
    /// Why it can not play on this graph, if so.
    fn missing(&self, a: &Animator) -> Option<&str> {
        let values = self.when.iter().chain(&self.set).chain(self.gestures.iter().flat_map(|(set, _)| set)).map(|(p, _)| p);
        values.chain(&self.follow).chain(self.gestures.iter().map(|(_, fire)| fire)).map(String::as_str).find(|p| a.param(p).is_none())
    }

    fn fits(&self, a: &Animator, stands: &Stands) -> bool {
        self.missing(a).is_none() && self.when.iter().all(|(p, v)| now(a, stands, p).is_some_and(|now| (now.x - v).abs() < 0.01)) // tunables: const (equality of a parameter's number)
    }
}

/// The rows as read, and the one that plays.
#[derive(Resource, Debug, Default)]
pub struct StageIdles {
    rows: Vec<Row>,
    playing: Option<RecordId>,
}

impl StageIdles {
    /// The `inv.stage_idle` row that plays now.
    #[must_use]
    pub fn playing(&self) -> Option<&RecordId> {
        self.playing.as_ref()
    }
}

/// The rows of `db` in order, and what is wrong with those left out.
fn rows(db: &RecordDb) -> (Vec<Row>, Vec<String>) {
    let names = mw_graphs::names::sent();
    let numbers = |values: &BTreeMap<String, GraphValue>| values.iter().map(|(p, v)| Ok((p.clone(), v.number(p, &names)?))).collect::<Result<Values, String>>();
    let (mut good, mut bad) = (Vec::new(), Vec::new());
    for (id, def) in sf_ui_inventory::stage_idles(db) {
        let read = || {
            let waits = def.every_s.0 > 0.0 && def.every_s.1 >= def.every_s.0;
            if !waits && !def.gestures.is_empty() {
                return Err(format!("gestures need a shortest and a longest wait, every_s is {:?}", def.every_s));
            }
            let gestures = def.gestures.iter().map(|g| Ok((numbers(&g.set)?, g.fire.clone()))).collect::<Result<_, String>>()?;
            Ok::<_, String>(Row { id: id.clone(), when: numbers(&def.when)?, follow: def.follow.clone(), set: numbers(&def.set)?, gestures, every_s: def.every_s })
        };
        match read() {
            Ok(row) => good.push(row),
            Err(e) => bad.push(format!("inv.stage_idle {id}: {e}; the row is left out")),
        }
    }
    (good, bad)
}

/// At the start of the game and after a saved record file.
fn read_rows(records: Option<Res<ItemRecords>>, live: Option<Res<LiveRecords>>, mut idles: ResMut<StageIdles>) {
    if !records.as_ref().is_some_and(DetectChanges::is_changed) && !live.as_ref().is_some_and(DetectChanges::is_changed) {
        return;
    }
    let Some(db) = live.as_deref().map(|l| &l.0).or_else(|| records.as_deref().map(|r| &r.0)).cloned() else { return };
    let (good, bad) = rows(&db);
    for why in bad {
        warn!("{why}");
    }
    idles.rows = good;
}

/// While the player stands on a stage its weapon is out there, and with empty hands it is at ease. While a row fits, there is a
/// double; otherwise the stage shows the body in the world.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity, clippy::too_many_arguments)] // system parameters
fn pick_row(
    mut commands: Commands,
    settings: Res<StageIdleSettings>,
    mut idles: ResMut<StageIdles>,
    views: Query<&StageView>,
    avatars: Query<(Entity, &CharacterBody, Has<StageDouble>, Option<&HeldProps>, Option<&StageReadiness>), With<PlayerAvatar>>,
    rules: Option<Res<HeldRules>>,
    animators: Query<&Animator>,
    mut told: Local<HashSet<String>>,
) {
    for (avatar, dressed, doubled, held, shown) in &avatars {
        let Ok(animator) = animators.get(dressed.body) else { continue };
        let on_stage = views.iter().any(|v| v.subject == avatar);
        let armed = held.is_some_and(|h| h.props.iter().any(|p| p.item.hand == Hand::Main));
        let readiness = if armed { Readiness::Drawn } else { Readiness::Sheathed };
        match (on_stage, shown) {
            (true, shown) if shown != Some(&StageReadiness(readiness)) => {
                commands.entity(avatar).try_insert(StageReadiness(readiness));
            }
            (false, Some(_)) => {
                commands.entity(avatar).try_remove::<StageReadiness>();
            }
            _ => {}
        }
        let staged = settings.on && on_stage;
        let stands = stands(rules.as_deref(), readiness, held);
        let row = idles.rows.iter().find(|r| staged && r.fits(animator, &stands)).map(|r| r.id.clone());
        if staged && row.is_none() {
            let lacks = idles.rows.iter().find_map(|r| r.missing(animator).map(|p| format!("its graph has no {p:?} ({})", r.id)));
            let why = lacks.unwrap_or_else(|| "no inv.stage_idle row fits".to_owned());
            if told.insert(why.clone()) {
                info!("stage idle: the body stands still: {why}");
            }
        }
        match (row.is_some(), doubled) {
            (true, false) => {
                commands.entity(avatar).try_insert(StageDouble::default());
            }
            (false, true) => {
                commands.entity(avatar).try_remove::<StageDouble>();
            }
            _ => {}
        }
        if idles.playing != row {
            idles.playing = row;
        }
    }
}

/// When the next gesture comes, for one double and row.
#[derive(Default)]
struct Clock {
    of: Option<(Entity, RecordId)>,
    left_s: f32,
    last: Option<usize>,
    drawn: u64,
}

impl Clock {
    /// The next number of a fixed sequence (`SplitMix64`), 0 to 1.
    #[allow(clippy::cast_precision_loss)]
    fn draw(&mut self) -> f32 {
        self.drawn = self.drawn.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.drawn ^ (self.drawn >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 40) as f32 / (1_u32 << 24) as f32
    }

    fn wait(&mut self, every_s: (f32, f32)) -> f32 {
        every_s.0 + (every_s.1 - every_s.0) * self.draw()
    }

    /// One of `n`, not the last one.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
    fn pick(&mut self, n: usize) -> usize {
        let others = if self.last.is_some_and(|l| l < n) && n > 1 { n - 1 } else { n };
        let i = ((self.draw() * others as f32) as usize).min(others - 1);
        let i = if others < n && self.last.is_some_and(|l| i >= l) { i + 1 } else { i };
        self.last = Some(i);
        i
    }
}

/// The double stands as its row says: it holds what the body holds, at the stage's readiness, and makes a gesture now and then, but none while the
/// camera is close on one slot.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn play(
    settings: Res<StageIdleSettings>,
    idles: Res<StageIdles>,
    time: Res<Time<Real>>,
    avatars: Query<(&CharacterBody, &StageDouble, &StageReadiness, Option<&HeldProps>), With<PlayerAvatar>>,
    rules: Option<Res<HeldRules>>,
    screens: Query<&InventoryScreen>,
    mut animators: Query<&mut Animator>,
    mut clock: Local<Clock>,
) {
    let Some(row) = idles.playing.as_ref().and_then(|id| idles.rows.iter().find(|r| r.id == *id)) else { return };
    for (dressed, double, readiness, held) in &avatars {
        let Some(body) = double.body() else { continue };
        let Ok([world, mut animator]) = animators.get_many_mut([dressed.body, body]) else { continue };
        let stands = stands(rules.as_deref(), readiness.0, held);
        for param in &row.follow {
            if let (Some(now), Some(to)) = (now(&world, &stands, param), animator.param(param)) {
                animator.instance.params.set_vec2(to, now);
            }
        }
        let of = Some((body, row.id.clone()));
        if clock.of != of {
            clock.of = of;
            clock.left_s = clock.wait(row.every_s);
            set(&mut animator, &row.set);
        }
        if row.gestures.is_empty() || screens.iter().any(InventoryScreen::wear_aimed) {
            continue;
        }
        clock.left_s -= time.delta_secs() / settings.pace.max(f32::EPSILON);
        if clock.left_s <= 0.0 {
            clock.left_s = clock.wait(row.every_s);
            let (values, fire) = &row.gestures[clock.pick(row.gestures.len())];
            set(&mut animator, values);
            animator.fire(fire);
        }
    }
}

fn set(animator: &mut Animator, values: &Values) {
    for (param, v) in values {
        if let Some(id) = animator.param(param) {
            animator.instance.params.set_vec2(id, Vec2::new(*v, 0.0));
        }
    }
}

#[cfg(test)]
#[path = "stage_idle_tests.rs"]
mod tests;
