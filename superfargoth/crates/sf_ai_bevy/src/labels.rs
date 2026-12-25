//! AI debug labels (slice AIL-1, `docs/specs/ai-debug.md`): over every NPC near the camera, one
//! line saying what it is doing and where ("doing what -> where") and one saying why (the source
//! of the directive it serves, its origin, its limit), coloured by simulation tier; the selected
//! NPC keeps the full plan overlay ([`crate::gizmos`]).
//!
//! **Canonical technique:** UE's Gameplay Debugger (a short label over each pawn, the full view on
//! the one selected by pointing + a key; distance culls). This module is the Bevy-free part every
//! build has: the text ([`label_lines`], plain strings, tested exactly), who gets a label
//! ([`labelled`]: range and nearest-N, the selected one always), picking by screen point
//! ([`pick_actor`]), the game's naming hook ([`LabelNames`], [`AiLabelNames`]), the `ai.labels`
//! console variable and the `ai.labels.*` tunables ([`AiLabelSettings`]). Drawing (stroke gizmo
//! text at a constant pixel height, the path line) is feature `debug`
//! ([`crate::labels_draw`]); headless apps have no gizmo plugin, so nothing is drawn there.
//!
//! The framework never names a game's places or records: [`DefaultLabelNames`] prints worldspace
//! ids, metres, record ids and hex; a game installs its own [`LabelNames`].

use std::fmt::Write as _;

use bevy_app::App;
use bevy_ecs::prelude::*;
use glam::Vec2;
use sf_ai::free_time::{is_round, is_shelter};
use sf_ai::{Directive, DirectiveKind, DirectiveSource, DirectiveStack, Limit, Tier};
use sf_console_bevy::ConsoleAppExt;
use sf_console_bevy::sf_console::{VarId, VarSpec};
use sf_ids::ActorKey;
use sf_records::RecordId;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_world::{Location, PlacementId};

use crate::{AiDirectives, snake_name};

/// Minutes in a day of `sf_rpg::GameTime` (its `minute` is the minute of the day).
// tunables: const (format: GameTime's fixed day of 1,440 minutes)
const MINUTES_PER_DAY: u16 = 1440;
/// The vertical size the `*_px` tunables are given at (the UI's 1080p reference).
// tunables: const (format: the reference viewport height pixel sizes are declared at)
pub const REFERENCE_HEIGHT_PX: f32 = 1080.0;

/// `ai.labels.range_m`: [`AiLabelSettings::range_m`].
pub const LABELS_RANGE_M: Def<f32> = def!(float "ai.labels.range_m" = 40.0)
    .range(5.0, 200.0)
    .unit(Unit::Meters)
    .help("AI debug labels are drawn over NPCs within this distance of the camera")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ai.labels.max`: [`AiLabelSettings::max`].
pub const LABELS_MAX: Def<u32> = def!(count "ai.labels.max" = 16)
    .range(1, 128)
    .unit(Unit::Count)
    .help("At most this many AI debug labels, nearest NPCs first (the selected NPC always has one)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ai.labels.text_px`: [`AiLabelSettings::text_px`].
pub const LABELS_TEXT_PX: Def<f32> = def!(float "ai.labels.text_px" = 14.0)
    .range(8.0, 48.0)
    .unit(Unit::Pixels)
    .help("AI debug label text height on screen, pixels at 1080p (scaled with the viewport)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ai.labels.pick_px`: [`AiLabelSettings::pick_px`].
pub const LABELS_PICK_PX: Def<f32> = def!(float "ai.labels.pick_px" = 64.0)
    .range(8.0, 400.0)
    .unit(Unit::Pixels)
    .help("Picking an NPC takes the labelled head nearest the point within this radius, pixels at 1080p")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// This module's tunables (the game catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&LABELS_RANGE_M, &LABELS_MAX, &LABELS_TEXT_PX, &LABELS_PICK_PX];

/// Live label settings, rebuilt from the `ai.labels.*` [`TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct AiLabelSettings {
    pub range_m: f32,
    pub max: usize,
    pub text_px: f32,
    pub pick_px: f32,
}

