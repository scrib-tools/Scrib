//! Weather somebody asks for ([`WeatherRequest`]): a quest's storm that comes over a place, stays for some hours and goes again.
//! Whoever asks (a rule's effect, a level's button, the console's `weather.park` and `weather.let_go`) sends the message; the
//! patch is kept in the weather's state, so a save has it. It is seen only while weather travels ([`crate::MOVING`]).

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_math::DVec2;
use sf_console_bevy::ConsoleAppExt;
use sf_console_bevy::sf_console::{Args, ArgKind, CommandSpec, Param};
use sf_records::RecordId;
use sf_sky_bevy::GameClock;
use sf_weather::{ParkedPatch, WeatherBook};

use crate::{WeatherRecords, WorldWeather, WorldWeatherMap};

/// What the console parks when only a kind is named.
const HOURS: f64 = 4.0; // tunables: const (a developer's command, given as an argument)
const RADIUS_M: f64 = 1200.0; // tunables: const (a developer's command, given as an argument)
const GROW_HOURS: f32 = 0.5; // tunables: const (a developer's command)

/// Asks for weather at a place, from the game clock's now.
#[derive(Message, Clone, Debug, PartialEq)]
pub enum WeatherRequest {
    /// One patch of `kind` (a `weather.patch` record) comes over `at` (world X, Z, meters; `None`: over the camera) within
    /// `grow_hours`, and is gone after `hours`.
    Park { kind: RecordId, at: Option<DVec2>, radius_m: f32, hours: f64, grow_hours: f32 },
    /// Every parked patch of `kind` goes.
    LetGo { kind: RecordId },
}

impl WeatherRequest {
    pub fn kind(&self) -> &RecordId {
        match self {
            Self::Park { kind, .. } | Self::LetGo { kind } => kind,
        }
    }

    /// Why the records cannot do it.
    fn refused(&self, book: &WeatherBook) -> Option<String> {
        let kinds = &book.moving_records().patches;
        if kinds.iter().any(|(id, _)| id == self.kind()) {
            return None;
        }
        let known: Vec<_> = kinds.iter().map(|(id, _)| id.as_str()).collect();
        Some(format!("no weather patch `{}` (there are: {})", self.kind(), known.join(", ")))
    }
}

pub(crate) fn carry_out(
    mut asked: MessageReader<WeatherRequest>,
    clock: Res<GameClock>,
    records: Res<WeatherRecords>,
    map: Option<Res<WorldWeatherMap>>,
    mut world: ResMut<WorldWeather>,
) {
    let now = clock.now.hours();
    for request in asked.read() {
        if let Some(why) = request.refused(&records.0) {
            bevy_log::warn!("weather: {why}");
            continue;
        }
        match request {
            WeatherRequest::Park { kind, at, radius_m, hours, grow_hours } => {
                let Some(at) = at.or_else(|| map.as_ref()?.camera) else {
                    bevy_log::warn!("weather: `{kind}` was asked for where nobody is");
                    continue;
                };
                world.0.park(ParkedPatch { kind: kind.clone(), at: at.to_array(), radius_m: *radius_m, start: now, until: now + hours, grow_hours: *grow_hours });
            }
            WeatherRequest::LetGo { kind } => world.0.unpark(kind, now),
        }
    }
}

pub(crate) fn register_console(app: &mut App) {
    app.add_console_command(
        CommandSpec::new("weather.park")
            .help("Puts a travelling weather over the camera (host): `weather.park <patch record> [hours] [radius_m]`; seen while weather.moving is on")
            .param(Param::new("kind", ArgKind::Str))
            .param(Param::new("hours", ArgKind::float()).optional())
            .param(Param::new("radius_m", ArgKind::float()).optional()),
        |inv| {
            #[expect(clippy::cast_possible_truncation, reason = "a radius in meters")]
            let radius_m = inv.args.float("radius_m").unwrap_or(RADIUS_M) as f32;
            let hours = inv.args.float("hours").unwrap_or(HOURS);
            let request = WeatherRequest::Park { kind: kind(inv.args)?, at: None, radius_m, hours, grow_hours: GROW_HOURS };
            send(inv.ctx, request)?;
            let seen = if inv.ctx.resource::<WeatherRecords>().0.is_moving() { "" } else { " (not seen: weather.moving is off)" };
            inv.log.info(&format!("weather: it comes and stays {hours} h{seen}"));
            Ok(())
        },
    );
    app.add_console_command(
        CommandSpec::new("weather.let_go").help("Lets the weather `weather.park` or a quest put somewhere go: `weather.let_go <patch record>`").param(Param::new("kind", ArgKind::Str)),
        |inv| {
            send(inv.ctx, WeatherRequest::LetGo { kind: kind(inv.args)? })?;
            inv.log.info("weather: it goes");
            Ok(())
        },
    );
}

fn kind(args: &Args) -> Result<RecordId, String> {
    args.str("kind").map(RecordId::new).ok_or_else(|| "which weather patch?".to_owned())
}

fn send(world: &mut World, request: WeatherRequest) -> Result<(), String> {
    if let Some(why) = request.refused(&world.resource::<WeatherRecords>().0) {
        return Err(why);
    }
    world.write_message(request);
    Ok(())
}
