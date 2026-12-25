//! Leaves from tree crowns (`docs/specs/fall-leaves.md`): each frame the nearest listed crowns ([`SheddingCrowns`]) ask for their
//! kind's effect, as much as the wind at the crown, the season and the rain shake loose ([`sf_fx::Shed`]). Presentation only.
//!
//! A steady wind asks for nothing: an amount is told when it changed by a step. Off, nothing is listed, sampled or asked. Whoever
//! draws the effects drops them when the eye or its world is another, and may when records are read again: then all are asked anew.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use bevy_camera::Camera;
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_transform::components::GlobalTransform;
use sf_calendar::CalendarView;
use sf_fx::{Crown, FX_AMOUNT, FX_ENABLED, FX_LEAVES, FX_LEAVES_AMOUNT, FX_LEAVES_MAX, FX_LEAVES_MAX_CROWNS, FX_LEAVES_REACH_M, FX_LEAVES_SEASONS, FxKey, FxPlace, FxRequest, PlayFx, ShedKind, SheddingCrowns, Sheds};
use sf_sky_bevy::GameClock;
use sf_tunables::Def;
use sf_tunables_bevy::Tunables;
use sf_view_bevy::GameView;
use sf_wind_bevy::{WindField, WindOrigin};

use crate::CurrentWeather;

/// An amount is told again when it changed by this share of what was told.
const STEP: f32 = 0.1; // tunables: const (exactness: how finely a gust is followed)
/// The eye goes this share of the reach before the crowns are listed anew.
const LIST_STEP: f32 = 0.1; // tunables: const (exactness: of the list's edge)

/// The season that counts in place of the calendar's; none: the calendar's. For a scene's panel.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct SeasonPin(pub Option<String>);

/// What was asked for: for whom, and how much of each crown was told last.
#[derive(Default)]
pub(crate) struct Asked {
    /// The eye and its topmost parent (its world).
    around: Option<(Entity, Entity)>,
    /// A crown moved or of another kind has another key.
    crowns: Vec<(FxKey, f32)>,
}

fn key(lister: &str, crown: &Crown) -> FxKey {
    let mut hash = DefaultHasher::new();
    let numbers = [crown.half, crown.ground.1].map(|v| v.to_array().map(f32::to_bits));
    ("leaves", lister, crown.key, crown.sheds.as_str(), crown.middle.to_bytes(), crown.ground.0.to_bytes(), numbers).hash(&mut hash);
    FxKey(hash.finish())
}

