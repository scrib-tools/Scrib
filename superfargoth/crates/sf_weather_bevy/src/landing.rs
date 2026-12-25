//! Splashes, drips, mist (particles.md "Rain on the ground"): what falls plays the effects its kind names
//! ([`PrecipKind::effects`](sf_weather::PrecipKind)) around the eye, as much as it falls. Presentation only: it asks
//! (`sf_fx::FxRequest`) and nothing reads it back. Where things land the effect's own shape knows (`Shape::Landing`).
//!
//! An effect runs once, however many kinds name it, so nothing dips while one weather gives way to another. A steady rain asks for
//! nothing. Whoever draws the effects drops them all when the eye or its world is another, when they are switched off, and may when
//! the records are read again: then all are asked for anew.

use std::hash::{DefaultHasher, Hash, Hasher};

use bevy_camera::Camera;
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use sf_fx::{FX_ENABLED, FxKey, FxPlace, FxRequest, PlayFx};
use sf_precip_bevy::Precip;
use sf_records::RecordId;
use sf_tunables::Def;
use sf_tunables_bevy::Tunables;
use sf_view_bevy::GameView;
use sf_weather::{PrecipFrame, WeatherBook};

use crate::{CUE_STEP, CurrentWeather, PRECIP_LANDING, WeatherRecords};

/// What was asked for: for whom, and how much of each effect was told last.
#[derive(Default)]
pub(crate) struct Asked {
    /// The eye and its topmost parent (its world).
    around: Option<(Entity, Entity)>,
    effects: Vec<(RecordId, f32)>,
}

/// The effect's key: one of a kind among all callers.
fn key(effect: &RecordId) -> FxKey {
    let mut hash = DefaultHasher::new();
    ("weather.precip.landing", effect.as_str()).hash(&mut hash);
    FxKey(hash.finish())
}

/// How much of each effect falls: 0 at `from`, 1 at `full`. Kinds that name the same one add up, `from` and `full` their mean by
/// intensity.
pub(crate) fn amounts(book: &WeatherBook, falling: &[PrecipFrame]) -> Vec<(RecordId, f32)> {
    // (effect, intensity, intensity x from, intensity x full)
    let mut sums: Vec<(&RecordId, f32, f32, f32)> = Vec::new();
    for fall in falling.iter().filter(|f| f.intensity > 0.0) {
        for (effect, from, full) in &book.precip_kind(fall.kind).effects {
            let i = fall.intensity;
            match sums.iter_mut().find(|s| s.0 == effect) {
                Some(s) => (s.1, s.2, s.3) = (s.1 + i, s.2 + i * from, s.3 + i * full),
                None => sums.push((effect, i, i * from, i * full)),
            }
        }
    }
    sums.into_iter()
        .map(|(effect, i, from, full)| {
            let (from, full) = (from / i, full / i);
            // `full` at or below `from`: all of it as soon as it starts.
            let amount = if full > from { ((i - from) / (full - from)).clamp(0.0, 1.0) } else { f32::from(i > from) };
            (effect.clone(), amount)
        })
        .collect()
}

/// Asks for what falls now. After [`sf_precip_bevy::PrecipSystems`]: before it, `Precip::enabled` may still say yes under water.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn play(
    current: Res<CurrentWeather>,
    records: Res<WeatherRecords>,
    precip: Option<Res<Precip>>,
    tunables: Option<Res<Tunables>>,
    eyes: Query<(Entity, &Camera), GameView>,
    parents: Query<&ChildOf>,
    mut asked: Local<Asked>,
    mut requests: MessageWriter<FxRequest>,
) {
    let on = |def: &'static Def<bool>| tunables.as_ref().is_some_and(|t| t.id_of(def).is_ok_and(|id| t.read(id)));
    let falls = current.valid && !current.frame.precip.is_empty() && precip.is_some_and(|p| p.enabled);
    // An active camera before others, as who draws the effects picks it.
    let eye = eyes.iter().max_by_key(|(_, camera)| camera.is_active).map(|(eye, _)| eye);
    let around = eye.filter(|_| falls && on(&PRECIP_LANDING) && on(&FX_ENABLED)).map(|eye| (eye, parents.root_ancestor(eye)));
    let falling = if around.is_some() { amounts(&records.0, &current.frame.precip) } else { Vec::new() };
    let again = records.is_changed() || asked.around != around;
    asked.around = around;

    asked.effects.retain(|(effect, _)| {
        let goes_on = falling.iter().any(|(e, amount)| e == effect && *amount > 0.0);
        if !goes_on {
            requests.write(FxRequest::Stop(key(effect)));
        }
        goes_on
    });
    let Some((eye, _)) = around else { return };
    for (effect, amount) in falling {
        let running = asked.effects.iter_mut().find(|(e, _)| *e == effect);
        let told = running.as_ref().map_or(0.0, |r| r.1);
        if (amount - told).abs() < CUE_STEP && !(again && running.is_some()) {
            continue;
        }
        if again || running.is_none() {
            let at = FxPlace::Follow { entity: eye, offset: Vec3::ZERO };
            requests.write(PlayFx { key: Some(key(&effect)), ..PlayFx::new(effect.clone(), at) }.into());
        }
        requests.write(FxRequest::Amount(key(&effect), amount));
        match running {
            Some(running) => running.1 = amount,
            None => asked.effects.push((effect, amount)),
        }
    }
}