impl Default for AiLabelSettings {
    fn default() -> Self {
        Self {
            range_m: LABELS_RANGE_M.default_value(),
            max: count(LABELS_MAX.default_value()),
            text_px: LABELS_TEXT_PX.default_value(),
            pick_px: LABELS_PICK_PX.default_value(),
        }
    }
}

fn count(v: u32) -> usize {
    usize::try_from(v).unwrap_or(usize::MAX)
}

/// The `ai.labels` console variable's id (off by default; the AI lab turns it on).
#[derive(Resource, Clone, Copy, Debug)]
pub struct AiLabelVar(pub VarId);

/// The game's naming hook: what a place, an origin record and a placement are called in a label.
/// Gets the world read-only, so a game can look at its indices (the nearest seat, a cell's name).
pub trait LabelNames: Send + Sync {
    /// A directive's place.
    fn place(&self, world: &World, at: &Location) -> String;
    /// A directive's origin record (a schedule, a script, a quest).
    fn origin(&self, world: &World, id: &RecordId) -> String;
    /// A placement a directive uses.
    fn object(&self, world: &World, id: PlacementId) -> String;
    /// What the body does right now when that says more than the directive (a claimed slot:
    /// "sitting on seat"); replaces line 1 of a `UseNear` label. `None`: the directive's line.
    fn activity(&self, _world: &World, _entity: Entity) -> Option<String> {
        None
    }
}

/// No game hook: worldspace id + rounded metres, the record id, the placement in hex.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultLabelNames;

impl LabelNames for DefaultLabelNames {
    fn place(&self, _world: &World, at: &Location) -> String {
        let p = at.pos.to_f64();
        format!("{} {:.0},{:.0}", at.worldspace, p.x, p.z)
    }
    fn origin(&self, _world: &World, id: &RecordId) -> String {
        id.as_str().to_owned()
    }
    fn object(&self, _world: &World, id: PlacementId) -> String {
        short_hex(id.0)
    }
}

/// The installed [`LabelNames`] ([`DefaultLabelNames`] until a game inserts its own).
#[derive(Resource)]
pub struct AiLabelNames(pub Box<dyn LabelNames>);

impl Default for AiLabelNames {
    fn default() -> Self {
        Self(Box::new(DefaultLabelNames))
    }
}

/// The low 32 bits as 8 hex digits: enough to tell actors and placements apart on screen.
#[must_use]
pub fn short_hex(v: u128) -> String {
    #[allow(clippy::cast_possible_truncation)] // the low 32 bits, on purpose
    let low = v as u32;
    format!("{low:08x}")
}

/// Every character the stroke font can't draw (outside ASCII 32-126) as `?`, so a dropped one
/// shows (the font leaves a blank advance).
#[must_use]
pub fn ascii(text: &str) -> String {
    text.chars().map(|c| if (' '..='~').contains(&c) { c } else { '?' }).collect()
}

/// `HH:MM` of a game minute-of-day.
fn clock_text(out: &mut String, minute: u16) {
    let m = minute % MINUTES_PER_DAY;
    let _ = write!(out, "{:02}:{:02}", m / 60, m % 60);
}