/// What the season is now; none while seasons do not count or the calendar has none.
fn season(pin: Option<&SeasonPin>, calendar: Option<&CalendarView>, clock: Option<&GameClock>) -> Option<String> {
    if let Some(pinned) = pin.and_then(|p| p.0.clone()) {
        return Some(pinned);
    }
    let (calendar, clock) = calendar.zip(clock)?;
    calendar.season_name(calendar.date(clock.now).season?).map(str::to_owned)
}

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::type_complexity)] // system parameters
pub(crate) fn shed(
    (tunables, sheds, wind, origin): (Option<Res<Tunables>>, Option<Res<Sheds>>, Option<Res<WindField>>, Option<Res<WindOrigin>>),
    (pin, calendar, clock, weather): (Option<Res<SeasonPin>>, Option<Res<CalendarView>>, Option<Res<GameClock>>, Res<CurrentWeather>),
    eyes: Query<(Entity, &Camera, &GlobalTransform), GameView>,
    parents: Query<&ChildOf>,
    mut crowns: ResMut<SheddingCrowns>,
    mut asked: Local<Asked>,
    mut requests: MessageWriter<FxRequest>,
) {
    let read = tunables.as_deref().filter(|t| [&FX_ENABLED, &FX_LEAVES].iter().all(|def| t.id_of(def).is_ok_and(|id| t.read(id))));
    // An active camera before others, as who draws the effects picks it.
    let eye = eyes.iter().max_by_key(|(_, camera, _)| camera.is_active);
    let (Some(tunables), Some(sheds), Some(wind), Some((eye, _, at))) = (read, sheds, wind, eye) else {
        for (key, _) in asked.crowns.drain(..) {
            requests.write(FxRequest::Stop(key));
        }
        if crowns.wanted.is_some() {
            crowns.wanted = None;
        }
        return;
    };
    // `fx.amount` is there only where somebody draws.
    let float = |def: &'static Def<f32>| tunables.id_of(def).map_or_else(|_| def.default_value(), |id| tunables.read(id));
    let count = |def: &'static Def<i64>| tunables.id_of(def).map_or_else(|_| def.default_value(), |id| tunables.read(id)).max(0);
    let around = Some((eye, parents.root_ancestor(eye)));
    let origin = origin.map(|o| o.0).unwrap_or_default();
    let reach = float(&FX_LEAVES_REACH_M);
    let place = origin.offset(at.translation());
    let listed = crowns.wanted.is_some_and(|(was, far)| (far - reach).abs() < f32::EPSILON && was.delta_f32(place).length() < LIST_STEP * reach);
    if !listed {
        crowns.wanted = Some((place, reach));
    }
    // Under another eye or in another world all are gone.
    if asked.around != around || sheds.is_changed() {
        for (key, _) in asked.crowns.drain(..) {
            requests.write(FxRequest::Stop(key));
        }
    }
    asked.around = around;

    let mut near: Vec<(f32, FxKey, &Crown, &Arc<ShedKind>)> = crowns
        .iter()
        .filter_map(|(lister, crown)| Some((place.delta_f32(crown.middle).length(), key(lister, crown), crown, sheds.get(&crown.sheds)?)))
        .filter(|(far, ..)| *far <= reach)
        .collect();
    near.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.0.cmp(&b.1.0)));
    near.truncate(usize::try_from(count(&FX_LEAVES_MAX_CROWNS)).unwrap_or(usize::MAX));

    let seasons = tunables.id_of(&FX_LEAVES_SEASONS).is_ok_and(|id| tunables.read(id));
    let season = if seasons && !near.is_empty() { season(pin.as_deref(), calendar.as_deref(), clock.as_deref()) } else { None };
    let rain: f32 = if weather.valid { weather.frame.precip.iter().map(|p| p.intensity).sum() } else { 0.0 };
    let amount = float(&FX_LEAVES_AMOUNT);
    let mut births: Vec<f32> = near
        .iter()
        .map(|(_, _, crown, kind)| {
            let above = crown.middle.delta_f32(crown.ground.0).dot(-crown.ground.1.normalize_or(Vec3::Y)).max(0.0);
            let blows = wind.sample(origin.delta_f32(crown.middle), above).length();
            let m2 = std::f32::consts::PI * crown.half.x * crown.half.z;
            amount * kind.shed.births_per_s(m2, blows, season.as_deref(), rain)
        })
        .collect();
    // As many as could live at once if it went on so.
    let live: f32 = float(&FX_AMOUNT) * births.iter().zip(&near).map(|(b, (.., kind))| b * kind.longest_s).sum::<f32>();
    #[allow(clippy::cast_precision_loss)] // thousands
    let most = count(&FX_LEAVES_MAX) as f32;
    if live > most {
        for b in &mut births {
            *b *= most / live;
        }
    }

    asked.crowns.retain(|(key, _)| {
        let goes_on = near.iter().zip(&births).any(|((_, k, ..), b)| k == key && *b > 0.0);
        if !goes_on {
            requests.write(FxRequest::Stop(*key));
        }
        goes_on
    });
    for ((_, key, crown, kind), births) in near.into_iter().zip(births) {
        if births <= 0.0 {
            continue;
        }
        let amount = births / kind.rate_per_s;
        let running = asked.crowns.iter_mut().find(|(k, _)| *k == key);
        if running.as_ref().is_some_and(|(_, told)| (amount - told).abs() < STEP * told) {
            continue;
        }
        if running.is_none() {
            let play = PlayFx::new(kind.shed.effect.clone(), FxPlace::World(crown.middle));
            requests.write(PlayFx { tint: kind.shed.tint.into(), spread: Some(crown.half), ground: Some(crown.ground), key: Some(key), ..play }.into());
        }
        requests.write(FxRequest::Amount(key, amount));
        match running {
            Some(running) => running.1 = amount,
            None => asked.crowns.push((key, amount)),
        }
    }
}
