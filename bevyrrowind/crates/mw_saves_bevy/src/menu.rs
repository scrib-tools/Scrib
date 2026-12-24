//! Saves, part 2 (ROADMAP 2.5): the framework's save/load screen (`sf_ui_screens::saveload`)
//! over the current world's save folder.
//!
//! - **Open**: [`OpenSaveLoad`] (the pause menu's Save and Load entries, the main menu's Load).
//!   The screen ("saveload", Menu layer, pauses) goes on top of the menu that opened it; its Back
//!   pops it off the screen stack, so that menu (pause or main) is the top again.
//! - **Listing**: one [`SaveEntryView`] per save of the world's folder (`newest_first`, meta-only
//!   reads; a backup beside its save is no row): id = file name, order = its place there, title = the place (`sf/meta` `location_label`),
//!   subtitle = in-game date (before it the character's name, when the list holds several characters), facts = character,
//!   in-game date, level, time played and the date saved, reason label for quick and auto saves, `damaged` when the meta read failed. A fresh run (no world yet) lists every
//!   world's saves in Load mode (ids `<world folder>/<file>`), as quickload
//!   takes the newest of any world. Listed again after a save or a delete.
//! - **Pictures** ([`crate::pictures`]): a row's thumbnail comes a little later; until then, and for a save without one, the
//!   screen keeps no room for one.
//! - **Damage** ([`crate::checks`]): a save damaged past its meta is marked a little later too.
//! - **Names**: `sf/meta` has no save-name field, so a save's title is its place; the generated
//!   name (`SaveLoadModel::new_name`, typed names wait for router text entry) is `OpenMW`'s default,
//!   "Day 24 - 16 Last Seed 7 p.m.", and shows in the subtitle of every save as its in-game date.
//! - **Choices**: New → a manual save in the slot folder; Overwrite → that file
//!   (`SaveTarget::Path`, keeps `.bak`); Load → that file (the load's reset closes the menus, the
//!   clock runs again, as quickload); Delete → the file and its older state in the `.bak`, not
//!   a `.bak` that is another save (`sf_save::delete`: the quicksave a manual save was written over), then the list again;
//!   Back → the menu under it. A chosen save is checked first (`VerifyRequest`, [`checked`]): one that does not load leaves
//!   everything as it is, and a damaged one offers the nearest good one instead. In the front end ([`DeferLoads`]: no world yet) Load is a
//!   [`LoadChosen`] instead: the app builds the world and loads there. A save while the `SaveGate` is closed (a load, a door fade) is not
//!   queued: a notice says so.
//! - **Place label**: [`SaveDisplay`] is kept current here: the player's cell as `OpenMW` names it
//!   (`mw_rpg_bevy::place::PlayerCell`: the interior or named exterior cell, else the region, else the
//!   default name), and the clock.
//!
//! Ported from `OpenMW` (GPL-3.0-or-later), `apps/openmw/mwgui/savegamedialog.cpp` at
//! 4e718b500ffee6657db90297d7b8a08a57d439bc: the default save name (`SaveGameDialog::onOpen`), the
//! info fields and their order (`onSlotSelected`: level, in-game date and hour with a.m./p.m.,
//! time played, file date `%Y.%m.%d`) and `formatTimeplayed`. A save's place is `mPlayerCellName` =
//! `World::getCellName` (`apps/openmw/mwstate/statemanagerimp.cpp` `saveGame`). The date is the content's calendar
//! (`sf_calendar::CalendarView`, from the `sf.calendar` record `main`: Morrowind's is `mw_mods`
//! `records/calendar.ron`, day 0 = 16 Last Seed); without one, the framework's default view.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::prelude::*;
use sf_calendar::CalendarView;
use sf_records::RecordDb;
use sf_save_bevy::sf_save::{ContainerError, SaveMeta, SaveReason, SlotDir, SlotEntry, delete, list_worlds, newest_first, parse_file_name, read_meta};
use sf_save_bevy::{LoadError, LoadRequest, LoadSource, PassedOver, VerifyDone, VerifyRequest, SaveConfig, SaveDisplay, SaveDone, SaveGate, SavePictures, SaveRequest, SaveSession, SaveStorage};
use sf_sky_bevy::{GameClock, GameInstant, SkyConfig};
use sf_ui::{FluentArgs, FluentValue, Localizer};
use sf_ui_bevy::{ScreenStackRes, UiLocalizer, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::{SaveEntryView, SaveLoadChoice, SaveLoadEvent, SaveLoadMode, SaveLoadModel, SaveLoadScreen, ScreenSystems};
use sf_world::WorldspaceId;
use sf_world_bevy::{ActiveWorldspace, FadeTransition};

use crate::checks::{self, Checks};
use crate::pictures::{self, SavePicture, Shots};
use mw_rpg_bevy::chargen::PlayerIdentity;
use mw_rpg_bevy::inventory::ItemRecords;
use mw_rpg_bevy::place::{PlayerCell, PlayerCellSystems};

/// The save/load screen's id.
pub const SAVELOAD: &str = "saveload";

/// Opens the save/load screen in this mode (the pause menu's Save and Load).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenSaveLoad(pub SaveLoadMode);

/// While present (the app's front end: no world to load into), a Load choice is written as a
/// [`LoadChosen`] for the app, which builds the world and loads it there (menus.md "Load from
/// the front end"), instead of a `LoadRequest` into the running game.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeferLoads;

/// A save chosen to load while [`DeferLoads`] holds.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct LoadChosen(pub PathBuf);

/// The open screen's save ids and their files.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct SaveList(pub BTreeMap<String, PathBuf>);

/// The chosen save being checked, and the one the screen offers instead (perhaps a `.bak`, no row of the list).
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
struct LoadCheck {
    asked: Option<PathBuf>,
    offered: Option<(String, PathBuf)>,
}

/// After `SfSavePlugin` and the UI registry (`dialogue::add`); the app and the headless tests.
pub fn add(app: &mut App) {
    app.add_message::<OpenSaveLoad>().add_message::<LoadChosen>().init_resource::<SaveList>().init_resource::<LoadCheck>().init_resource::<Shots>().init_resource::<Checks>().add_message::<VerifyRequest>().add_message::<VerifyDone>().add_message::<SaveLoadEvent>().add_message::<SaveDone>();
    mw_boot_bevy::ui_screens::add(app);
    app.add_systems(
        Update,
        (
            display.after(PlayerCellSystems).run_if(resource_exists::<UiRegistryRes>),
            (open, host, checked, relist, pictures::arrive, checks::arrive).chain().run_if(menu_waits),
        )
            .chain()
            .after(ScreenSystems::Input),
    );
    // The death screen's host rides with the menus (player-death.md).
    crate::death::add(app);
}

/// What the list's systems answer to, unread since they were last asked.
#[derive(SystemParam)]
struct MenuNews<'w, 's> {
    opens: MessageReader<'w, 's, OpenSaveLoad>,
    choices: MessageReader<'w, 's, SaveLoadEvent>,
    checked: MessageReader<'w, 's, VerifyDone>,
    saved: MessageReader<'w, 's, SaveDone>,
}

/// The list's systems have something to do: the screen is open, something is told to them, or a closed list's reads are
/// still under way. Every message they read is read here, always, so none left over wakes them later.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn menu_waits(registry: Option<Res<UiRegistryRes>>, mut news: MenuNews, screens: Query<(), With<SaveLoadScreen>>, shots: Res<Shots>, checks: Res<Checks>) -> bool {
    if registry.is_none() {
        return false;
    }
    let told = [news.opens.read().count(), news.choices.read().count(), news.checked.read().count(), news.saved.read().count()];
    told != [0; 4] || !screens.is_empty() || shots.pending() || checks.pending()
}