/// Line 1 for a kind ("doing what -> where").
fn kind_line(kind: &DirectiveKind, names: &dyn LabelNames, world: &World) -> String {
    let place = |at: &Location| names.place(world, at);
    // Exhaustive: a kind `sf_ai` appends fails to compile until it has a line.
    match kind {
        DirectiveKind::GoTo(to) => format!("go to {}", place(to)),
        DirectiveKind::StayNear { home, .. } => format!("stay near {}", place(home)),
        DirectiveKind::UseNear { place: at, want, .. } => {
            let tags = if want.all.is_empty() { "any".to_owned() } else { want.all.join(" ") };
            format!("use {tags} at {}", place(at))
        }
        DirectiveKind::Use(id) => format!("use {}", names.object(world, *id)),
        DirectiveKind::Follow(a) => format!("follow {}", short_hex(a.0)),
        DirectiveKind::Fight(a) => format!("fight {}", short_hex(a.0)),
        DirectiveKind::Escort { who, to } => format!("escort {} to {}", short_hex(who.0), place(to)),
        DirectiveKind::Custom(id) => format!("custom {}", id.as_str()),
        DirectiveKind::Investigate(at) => format!("investigate {}", place(at)),
        DirectiveKind::Do(d) => match &d.doing {
            Some(x) => format!("{} at {}", x.activity.as_str(), x.area.as_str()),
            None => format!("{} near {}", d.occasion, place(&d.place)),
        },
    }
}

/// Line 2 ("why"): the source, its origin or the framework's ambient word, its limit.
fn why_line(d: &Directive, names: &dyn LabelNames, world: &World) -> String {
    let mut out = snake_name(&d.spec.source);
    if d.spec.source == DirectiveSource::Ambient {
        // Ambient directives carry no origin: the framework names its own picks.
        if is_shelter(d) {
            out.push_str(": shelter");
        } else if is_round(d) {
            out.push_str(": lamp round");
        }
    } else if d.spec.source != DirectiveSource::Record
        && let Some(origin) = &d.spec.origin
    {
        // A record directive's origin is the actor's own record: it says nothing more.
        out.push_str(": ");
        out.push_str(&names.origin(world, origin));
    }
    match d.spec.limit {
        Some(Limit::Until(t)) => {
            out.push_str(" until ");
            clock_text(&mut out, t.minute);
        }
        Some(Limit::For { minutes }) => {
            let _ = write!(out, " for {} min", minutes.saturating_sub(d.served));
        }
        None => {}
    }
    out
}

/// The two label lines of an actor: from the directive its stack serves
/// ([`DirectiveStack::serving`]). `activity` ([`LabelNames::activity`]) replaces line 1 of a
/// `UseNear` once the body holds a slot. No stack or an empty one: `idle` / `no directive`; a
/// stack whose directives wait while another drive has the actor: `busy` / `<top source> waits`.
/// ASCII only ([`ascii`]).
#[must_use]
pub fn label_lines(stack: Option<&DirectiveStack>, names: &dyn LabelNames, world: &World, activity: Option<&str>) -> [String; 2] {
    let Some(stack) = stack.filter(|s| !s.is_empty()) else {
        return ["idle".into(), "no directive".into()];
    };
    let Some(d) = stack.serving() else {
        let top = stack.top().map_or_else(String::new, |d| snake_name(&d.spec.source));
        return ["busy".into(), ascii(&format!("{top} waits"))];
    };
    let line1 = match (&d.spec.kind, activity) {
        (DirectiveKind::UseNear { .. }, Some(doing)) => doing.to_owned(),
        (kind, _) => kind_line(kind, names, world),
    };
    [ascii(&line1), ascii(&why_line(d, names, world))]
}

/// Where line 1 goes, for the path line: `GoTo`'s target, `StayNear`'s home, `UseNear`'s and `Do`'s place,
/// `Escort`'s destination, what `Investigate` looks into; `None` for kinds with no place (`Use`, `Follow`, `Fight`, `Custom`).
#[must_use]
pub fn destination(kind: &DirectiveKind) -> Option<&Location> {
    match kind {
        DirectiveKind::GoTo(to) | DirectiveKind::Escort { to, .. } | DirectiveKind::Investigate(to) => Some(to),
        DirectiveKind::StayNear { home: at, .. } | DirectiveKind::UseNear { place: at, .. } => Some(at),
        DirectiveKind::Do(d) => Some(&d.place),
        DirectiveKind::Use(_) | DirectiveKind::Follow(_) | DirectiveKind::Fight(_) | DirectiveKind::Custom(_) => None,
    }
}