/// What the listing reads.
#[derive(SystemParam)]
pub(crate) struct Folder<'w> {
    pub(crate) storage: Res<'w, SaveStorage>,
    pub(crate) config: Res<'w, SaveConfig>,
    pictures: Option<Res<'w, SavePictures>>,
    session: Res<'w, SaveSession>,
    display: Res<'w, SaveDisplay>,
    localizer: Option<Res<'w, UiLocalizer>>,
    calendar: Option<Res<'w, CalendarView>>,
    defer: Option<Res<'w, DeferLoads>>,
}

impl Folder<'_> {
    fn strings(&self) -> Option<&Localizer> {
        self.localizer.as_deref().map(|l| &l.0)
    }

    fn calendar(&self) -> &CalendarView {
        self.calendar.as_deref().unwrap_or_else(|| default_calendar())
    }

    /// The list shows pictures (`save.thumbnail.on`).
    pub(crate) fn with_pictures(&self) -> bool {
        self.pictures.as_ref().is_some_and(|p| p.on)
    }

    /// The screen's model with the pictures and the damage known so far, and its ids' files; the rest is on its way.
    fn list(&self, mode: SaveLoadMode, (shots, checks): (&mut Shots, &mut Checks)) -> (SaveLoadModel, SaveList) {
        let fs = &*self.storage.0;
        let l = self.strings();
        let cal = self.calendar();
        let mut files = BTreeMap::new();
        let mut wanted = BTreeMap::new();
        let mut entries = Vec::new();
        let mut names = Vec::new();
        // The front end lists every playthrough, also after leaving one: its own saves may all be damaged.
        let front = self.session.world_id == 0 || self.defer.is_some();
        let dirs = match (front, mode) {
            (false, _) => vec![SlotDir::world(&self.config.root, self.config.mode, self.session.world_id)],
            (true, SaveLoadMode::Load) => list_worlds(fs, &self.config.root, self.config.mode).into_iter().map(|(_, dir)| dir).collect(),
            (true, SaveLoadMode::Save) => Vec::new(),
        };
        // Oldest first: the place is the order.
        for (order, e) in (0..).zip(newest_first(fs, dirs).into_iter().rev()) {
            if e.path.extension().is_some_and(|x| x == "bak") && fs.exists(&e.path.with_extension("")) {
                continue;
            }
            let id = match e.path.parent().filter(|_| front) {
                Some(folder) => format!("{}/{}", file_name(folder), file_name(&e.path)),
                None => file_name(&e.path),
            };
            entries.push(entry_view(l, cal, id.clone(), order, &e));
            names.push(e.meta.as_ref().map_or_else(|_| String::new(), |m| m.character_name.clone()));
            if let Ok(meta) = &e.meta {
                wanted.insert(id.clone(), SavePicture { path: e.path.clone(), save: meta.save_id });
            }
            files.insert(id, e.path);
        }
        // Whose save it is, where more than one character has some.
        let mut known = names.iter().filter(|n| !n.is_empty());
        if let Some(first) = known.next()
            && known.any(|n| n != first)
        {
            for (entry, name) in entries.iter_mut().zip(&names).filter(|(_, n)| !n.is_empty()) {
                entry.subtitle = format!("{name} · {}", entry.subtitle);
            }
        }
        let mut model = SaveLoadModel { mode, entries, can_delete: true, pictures: self.with_pictures(), new_name: default_name(l, cal, self.display.game_days) };
        checks.show(&wanted, &mut model, fs);
        shots.show(wanted, &mut model, self);
        (model, SaveList(files))
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// One listed save.
fn entry_view(l: Option<&Localizer>, cal: &CalendarView, id: String, order: u64, e: &SlotEntry) -> SaveEntryView {
    let mut view = SaveEntryView::new(id, order, "");
    view.reason_label = match e.reason {
        SaveReason::Manual => String::new(),
        reason => tr(l, &format!("saves-reason-{}", reason.token()), &[]),
    };
    match &e.meta {
        Ok(meta) => {
            view.title = title(l, meta, e.sequence);
            view.subtitle = default_name(l, cal, meta.game_days);
            view.facts = facts(l, cal, meta);
        }
        Err(why) => {
            // Not read now (another program holds it): called by its number, not damaged.
            let unread = matches!(why, ContainerError::Io(_));
            view.damaged = !unread && !why.is_newer();
            view.title = match (unread, view.damaged) {
                (true, _) => tr(l, "saves-untitled", &[("n", FluentValue::from(e.sequence))]),
                (_, true) => tr(l, "saves-damaged", &[]),
                (_, false) => tr(l, "saves-newer", &[]),
            };
            view.subtitle = file_name(&e.path);
            warn!("saves: {}: {why}", e.path.display());
        }
    }
    view
}

/// A listed save's title: its place, or its number without one.
fn title(l: Option<&Localizer>, meta: &SaveMeta, n: u64) -> String {
    if meta.location_label.is_empty() { tr(l, "saves-untitled", &[("n", FluentValue::from(n))]) } else { meta.location_label.clone() }
}

/// The save at `path` in one line for a menu's Continue, worded as the list words it: place, in-game date, time played.
pub fn continue_line(l: Option<&Localizer>, cal: Option<&CalendarView>, path: &Path, meta: &SaveMeta) -> String {
    let cal = cal.unwrap_or_else(|| default_calendar());
    // The list numbers a save by its file.
    let n = parse_file_name(path).map_or(meta.sequence, |(n, _)| n);
    [Some(title(l, meta, n)), Some(default_name(l, cal, meta.game_days)), played(l, meta)].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// A save in a sentence: its place and in-game date, or its kind and number when even those do not read.
fn name_of(l: Option<&Localizer>, cal: &CalendarView, meta: Option<&SaveMeta>, reason: SaveReason, n: u64) -> String {
    let kind = || tr(l, &format!("saves-reason-{}", reason.token()), &[]);
    match meta {
        Some(m) if !m.location_label.is_empty() => {
            tr(l, "saves-name", &[("place", m.location_label.clone().into()), ("date", default_name(l, cal, m.game_days).into())])
        }
        _ => tr(l, "saves-name-unread", &[("kind", kind().into()), ("n", FluentValue::from(n))]),
    }
}

fn why_key(prefix: &str, e: &LoadError) -> String {
    format!("{prefix}-{}", if e.is_damage() { "damaged" } else if e.is_newer() { "newer" } else { "other" })
}

/// What a load that went past newer saves tells the player: the newest one, and how many more; `None` when it took the
/// newest.
pub fn fell_back(l: Option<&Localizer>, cal: Option<&CalendarView>, passed: &[PassedOver], loaded: &SaveMeta) -> Option<String> {
    let cal = cal.unwrap_or_else(|| default_calendar());
    let first = passed.first()?;
    let name = name_of(l, cal, first.meta.as_ref(), first.reason, first.sequence);
    let instead = name_of(l, cal, Some(loaded), loaded.reason, loaded.sequence);
    let told = tr(l, &why_key("saves-fell-back", &first.error), &[("name", name.into()), ("instead", instead.into())]);
    // A save's own backup is no save of the player's.
    let backup = |p: &PassedOver| p.path.extension().is_some_and(|x| x == "bak") && passed.iter().any(|o| o.path == p.path.with_extension(""));
    let more = passed[1..].iter().filter(|p| !backup(p)).count();
    Some(if more == 0 { told } else { format!("{told} {}", tr(l, "saves-fell-back-more", &[("n", FluentValue::from(more))])) })
}

/// A load that did not happen, in plain words; `quick`: a quicksave was asked for.
pub fn load_failed(l: Option<&Localizer>, cal: Option<&CalendarView>, e: &LoadError, quick: bool) -> String {
    let cal = cal.unwrap_or_else(|| default_calendar());
    match e {
        LoadError::NotFound => tr(l, if quick { "saves-no-quick" } else { "saves-none" }, &[]),
        LoadError::NoneLoads { passed } => {
            let name = passed.first().map_or_else(String::new, |p| name_of(l, cal, p.meta.as_ref(), p.reason, p.sequence));
            tr(l, if quick { "saves-no-quick-loads" } else { "saves-none-loads" }, &[("name", name.into())])
        }
        e => tr(l, &why_key("saves-refused", e), &[("error", e.to_string().into())]),
    }
}

/// A save's place and in-game date, for the one line of the death screen.
pub(crate) fn short_line(l: Option<&Localizer>, cal: &CalendarView, meta: &SaveMeta) -> String {
    format!("{} · {}", title(l, meta, meta.sequence), default_name(l, cal, meta.game_days))
}

/// `OpenMW`'s info fields, each with its name: the character, the in-game date, level, time played, the date saved. What a
/// save does not say has no line.
fn facts(l: Option<&Localizer>, cal: &CalendarView, meta: &SaveMeta) -> Vec<(String, String)> {
    let level = meta.character_level.map(|n| n.to_string());
    let time = (meta.play_time_ms > 0).then(|| time_played(l, meta.play_time_ms / 1000));
    let stamp = tr(l, "saves-stamp", &[("date", FluentValue::from(utc_stamp(meta.wall_clock)))]);
    [
        ("saves-fact-character", Some(meta.character_name.clone()).filter(|n| !n.is_empty())),
        ("saves-fact-level", level),
        ("saves-fact-date", Some(default_name(l, cal, meta.game_days))),
        ("saves-fact-played", time),
        ("saves-fact-saved", Some(stamp)),
    ]
    .into_iter()
    .filter_map(|(key, value)| Some((tr(l, key, &[]), value?)))
    .collect()
}

/// "Played 1 h 2 min", for a save that counted any.
fn played(l: Option<&Localizer>, meta: &SaveMeta) -> Option<String> {
    (meta.play_time_ms > 0).then(|| tr(l, "saves-played", &[("time", FluentValue::from(time_played(l, meta.play_time_ms / 1000)))]))
}

/// `key` with `args`; the key itself without strings (headless).
pub(crate) fn tr(l: Option<&Localizer>, key: &str, args: &[(&str, FluentValue<'static>)]) -> String {
    let Some(l) = l else { return key.to_owned() };
    let mut fluent = FluentArgs::new();
    for (k, v) in args {
        fluent.set(*k, v.clone());
    }
    l.format(key, Some(&fluent)).into_owned()
}

/// `OpenMW` `formatTimeplayed`: hours, minutes, seconds, each only when non-zero.
fn time_played(l: Option<&Localizer>, seconds: u64) -> String {
    if seconds == 0 {
        return tr(l, "saves-duration-second", &[("n", FluentValue::from(0))]);
    }
    let (h, m, s) = (seconds / 3600, (seconds / 60) % 60, seconds % 60);
    [("saves-duration-hour", h), ("saves-duration-minute", m), ("saves-duration-second", s)]
        .into_iter()
        .filter(|(_, n)| *n > 0)
        .map(|(key, n)| tr(l, key, &[("n", FluentValue::from(n))]))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The framework's default calendar view, for a menu with no content calendar (tests, the front
/// end before a world).
pub(crate) fn default_calendar() -> &'static CalendarView {
    static VIEW: std::sync::OnceLock<CalendarView> = std::sync::OnceLock::new();
    VIEW.get_or_init(CalendarView::default)
}

/// The clock instant of `days` (game days since the epoch, as saves and [`SaveDisplay`] keep them):
/// clamped at 0, to the nearest millisecond (the f64 days came from a whole-ms instant, so this
/// gives it back exactly; rounding down could lose the last millisecond of an hour).
fn instant(cal: &CalendarView, days: f64) -> GameInstant {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // clamped, game days
    let ms = (days.max(0.0) * cal.day_ms() as f64).round() as u64;
    GameInstant(ms)
}

/// The in-game date of `days` on `cal`: (days passed from 1, day of month, month index, hour).
fn date_of(cal: &CalendarView, days: f64) -> (u64, u32, u32, u32) {
    let at = instant(cal, days);
    let date = cal.date(at);
    (cal.days_since_epoch(at) + 1, date.day, date.month, date.hour)
}

/// `OpenMW`'s default save name: "Day 24 - 16 Last Seed 7 p.m.". The month is the localized
/// `mw-month-{index}` string when there is one, else the calendar record's month name; a.m./p.m.
/// split the calendar's day in two halves (12 hours on a 24-hour day).
fn default_name(l: Option<&Localizer>, cal: &CalendarView, days: f64) -> String {
    let (passed, date, month, hour) = date_of(cal, days);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a validated, positive day length
    let half_day = ((cal.hours_per_day() / 2.0).ceil() as u32).max(1);
    let half = if hour >= half_day { "saves-pm" } else { "saves-am" };
    let hour12 = match hour % half_day {
        0 => half_day,
        h => h,
    };
    let key = format!("mw-month-{month}");
    let month_name = match l {
        Some(l) if l.has(&key) => l.format(&key, None).into_owned(),
        _ => cal.month_name(month).unwrap_or_default().to_owned(),
    };
    tr(
        l,
        "saves-default-name",
        &[
            ("day", FluentValue::from(passed)),
            ("date", FluentValue::from(date)),
            ("month", FluentValue::from(month_name)),
            ("hour", FluentValue::from(hour12)),
            ("half", FluentValue::from(tr(l, half, &[]))),
        ],
    )
}

/// `%Y.%m.%d %H:%M` in UTC (`OpenMW` shows local time; TODO(saves): the local zone).
fn utc_stamp(unix: i64) -> String {
    let (days, secs) = (unix.div_euclid(86_400), unix.rem_euclid(86_400));
    // Civil from days (Howard Hinnant's `civil_from_days`, public domain).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}.{m:02}.{d:02} {:02}:{:02}", secs / 3600, (secs / 60) % 60)
}

/// [`SaveDisplay`] follows the player's name, the place and the clock.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn display(
    active: Option<Res<ActiveWorldspace>>,
    (cell, records): (Option<Res<PlayerCell>>, Option<Res<ItemRecords>>),
    clock: Option<Res<GameClock>>,
    (calendar, sky): (Option<Res<CalendarView>>, Option<Res<SkyConfig>>),
    identity: Option<Res<PlayerIdentity>>,
    mut display: ResMut<SaveDisplay>,
    mut labelled: Local<Option<WorldspaceId>>,
) {
    let name = identity.as_ref().map_or("", |i| i.name.as_str());
    if display.character_name != name {
        name.clone_into(&mut display.character_name);
    }
    let here = active.and_then(|a| a.0.clone());
    // `PlayerCell` changes only when the player crosses into another cell.
    if *labelled != here || cell.as_ref().is_some_and(DetectChanges::is_changed) {
        let label = here.as_ref().map_or_else(String::new, |ws| place_label(ws, cell.as_deref(), records.as_deref().map(|r| &*r.0)));
        if display.location_label != label {
            display.location_label = label;
        }
        *labelled = here;
    }
    if let Some(clock) = clock {
        // The content's calendar; the sky's (synced from it when both are there); the default.
        let day_ms = match (calendar, sky) {
            (Some(cal), _) => cal.day_ms(),
            (None, Some(sky)) => sky.day_ms(),
            (None, None) => default_calendar().day_ms(),
        };
        let days = clock.now.days(day_ms);
        if display.game_days.to_bits() != days.to_bits() {
            display.game_days = days;
        }
    }
}

/// The player's cell's name; before one is known, the interior's own or the id (a test level).
fn place_label(ws: &WorldspaceId, cell: Option<&PlayerCell>, records: Option<&RecordDb>) -> String {
    if let Some(here) = cell.and_then(|c| c.0.as_ref()) {
        return here.name.clone();
    }
    records.and_then(|db| mw_world::find_cell(db, ws.as_str())).map_or_else(|| ws.to_string(), |cell| cell.name.clone())
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn open(
    mut commands: Commands,
    mut opens: MessageReader<OpenSaveLoad>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    folder: Folder,
    (mut list, mut shots, mut checks): (ResMut<SaveList>, ResMut<Shots>, ResMut<Checks>),
) {
    for OpenSaveLoad(mode) in opens.read() {
        if stack.0.is_open(SAVELOAD) {
            continue;
        }
        let (model, files) = folder.list(*mode, (&mut shots, &mut checks));
        *list = files;
        commands.spawn((UiScreenRoot(SAVELOAD.into()), SaveLoadScreen::new(model)));
        if let Err(e) = stack.0.push(&registry.0, SAVELOAD) {
            warn!("save/load screen: {e:?}");
        }
    }
}

/// The player's choices, as save and load requests.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn host(
    mut choices: MessageReader<SaveLoadEvent>,
    folder: Folder,
    gate: Res<SaveGate>,
    fade: Option<Res<FadeTransition>>,
    (mut list, mut shots, mut checks): (ResMut<SaveList>, ResMut<Shots>, ResMut<Checks>),
    mut screens: Query<&mut SaveLoadScreen>,
    mut saves: MessageWriter<SaveRequest>,
    mut check: ResMut<LoadCheck>,
    mut verify: MessageWriter<VerifyRequest>,
    mut toasts: Option<ResMut<sf_ui_bevy::Toasts>>,
) {
    let l = folder.strings();
    for event in choices.read() {
        let file = |id: &str| list.0.get(id).cloned();
        match &event.choice {
            SaveLoadChoice::New(_) | SaveLoadChoice::Overwrite(_) if gate.is_blocked() => {
                crate::notice(toasts.as_deref_mut(), &tr(l, "saves-cant-save", &[]));
            }
            SaveLoadChoice::New(name) => {
                info!("saves: new save ({name}; titled by its place, sf/meta has no name)");
                saves.write(SaveRequest::slot(SaveReason::Manual));
            }
            SaveLoadChoice::Overwrite(id) => {
                if let Some(path) = file(id) {
                    saves.write(SaveRequest::to_path(path));
                } else {
                    warn!("saves: no file for {id}");
                }
            }
            SaveLoadChoice::Load(_) if fade.as_ref().is_some_and(|f| f.is_active()) => {
                crate::notice(toasts.as_deref_mut(), &tr(l, "saves-cant-load", &[]));
            }
            SaveLoadChoice::Load(id) => {
                let offered = check.offered.take().filter(|(o, _)| o == id).map(|(_, path)| path);
                if let Some(path) = offered.or_else(|| file(id)) {
                    check.asked = Some(path.clone());
                    verify.write(VerifyRequest(LoadSource::Path(path)));
                } else {
                    warn!("saves: no file for {id}");
                }
            }
            SaveLoadChoice::Delete(id) => {
                let Some(path) = file(id) else {
                    warn!("saves: no file for {id}");
                    continue;
                };
                // A load of it still being checked is off: another save may stand in its place now.
                if check.asked.as_ref() == Some(&path) {
                    check.asked = None;
                }
                let fs = &*folder.storage.0;
                match delete(fs, &path) {
                    Ok(()) => info!("saves: deleted {}", path.display()),
                    Err(e) => {
                        // The save itself is gone when only its older state could not be removed: that one is listed in its place.
                        let line = if fs.exists(&path) { "saves-delete-failed" } else { "saves-delete-older-left" };
                        crate::notice(toasts.as_deref_mut(), &tr(l, line, &[("error", FluentValue::from(e.to_string()))]));
                    }
                }
                refill(&folder, &mut list, (&mut shots, &mut checks), &mut screens);
            }
            // The screen has closed; the menu that opened it (pause or main) is under it.
            SaveLoadChoice::Back => {}
        }
    }
}

/// The chosen save's check: it loads (in the front end the app does it), or the screen offers the nearest good one, or a
/// notice says why not. A screen closed meanwhile drops it.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn checked(
    mut done: MessageReader<VerifyDone>,
    folder: Folder,
    list: Res<SaveList>,
    mut check: ResMut<LoadCheck>,
    mut screens: Query<&mut SaveLoadScreen>,
    mut loads: MessageWriter<LoadRequest>,
    mut chosen: MessageWriter<LoadChosen>,
    mut toasts: Option<ResMut<sf_ui_bevy::Toasts>>,
) {
    for VerifyDone { source, result } in done.read() {
        let LoadSource::Path(path) = source else { continue };
        if check.asked.as_ref() != Some(path) {
            continue;
        }
        check.asked = None;
        let Ok(mut screen) = screens.single_mut() else { continue };
        let l = folder.strings();
        match result {
            Ok(_) if folder.defer.is_some() => {
                chosen.write(LoadChosen(path.clone()));
            }
            Ok(_) => {
                loads.write(LoadRequest::path(path));
            }
            Err(LoadError::Corrupt { fallback, .. }) => {
                let fs = &*folder.storage.0;
                let meta = fs.open(fallback).ok().and_then(|mut r| read_meta(&mut r, &folder.config.limits).ok()).map(|(_, m)| m);
                let (reason, n) = meta.as_ref().map_or((SaveReason::Manual, 0), |m| (m.reason, m.sequence));
                let instead = name_of(l, folder.calendar(), meta.as_ref(), reason, n);
                let id = list.0.iter().find(|(_, p)| *p == fallback).map_or_else(|| fallback.to_string_lossy().into_owned(), |(id, _)| id.clone());
                check.offered = Some((id.clone(), fallback.clone()));
                screen.offer(id, tr(l, "saves-load-instead", &[("instead", instead.into())]));
            }
            Err(e) => crate::notice(toasts.as_deref_mut(), &load_failed(l, folder.calendar.as_deref(), e, false)),
        }
    }
}

/// The open screen's list again.
pub(crate) fn refill(folder: &Folder, list: &mut SaveList, (shots, checks): (&mut Shots, &mut Checks), screens: &mut Query<&mut SaveLoadScreen>) {
    for mut screen in screens.iter_mut() {
        let (model, files) = folder.list(screen.model.mode, (&mut *shots, &mut *checks));
        *list = files;
        if screen.model != model {
            screen.model = model;
        }
    }
}

/// A finished save (the new file, the `.bak`, a rotation) lists the folder again.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn relist(mut saved: MessageReader<SaveDone>, folder: Folder, (mut list, mut shots, mut checks): (ResMut<SaveList>, ResMut<Shots>, ResMut<Checks>), mut screens: Query<&mut SaveLoadScreen>) {
    // The switch flipped with the screen open, too.
    if saved.read().count() > 0 || shots.on != folder.with_pictures() {
        refill(&folder, &mut list, (&mut shots, &mut checks), &mut screens);
    }
}

/// The systems [`menu_waits`] stands before, for the tests that count their runs.
#[cfg(test)]
pub(crate) fn resting() -> Vec<bevy_ecs::schedule::InternedSystemSet> {
    use crate::counts::of;
    vec![of(open), of(host), of(checked), of(relist), of(pictures::arrive), of(checks::arrive)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_calendar::{Calendar, Epoch, Month};
    use sf_records::{RecordFormat, apply_record_file};
    use sf_ui::{L10nSource, LanguageIdentifier};

    /// The builtin mod's calendar record (`mw_mods` `records/calendar.ron`; no dependency on it).
    static CALENDAR_RON: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text("records/calendar.ron"));

    fn tamrielic() -> CalendarView {
        let mut db = RecordDb::new();
        sf_calendar::register_kinds(&mut db).unwrap();
        let src = db.add_source("mw", &[]);
        let outcome = apply_record_file(&mut db, src, &CALENDAR_RON, RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        CalendarView::new(&sf_calendar::main_calendar(&db)).unwrap()
    }

    /// The game's English strings (`mw_controls_bevy` `l10n/en/bevyrrowind.ftl`).
    fn strings() -> Localizer {
        let en: LanguageIdentifier = "en".parse().unwrap();
        let source = L10nSource {
            mod_id: "bevyrrowind".into(),
            locale: en.clone(),
            path: "l10n/en/bevyrrowind.ftl".into(),
            text: mw_base::GAME.text("l10n/en/bevyrrowind.ftl"),
        };
        let (l, issues) = Localizer::build(&[en], &[source], false);
        assert!(issues.is_empty(), "{issues:?}");
        l
    }

    /// A save's title follows the player as `OpenMW`'s `mPlayerCellName`: the interior, the named exterior cell, the
    /// region of a nameless one, else the default name; a border crossed on foot changes it.
    #[test]
    fn the_place_label_follows_the_players_cell() {
        use sf_world::Location;
        use sf_world_bevy::PlayerPlace;
        use tes3::esp::{Cell, CellData, CellFlags, Region};

        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        let hall = Cell { name: "Zz Hall".into(), data: CellData { flags: CellFlags::IS_INTERIOR, grid: (0, 0) }, ..Cell::default() };
        db.define(src, "Zz Hall".into(), hall).unwrap();
        for (grid, name, region) in [((0, 0), "Zz Town", Some("zz coast")), ((1, 0), "", Some("zz coast")), ((2, 0), "", None)] {
            let data = CellData { flags: CellFlags::empty(), grid };
            let cell = Cell { name: name.into(), region: region.map(Into::into), data, ..Cell::default() };
            db.define(src, mw_records::keys::exterior(grid), cell).unwrap();
        }
        db.define(src, "zz coast".into(), Region { id: "zz coast".into(), name: "Zz Coast Region".into(), ..Region::default() }).unwrap();

        let mut app = App::new();
        app.insert_resource(ItemRecords(std::sync::Arc::new(db))).init_resource::<SaveDisplay>().init_resource::<ActiveWorldspace>();
        mw_rpg_bevy::place::add(&mut app);
        app.add_systems(Update, display.after(PlayerCellSystems));
        let mut stand = |ws: &str, east: f32| {
            let pos = mw_world::convert::world_pos([east, 100.0, 0.0]);
            app.world_mut().resource_mut::<ActiveWorldspace>().0 = Some(WorldspaceId::new(ws));
            app.world_mut().resource_mut::<PlayerPlace>().location = Some(Location::new(WorldspaceId::new(ws), pos));
            app.update();
            app.world().resource::<SaveDisplay>().location_label.clone()
        };
        let outside = mw_world::ids::EXTERIOR;
        assert_eq!(stand("zz hall", 0.0), "Zz Hall", "the interior, as the records spell it");
        assert_eq!(stand(outside, 100.0), "Zz Town", "a named exterior cell");
        assert_eq!(stand(outside, 8100.0), "Zz Town", "still the same cell");
        assert_eq!(stand(outside, 8300.0), "Zz Coast Region", "the border crossed: the nameless cell's region");
        assert_eq!(stand(outside, 16500.0), mw_world::place::DEFAULT_CELL_NAME, "no name, no region");
        assert_eq!(stand("level:zz", 0.0), "level:zz", "a test level is no cell");
    }

    #[test]
    fn calendar_counts_from_16_last_seed() {
        let cal = tamrielic();
        assert_eq!(date_of(&cal, 0.375), (1, 16, 7, 9), "the start: 9 a.m.");
        assert_eq!(date_of(&cal, 15.0), (16, 31, 7, 0));
        assert_eq!(date_of(&cal, 16.5), (17, 1, 8, 12), "into Hearthfire");
        // 16 Last Seed + 365 days = 16 Last Seed again.
        assert_eq!(date_of(&cal, 365.0), (366, 16, 7, 0));
        assert_eq!(date_of(&cal, -3.0), (1, 16, 7, 0), "clamped at the epoch");
    }

    #[test]
    fn default_name_from_the_content_calendar() {
        let (cal, l) = (tamrielic(), strings());
        assert_eq!(default_name(Some(&l), &cal, 19.0 / 24.0), "Day 1 - 16 Last Seed 7 p.m.");
        assert_eq!(default_name(Some(&l), &cal, 0.0), "Day 1 - 16 Last Seed 12 a.m.");
        assert_eq!(default_name(Some(&l), &cal, 0.5), "Day 1 - 16 Last Seed 12 p.m.");
        // Evening Star 31 -> Morning Star 1: 16 Last Seed + 15 + 30 + 31 + 30 + 31 days.
        let evening_star_31 = f64::from(15 + 30 + 31 + 30 + 31);
        assert_eq!(default_name(Some(&l), &cal, evening_star_31 + 23.0 / 24.0), "Day 138 - 31 Evening Star 11 p.m.");
        assert_eq!(default_name(Some(&l), &cal, evening_star_31 + 1.0 + 1.0 / 24.0), "Day 139 - 1 Morning Star 1 a.m.");
        // An exact hour as f64 days (an instant's `days`) stays on its hour.
        let at = GameInstant(2 * 86_400_000 + 64_800_000);
        assert_eq!(default_name(Some(&l), &cal, at.days(cal.day_ms())), "Day 3 - 18 Last Seed 6 p.m.");
    }

    #[test]
    fn default_name_on_a_30_hour_13_month_calendar() {
        let months = (0..13).map(|i| Month { name: format!("Moon {i}"), days: 20, leap_days: 0, in_week: true }).collect();
        let cal = CalendarView::new(&Calendar {
            hours_per_day: 30.0,
            months,
            leap: None,
            weekdays: Vec::new(),
            eras: Vec::new(),
            seasons: Vec::new(),
            epoch: Epoch { year: 1, month: 12, day: 19, weekday: None, start_hour: 0.0 },
        })
        .unwrap();
        let l = strings();
        // Hour 29 of day 2: the 13th month (no `mw-month-12` string: the record's name), 14 p.m.
        assert_eq!(default_name(Some(&l), &cal, 1.0 + 29.0 / 30.0), "Day 2 - 20 Moon 12 14 p.m.");
        // Into the next year's first month (localized key `mw-month-0` wins).
        assert_eq!(default_name(Some(&l), &cal, 2.0 + 15.0 / 30.0), "Day 3 - 1 Morning Star 15 p.m.");
        assert_eq!(default_name(Some(&l), &cal, 2.0), "Day 3 - 1 Morning Star 15 a.m.");
        assert_eq!(default_name(None, &cal, 1.0e9), "saves-default-name", "far days, no panic");
    }

    #[test]
    fn default_name_and_fields_without_strings() {
        // Keys stand in for text without a localizer.
        assert_eq!(default_name(None, default_calendar(), 0.8), "saves-default-name");
        assert_eq!(time_played(None, 3725), "saves-duration-hour saves-duration-minute saves-duration-second");
        assert_eq!(utc_stamp(0), "1970.01.01 00:00");
        assert_eq!(utc_stamp(1_793_017_500), "2026.10.26 12:25");
    }

    /// The newest save passed over is named and the others are counted, each without its backup.
    #[test]
    fn a_load_past_several_saves_names_the_newest_and_counts_the_rest() {
        let l = strings();
        let passed = |file: &str, n: u64| PassedOver {
            path: PathBuf::from(format!("zz/{file}")),
            sequence: n,
            reason: SaveReason::Manual,
            meta: Some(SaveMeta { location_label: format!("Zz Hall {n}"), ..SaveMeta::default() }),
            error: LoadError::Container(ContainerError::BadMagic),
        };
        let loaded = SaveMeta { location_label: "Zz Cave".into(), ..SaveMeta::default() };
        let told = |passed: &[PassedOver]| fell_back(Some(&l), None, passed, &loaded).unwrap();
        let (nine, nine_bak) = (passed("9-manual.sfsave", 9), passed("9-manual.sfsave.bak", 9));
        let (eight, seven) = (passed("8-manual.sfsave", 8), passed("7-manual.sfsave.bak", 7));
        let one = told(std::slice::from_ref(&nine));
        assert!(one.contains("damaged: Zz Hall 9 (") && one.contains("instead: Zz Cave (") && !one.contains("more"), "{one}");
        assert_eq!(told(&[nine.clone(), nine_bak.clone()]), one, "a save and its backup are one");
        assert_eq!(told(&[nine.clone(), nine_bak.clone(), eight.clone()]), format!("{one} One more save between them can't be loaded either."));
        assert_eq!(told(&[nine, nine_bak, eight, seven]), format!("{one} 2 more saves between them can't be loaded either."));
        assert_eq!(fell_back(Some(&l), None, &[], &loaded), None);
    }

    /// In the game and in the front end: the save numbers order, whatever the clock said, an overwritten row is where its
    /// new save belongs and says what that is, and a backup kept beside its save is no row.
    #[test]
    fn both_lists_order_by_save_number_not_by_the_clock() {
        use sf_save_bevy::sf_save::{FileKind, SaveMode, SaveWriter, StdFs, write_atomic};
        let dir = tempfile::tempdir().unwrap();
        let config = SaveConfig { root: dir.path().to_owned(), background: false, ..SaveConfig::default() };
        let mut app = App::new();
        app.add_plugins(sf_save_bevy::SfSavePlugin { config });
        app.init_resource::<UiRegistryRes>().init_resource::<ScreenStackRes>().add_message::<SaveLoadEvent>();
        add(&mut app);
        app.update();
        let write = |world_id: u128, file: u64, reason: SaveReason, sequence: u64, says: SaveReason, wall_clock: i64| {
            let meta = SaveMeta { world_id, sequence, reason: says, wall_clock, ..SaveMeta::default() };
            let path = SlotDir::world(dir.path(), SaveMode::Single, world_id).path_of(file, reason);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            write_atomic(&StdFs, &path, &SaveWriter::new(FileKind::World, &meta).finish(), true).unwrap();
        };
        let (quick, manual) = (SaveReason::Quick, SaveReason::Manual);
        // The clock was far ahead for the second save; then the first one's row was written over.
        write(7, 1, quick, 1, quick, 1000);
        write(7, 2, manual, 2, manual, 1 << 40);
        write(7, 3, quick, 3, quick, 1001);
        write(7, 1, quick, 4, manual, 1002);
        let rows = |app: &mut App, mode: SaveLoadMode| {
            app.world_mut().write_message(OpenSaveLoad(mode));
            app.update();
            let (screen, model) = app.world_mut().query::<(Entity, &SaveLoadScreen)>().single(app.world()).map(|(e, s)| (e, s.model.clone())).unwrap();
            app.world_mut().despawn(screen);
            app.insert_resource(ScreenStackRes::default());
            let mut rows = model.entries;
            rows.sort_by_key(|r| std::cmp::Reverse(r.order));
            rows.into_iter().map(|r| (r.id.rsplit('/').next().unwrap().to_owned(), r.reason_label)).collect::<Vec<_>>()
        };
        let row = |file: &str, label: &str| (file.to_owned(), label.to_owned());
        let expected = [row("000001-quick.sfsave", ""), row("000003-quick.sfsave", "saves-reason-quick"), row("000002-manual.sfsave", "")];
        app.world_mut().resource_mut::<SaveSession>().world_id = 7;
        assert_eq!(rows(&mut app, SaveLoadMode::Save), expected);
        app.insert_resource(DeferLoads);
        assert_eq!(rows(&mut app, SaveLoadMode::Load), expected);
        // An older playthrough comes after it.
        write(8, 1, manual, 1, manual, 900);
        let all = rows(&mut app, SaveLoadMode::Load);
        assert_eq!((all.len(), &all[..3], all[3].0.as_str()), (4, &expected[..], "000001-manual.sfsave"));
    }

    /// A quicksave's row was written over by hand; that save deleted in the list, the quicksave stands there again and
    /// quickload takes it, not an older one. Deleted too, it is gone.
    #[test]
    fn deleting_a_manual_save_over_a_quicksave_leaves_the_quicksave() {
        use sf_save_bevy::sf_save::SaveMode;
        use sf_save_bevy::LoadDone;
        let dir = tempfile::tempdir().unwrap();
        let config = SaveConfig { root: dir.path().to_owned(), background: false, ..SaveConfig::default() };
        let mut app = App::new();
        app.add_plugins(sf_save_bevy::SfSavePlugin { config });
        app.init_resource::<UiRegistryRes>().init_resource::<ScreenStackRes>().add_message::<SaveLoadEvent>();
        add(&mut app);
        app.world_mut().resource_mut::<SaveSession>().world_id = 7;
        app.update();
        let row = SlotDir::world(dir.path(), SaveMode::Single, 7).path_of(2, SaveReason::Quick);
        for request in [SaveRequest::quick(), SaveRequest::quick(), SaveRequest::to_path(&row)] {
            app.world_mut().write_message(request);
            app.update();
        }
        app.world_mut().write_message(OpenSaveLoad(SaveLoadMode::Load));
        app.update();
        let screen = app.world_mut().query_filtered::<Entity, With<SaveLoadScreen>>().single(app.world()).unwrap();
        let listed = |app: &App| {
            let entries = &app.world().get::<SaveLoadScreen>(screen).unwrap().model.entries;
            entries.iter().map(|e| (e.id.clone(), e.reason_label.clone())).collect::<Vec<_>>()
        };
        let entry = |n: u64, label: &str| (SlotDir::file_name(n, SaveReason::Quick), label.to_owned());
        let delete = |app: &mut App| {
            let choice = SaveLoadChoice::Delete(entry(2, "").0);
            app.world_mut().write_message(SaveLoadEvent { screen, choice });
            app.update();
        };
        let quickload = |app: &mut App| {
            app.world_mut().write_message(LoadRequest::latest(Some(SaveReason::Quick)));
            app.update();
            let done: Vec<_> = app.world_mut().resource_mut::<Messages<LoadDone>>().drain().collect();
            done[0].0.as_ref().expect("loaded").meta.sequence
        };
        assert_eq!(listed(&app), [entry(1, "saves-reason-quick"), entry(2, "")]);
        assert_eq!(quickload(&mut app), 2);
        // Chosen to load, and deleted while that is still being checked: the quicksave under it is not loaded instead.
        let load = SaveLoadChoice::Load(entry(2, "").0);
        app.world_mut().write_message(SaveLoadEvent { screen, choice: load });
        delete(&mut app);
        for _ in 0..4 {
            assert_eq!(app.world_mut().resource_mut::<Messages<LoadDone>>().drain().count(), 0, "nothing loads");
            app.update();
        }
        assert_eq!(listed(&app), [entry(1, "saves-reason-quick"), entry(2, "saves-reason-quick")]);
        assert_eq!(quickload(&mut app), 2);
        delete(&mut app);
        assert_eq!(listed(&app), [entry(1, "saves-reason-quick")]);
        assert_eq!(quickload(&mut app), 1);
    }
}