/// An actor's label: [`label_lines`] for `entity` through the installed [`AiLabelNames`] (or the
/// default), reading [`AiDirectives`].
#[must_use]
pub fn actor_label(world: &World, entity: Entity, actor: ActorKey) -> [String; 2] {
    let names: &dyn LabelNames = world.get_resource::<AiLabelNames>().map_or(&DefaultLabelNames, |n| n.0.as_ref());
    let stack = world.get_resource::<AiDirectives>().and_then(|d| d.get(actor));
    let activity = names.activity(world, entity);
    label_lines(stack, names, world, activity.as_deref())
}

/// The label's colour class: the actor's tier (`None`: not in the simulated set, drawn as
/// logical), or `Selected`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelShade {
    Selected,
    Tier(Tier),
}

/// Who gets a label: `actors` (key, distance to the camera in metres) within `range_m`, nearest
/// first (ties by key), at most `max`; the `selected` actor always, last when it is past the cut.
#[must_use]
pub fn labelled(actors: impl IntoIterator<Item = (ActorKey, f32)>, selected: Option<ActorKey>, settings: &AiLabelSettings) -> Vec<ActorKey> {
    let mut all: Vec<(ActorKey, f32)> = actors.into_iter().filter(|(_, d)| d.is_finite()).collect();
    all.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    let mut out: Vec<ActorKey> = all.iter().filter(|(_, d)| *d <= settings.range_m).take(settings.max).map(|(k, _)| *k).collect();
    if let Some(s) = selected
        && !out.contains(&s)
        && all.iter().any(|(k, _)| *k == s)
    {
        out.push(s);
    }
    out
}

/// The actor whose head projects nearest `point` (viewport pixels) within `radius_px`; `heads`
/// are the labelled actors' projected heads (ties by key).
#[must_use]
pub fn pick_actor(point: Vec2, heads: impl IntoIterator<Item = (ActorKey, Vec2)>, radius_px: f32) -> Option<ActorKey> {
    heads
        .into_iter()
        .map(|(k, at)| (k, at.distance(point)))
        .filter(|(_, d)| *d <= radius_px)
        .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
        .map(|(k, _)| k)
}

/// A pixel size given at the 1080p reference, for a viewport `height_px` high.
#[must_use]
pub fn scaled_px(px_at_1080: f32, height_px: f32) -> f32 {
    px_at_1080 * height_px / REFERENCE_HEIGHT_PX
}

/// The world height that shows `px_at_1080` pixels (at the 1080p reference, scaled with the
/// viewport) at `distance_m` through a perspective camera of vertical `fov_rad`.
#[must_use]
pub fn world_height(px_at_1080: f32, distance_m: f32, fov_rad: f32) -> f32 {
    px_at_1080 * distance_m * 2.0 * (fov_rad * 0.5).tan() / REFERENCE_HEIGHT_PX
}

/// Registers the `ai.labels` console variable, [`AiLabelSettings`] bound to the `ai.labels.*`
/// tunables, and [`AiLabelNames`] (the default unless the game inserted one).
pub(crate) fn add(app: &mut App) {
    // tunables: not in the catalog (console switch of a debug overlay, for one session)
    let var = app.add_console_var(VarSpec::bool("ai.labels", false).help("Draw what every nearby NPC is doing, where and why"));
    app.insert_resource(AiLabelVar(var)).init_resource::<AiLabelSettings>().init_resource::<AiLabelNames>();
    let _range = app.add_tunable(&LABELS_RANGE_M).bind_resource(|s: &mut AiLabelSettings, v| s.range_m = v);
    let _max = app.add_tunable(&LABELS_MAX).bind_resource(|s: &mut AiLabelSettings, v| s.max = count(v));
    let _text = app.add_tunable(&LABELS_TEXT_PX).bind_resource(|s: &mut AiLabelSettings, v| s.text_px = v);
    let _pick = app.add_tunable(&LABELS_PICK_PX).bind_resource(|s: &mut AiLabelSettings, v| s.pick_px = v);
}
