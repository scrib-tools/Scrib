//! Conversations other systems ask for (DQ-15c; `bevyrrowind/docs/specs/dialogue-crime-hooks.md` "Arrest
//! hand-off"): a [`TalkRequest`] opens the dialogue window as activation does (`open_dialogue`), so a
//! pursuing guard's greeting is the ordinary selection and Morrowind's guard greetings (filters on
//! `PcCrimeLevel` and the arrest globals, `crime_hooks`) are the arrest screen. A request the host cannot
//! honour (a conversation or a menu already up, a speaker it does not know, a player other than the host:
//! `Rpg::open` talks for the host only) is answered at once with [`TalkClosed`] `opened: false`; an opened
//! one gets its `TalkClosed { opened: true, cause }` from `end_closed_talk`, the one close point, so crime
//! sees an arrest the player walked away from. `OpenMW` pushes the dialogue window on the guard the same way
//! (`mwmechanics/aipursue.cpp` 30-79 at 4e718b50). Dialogue never touches crime's `ArrestSession`.
//!
//! **`Alarmed`:** the guards' pursuit arrest greetings (`"Pay the court %PCCrimeLevel gold"`) filter on `Alarmed` 1; the
//! "you turned yourself in" ones (the turn-in discount) on `PcCrimeLevel` alone. `OpenMW` marks a guard alarmed when
//! he starts pursuing a wanted player (`mwmechanics/actors.cpp` 1172-1198, `mechanicsmanagerimp.cpp` 1406-1409 at
//! 4e718b50) and clears it once the player paid (`actors.cpp` 1203-1215); the filter reads that flag
//! (`mwdialogue/filter.cpp` 657-659). Every arrest crime asks for is a pursuing guard, so the speaker of a
//! [`TalkCause::Arrest`] conversation reads `Alarmed` 1 until it closes; elsewhere the filter stays unhandled until
//! crime or AI exposes their alarm state.

//!
//! **A script's `ForceGreeting`** (DQ-9; scripting-adapter.md "ForceGreeting"): [`greet_for_scripts`] opens the talk of
//! whoever waits in `ScriptUses::greetings`, one per frame, on the first frame without a talk, a menu or a message box.
//! No [`TalkRequest`]: that one is refused and forgotten while the player is busy, and a script says it once. For the same
//! reason a person without a body yet is waited for: everybody while a fade runs, then for [`GREETING_WAIT_S`] at most
//! while their place is in the script region. A save keeps who waits and who is talking ([`unheard_greetings`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::PoisonError;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_log::{debug, warn};
use bevy_time::Time;
use mw_walkers_bevy::physics::Dead;
use sf_character_bevy::CharacterPlacement;
use sf_held_page_bevy::PageInHands;
use sf_rpg::talk::{TalkCause, TalkClosed, TalkRequest};
use sf_rpg::{ActorKey, PlayerId};
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{Def, Net, Scope, Source, Unit, def};
use sf_ui::Layer;
use sf_ui_bevy::{ScreenStackRes, UiRegistryRes};
use sf_world::{Location, PlacementId};
use sf_world_bevy::FadeTransition;

use super::local_scripts::RegionCell;
use super::{ActiveTalk, DialogueSheets, Rpg, Talkable, end_closed_talk, key, menu_open, open_dialogue};

/// The speakers the `Alarmed` filter reads as 1 (in `Content`: world-side, not saved).
pub(super) type Alarmed = BTreeSet<ActorKey>;

/// The only menu open is a page in the player's hands, with no message box over it.
fn only_a_held_page(stack: &ScreenStackRes, pages: &Query<&PageInHands>) -> bool {
    let [menu] = stack.0.layer(Layer::Menu) else { return false };
    stack.0.top(Layer::Modal).is_none() && pages.iter().any(|p| p.screen == menu.id.as_str())
}

/// Opens the windows other systems asked for, in order; the first that opens makes the rest busy. An arrest does not wait for
/// a page in the player's hands: the window opens over it, and what is covered is put away (`sf_held_page_bevy`).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(super) fn talk_on_request(
    mut commands: Commands,
    mut requests: MessageReader<TalkRequest>,
    mut closed: MessageWriter<TalkClosed>,
    mut rpg: ResMut<Rpg>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    active: Option<Res<ActiveTalk>>,
    sheets: DialogueSheets,
    pages: Query<&PageInHands>,
) {
    let mut busy = active.is_some();
    for req in requests.read() {
        let in_the_way = menu_open(&stack) && !(req.cause == TalkCause::Arrest && only_a_held_page(&stack, &pages));
        let free = !busy && !in_the_way && req.player == PlayerId::HOST && rpg.knows_actor(req.speaker);
        let arrest = free && req.cause == TalkCause::Arrest;
        if arrest {
            rpg.content.alarmed.insert(req.speaker);
        }
        if free && open_dialogue(&mut commands, &mut rpg, &mut stack, &registry, req.speaker, &sheets, req.cause) {
            busy = true;
            continue;
        }
        if arrest {
            rpg.content.alarmed.remove(&req.speaker);
        }
        closed.write(req.refused());
    }
}

/// `mw.dialogue.greeting_wait_s`: [`GreetingWait`].
pub const GREETING_WAIT_S: Def<f32> = def!(float "mw.dialogue.greeting_wait_s" = 10.0)
    .range(0.0, 60.0)
    .unit(Unit::Seconds)
    .help("How long someone a script sends to talk to the player is waited for while their body is not in the world yet")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay);

/// [`GREETING_WAIT_S`]'s effective value, in seconds of game time without a fade.
#[derive(Resource, Clone, Copy, Debug)]
pub(super) struct GreetingWait(f32);

impl Default for GreetingWait {
    fn default() -> Self {
        Self(GREETING_WAIT_S.default_value())
    }
}

/// Since when (game time, seconds) who waits had no body.
type Bodiless = BTreeMap<ActorKey, f32>;

/// The next talk a script asked for (module docs). The person speaks from where they stand, at any distance. One without
/// a body yet is waited for, and holds nobody up; one who can no longer come is dropped.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::type_complexity)] // system parameters
pub(super) fn greet_for_scripts(
    mut commands: Commands,
    mut rpg: ResMut<Rpg>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    active: Option<Res<ActiveTalk>>,
    sheets: DialogueSheets,
    people: Query<(Entity, Option<&CharacterPlacement>, Has<Dead>), With<Talkable>>,
    fade: Option<Res<FadeTransition>>,
    (time, wait): (Res<Time>, Res<GreetingWait>),
    mut bodiless: Local<Bodiless>,
) {
    // Behind a fade the bodies here may be the ones that go, and those to come are not here.
    if rpg.script_uses.greetings.is_empty() || fade.is_some_and(|f| f.is_active()) {
        bodiless.clear();
        return;
    }
    if active.is_some() || menu_open(&stack) {
        return;
    }
    let now = time.elapsed_secs();
    let mut next = None;
    let mut gone = Vec::new();
    for &who in &rpg.script_uses.greetings {
        let body = people.iter().find(|(e, placement, _)| key(*e, *placement) == who).map(|(.., dead)| dead);
        let why = match body {
            _ if rpg.content.is_hidden(who) => "hidden",
            Some(true) => "dead",
            Some(false) => {
                next = Some(who);
                break;
            }
            None if !rpg.may_arrive(who) => "not here",
            None if now - *bodiless.entry(who).or_insert(now) < wait.0 => continue,
            None => "never came",
        };
        debug!("dialogue: a script's ForceGreeting on {:032x}: {why}", who.0);
        gone.push(who);
    }
    // Reads only until there is something to take: `Rpg` counts as changed otherwise.
    if next.is_none() && gone.is_empty() {
        return;
    }
    let left = |who: &ActorKey| next != Some(*who) && !gone.contains(who);
    rpg.script_uses.greetings.retain(left);
    bodiless.retain(|who, _| left(who));
    if let Some(who) = next {
        open_dialogue(&mut commands, &mut rpg, &mut stack, &registry, who, &sheets, TalkCause::Script);
    }
}

impl Rpg {
    /// The place of `who`, who has no body, is in the script region: their cell is loaded or loading. A person nobody
    /// placed has none.
    fn may_arrive(&self, who: ActorKey) -> bool {
        let overlay = self.content.overlay.0.read().unwrap_or_else(PoisonError::into_inner);
        let moved = overlay.placed(PlacementId(who.0)).map(|(ws, p)| RegionCell::of(&Location::new(ws.clone(), p.transform.pos)));
        self.script_locals.objects.in_region(who.0, moved.as_ref())
    }
}

/// Whom scripts sent to the player and who has not been heard to the end, for a save: the one talking for a script now,
/// then who waits.
#[must_use]
pub fn unheard_greetings(world: &World) -> Vec<ActorKey> {
    let open = world.get_resource::<ScreenStackRes>().is_some_and(|s| s.0.is_open("dialogue"));
    let talking = world.get_resource::<ActiveTalk>().filter(|a| open && a.cause == TalkCause::Script).map(|a| a.talk.speaker);
    let waiting = world.get_resource::<Rpg>().map_or(&[][..], |r| &r.script_uses.greetings);
    let waiting = waiting.iter().copied().filter(|who| talking != Some(*who));
    talking.into_iter().chain(waiting).collect()
}

/// A load's [`unheard_greetings`]: they talk (again) once the fade is over. The talk of the world the load replaced is
/// settled first, else its end would take its speaker's entry along.
pub fn restore_greetings(world: &mut World, unheard: Vec<ActorKey>) {
    if world.contains_resource::<ActiveTalk>()
        && let Err(e) = world.run_system_cached(end_closed_talk)
    {
        warn!("dialogue: the talk open at a load did not end: {e}");
    }
    if let Some(mut rpg) = world.get_resource_mut::<Rpg>() {
        rpg.script_uses.greetings = unheard;
    }
}

/// The two messages and how long a script's person is waited for (the systems run in the host's activation chain,
/// `dialogue::add`).
pub(super) fn add(app: &mut App) {
    app.add_message::<TalkRequest>().add_message::<TalkClosed>().init_resource::<GreetingWait>();
    let _ = app.add_tunable(&GREETING_WAIT_S).bind_resource(|w: &mut GreetingWait, v| w.0 = v);
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use bevy_app::{App, Update};
    use bevy_time::{TimeUpdateStrategy, Virtual};
    use mw_crime::MwCrimeGmst;
    use mw_game_core::player::HOST_KEY;
    use mw_install::MorrowindInstall;
    use mw_rpg::NoSheets;
    use mw_stats::{MwGmst, MwTable, openmw_rules};
    use sf_records::{RecordDb, RecordId};
    use sf_rpg::SessionState;
    use sf_rpg_ui::DialogueRequest;
    use sf_stats_bevy::sf_stats::{Inputs, StatOp, StatOwner};
    use sf_stats_bevy::{SfStatsPlugin, StatRules, StatTableRes, Stats};
    use sf_tunables_bevy::Tunables;
    use tes3::esp::{Cell, Dialogue, DialogueInfo, DialogueType2, FilterFunction, FilterType, Npc, Reference, Script, StartScript};

    use super::super::{DialogueClose, DialogueRequestEvent, add_ui_router, close_dialogue, end_closed_talk, host_dialogue, id};
    use super::super::{GlobalScripts, crime_hooks};
    use super::*;
    use crate::inventory::GOLD;
    use crate::stats::MwStats;

    const GUARD: ActorKey = ActorKey(1);
    const CLERK: ActorKey = ActorKey(2);

    /// Every `TalkClosed`, kept across frames.
    #[derive(Resource, Default)]
    struct Closed(Vec<TalkClosed>);

    fn collect(mut closed: MessageReader<TalkClosed>, mut seen: ResMut<Closed>) {
        seen.0.extend(closed.read().copied());
    }

    /// A guard and a clerk, each with one greeting.
    fn records() -> RecordDb {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        for npc in ["guard", "clerk"] {
            db.define(src, id(npc), Npc { id: npc.into(), name: npc.into(), ..Default::default() }).unwrap();
        }
        let dial = Dialogue { id: "Greeting 0".into(), dialogue_type: DialogueType2::Greeting, ..Dialogue::default() };
        let mut prev = String::new();
        for (n, speaker, text) in [(1, "guard", "Halt."), (2, "clerk", "Yes?")] {
            let mut info = DialogueInfo {
                id: format!("g{n}"),
                text: text.into(),
                speaker_id: speaker.into(),
                prev_id: prev.clone(),
                ..DialogueInfo::default()
            };
            info.data.speaker_rank = -1;
            info.data.player_rank = -1;
            prev.clone_from(&info.id);
            db.define(src, mw_records::keys::info(&dial, &info), info).unwrap();
        }
        db.define(src, id("Greeting 0"), dial).unwrap();
        db
    }

    /// The host's request, dialogue and close systems over `rpg`.
    fn app(rpg: Rpg) -> App {
        let mut app = App::new();
        add_ui_router(&mut app);
        app.add_message::<DialogueRequestEvent>()
            .insert_resource(rpg)
            .insert_resource(UiRegistryRes(mw_boot_bevy::ui_screens::screens()))
            .init_resource::<ScreenStackRes>()
            .init_resource::<Closed>()
            .init_resource::<FadeTransition>()
            .add_systems(Update, (talk_on_request, greet_for_scripts, host_dialogue, end_closed_talk, collect).chain());
        add(&mut app);
        app
    }

    fn synthetic() -> App {
        let mut rpg = Rpg::new(Arc::new(records())).unwrap();
        for (key, npc) in [(GUARD, "guard"), (CLERK, "clerk")] {
            assert!(rpg.add_actor(key, &id(npc), "Balmora"));
        }
        let mut app = app(rpg);
        app.finish();
        app
    }

    fn request(app: &mut App, speaker: ActorKey, player: PlayerId, cause: TalkCause) {
        app.world_mut().write_message(TalkRequest { speaker, player, cause });
        app.update();
    }

    fn closed(app: &App) -> &[TalkClosed] {
        &app.world().resource::<Closed>().0
    }

    /// An arrest opens the guard's window with its cause; a second request while it is open is refused at once;
    /// Goodbye (and the same through Back) answers the arrest with `opened: true, cause: Arrest`, once.
    #[test]
    fn an_arrest_opens_the_window_and_is_answered_when_it_closes() {
        for how in [DialogueClose::Goodbye, DialogueClose::Back] {
            let mut app = synthetic();
            request(&mut app, GUARD, PlayerId::HOST, TalkCause::Arrest);
            let active = app.world().resource::<ActiveTalk>();
            assert_eq!((active.talk.speaker, active.cause), (GUARD, TalkCause::Arrest), "{how:?}");
            assert!(app.world().resource::<ScreenStackRes>().0.is_open("dialogue"), "{how:?}");
            assert!(closed(&app).is_empty(), "{how:?}: no answer while open");
            assert!(app.world().resource::<Rpg>().content.alarmed.contains(&GUARD), "{how:?}: the guard reads Alarmed");
            let screen = active.screen;

            request(&mut app, CLERK, PlayerId::HOST, TalkCause::Activate);
            let busy = TalkClosed { speaker: CLERK, player: PlayerId::HOST, cause: TalkCause::Activate, opened: false };
            assert_eq!(closed(&app), [busy], "{how:?}: refused at once");
            assert_eq!(app.world().resource::<ActiveTalk>().talk.speaker, GUARD, "{how:?}: the arrest stays up");

            close_dialogue(&mut app, screen, how);
            app.update();
            let ended = TalkClosed { speaker: GUARD, player: PlayerId::HOST, cause: TalkCause::Arrest, opened: true };
            assert_eq!(closed(&app), [busy, ended], "{how:?}: one answer when it closes");
            assert!(!app.world().contains_resource::<ActiveTalk>(), "{how:?}");
            assert!(app.world().resource::<Rpg>().content.alarmed.is_empty(), "{how:?}: Alarmed ends with the talk");
        }
    }

    /// A page in the hands is no way to put off an arrest (BG-538): the guard's window opens and the page is put away. Any other
    /// talk is refused, and so is an arrest under the journal's window, which pauses the game.
    #[test]
    fn an_arrest_puts_away_the_page_in_the_hands() {
        use super::super::journal_open::page_tests::Game;
        use super::super::journal_open::{JOURNAL, JOURNAL_PAGE};
        use bevy_ecs::schedule::IntoScheduleConfigs;
        use sf_ui_screens::ScreenSystems;

        for (in_hand, cause, opens) in [(true, TalkCause::Arrest, true), (true, TalkCause::Activate, false), (false, TalkCause::Arrest, false)] {
            let why = format!("in the hands: {in_hand}, {cause:?}");
            let mut game = Game::new(in_hand, 1.0);
            let mut rpg = Rpg::new(Arc::new(records())).unwrap();
            assert!(rpg.add_actor(GUARD, &id("guard"), "Balmora"));
            add(&mut game.app);
            game.app
                .insert_resource(rpg)
                .init_resource::<Closed>()
                .add_systems(Update, (talk_on_request, end_closed_talk, collect).chain().before(ScreenSystems::Spawn));
            game.frames(2);
            game.key(bevy::prelude::KeyCode::KeyJ);
            let open = if in_hand { JOURNAL_PAGE } else { JOURNAL };
            assert!(game.is_open(open), "{why}");
            assert_eq!(game.sheets(), usize::from(in_hand), "{why}");

            request(&mut game.app, GUARD, PlayerId::HOST, cause);
            game.frames(4);
            assert_eq!(game.is_open("dialogue"), opens, "{why}");
            assert_eq!(closed(&game.app).len(), usize::from(!opens), "{why}: a refusal is answered, an open talk is not");
            if opens {
                game.assert_nothing_left(&why);
                assert_eq!(talking(&game.app), Some((GUARD, TalkCause::Arrest)), "{why}");
            } else {
                assert!(game.is_open(open), "{why}: what was read stays");
            }
        }
    }

    /// Two requests in one frame: the first opens, the second is refused.
    #[test]
    fn the_first_request_of_a_frame_wins() {
        let mut app = synthetic();
        app.world_mut().write_message(TalkRequest { speaker: CLERK, player: PlayerId::HOST, cause: TalkCause::Activate });
        app.world_mut().write_message(TalkRequest { speaker: GUARD, player: PlayerId::HOST, cause: TalkCause::Arrest });
        app.update();
        assert_eq!(app.world().resource::<ActiveTalk>().talk.speaker, CLERK);
        assert_eq!(closed(&app), [TalkClosed { speaker: GUARD, player: PlayerId::HOST, cause: TalkCause::Arrest, opened: false }]);
    }

    /// An unknown speaker and a player other than the host are refused; nothing opens.
    #[test]
    fn unknown_speakers_and_other_players_are_refused() {
        let mut app = synthetic();
        let stranger = TalkRequest { speaker: ActorKey(99), player: PlayerId::HOST, cause: TalkCause::Arrest };
        let guest = TalkRequest { speaker: GUARD, player: PlayerId::new(1).unwrap(), cause: TalkCause::Arrest };
        app.world_mut().write_message(stranger);
        app.world_mut().write_message(guest);
        app.update();
        assert_eq!(closed(&app), [stranger.refused(), guest.refused()]);
        assert!(!app.world().contains_resource::<ActiveTalk>());
        assert!(!app.world().resource::<ScreenStackRes>().0.is_open("dialogue"));
    }

    /// `key`'s body in the world.
    fn body(app: &mut App, key: ActorKey) -> Entity {
        app.world_mut().spawn((Talkable, CharacterPlacement(PlacementId(key.0)))).id()
    }

    /// `synthetic`, both people in the world.
    fn with_bodies() -> (App, Entity, Entity) {
        let mut app = synthetic();
        let (guard, clerk) = (body(&mut app, GUARD), body(&mut app, CLERK));
        (app, guard, clerk)
    }

    /// A script line that says `who->ForceGreeting`.
    fn force(app: &mut App, who: &str) {
        let line = format!("\"{who}\"->ForceGreeting");
        app.world_mut().resource_mut::<Rpg>().run_console(&line, None, &NoSheets).unwrap();
    }

    fn talking(app: &App) -> Option<(ActorKey, TalkCause)> {
        app.world().get_resource::<ActiveTalk>().map(|a| (a.talk.speaker, a.cause))
    }

    fn waiting(app: &App) -> usize {
        app.world().resource::<Rpg>().script_uses.greetings.len()
    }

    fn close(app: &mut App) {
        let screen = app.world().resource::<ActiveTalk>().screen;
        close_dialogue(app, screen, DialogueClose::Goodbye);
    }

    /// `ForceGreeting` opens that person's window, once, and its end says a script opened it.
    #[test]
    fn a_script_opens_a_talk() {
        let (mut app, ..) = with_bodies();
        app.update();
        assert_eq!(talking(&app), None);
        force(&mut app, "clerk");
        app.update();
        assert_eq!(talking(&app), Some((CLERK, TalkCause::Script)));
        assert!(app.world().resource::<ScreenStackRes>().0.is_open("dialogue"));
        close(&mut app);
        for _ in 0..3 {
            app.update();
        }
        assert_eq!((talking(&app), waiting(&app)), (None, 0), "opened once");
        assert_eq!(closed(&app), [TalkClosed { speaker: CLERK, player: PlayerId::HOST, cause: TalkCause::Script, opened: true }]);
    }

    /// Someone a script hid says nothing, now or once shown again; asked then, they speak.
    #[test]
    fn a_hidden_person_does_not_come_to_talk() {
        let (mut app, ..) = with_bodies();
        let console = |app: &mut App, line: &str| {
            app.world_mut().resource_mut::<Rpg>().run_console(line, None, &NoSheets).unwrap();
        };
        console(&mut app, "\"clerk\"->Disable");
        force(&mut app, "clerk");
        app.update();
        assert_eq!((talking(&app), waiting(&app)), (None, 0));
        console(&mut app, "\"clerk\"->Enable");
        app.update();
        assert_eq!(talking(&app), None);
        force(&mut app, "clerk");
        app.update();
        assert_eq!(talking(&app), Some((CLERK, TalkCause::Script)));
    }

    /// Asked while another talk is open, however often: it waits, then opens once. What the one talking asked for meanwhile
    /// ends with their talk (until 2026-12-23 it opened a second window right after).
    #[test]
    fn a_scripts_talk_waits_for_the_open_one() {
        let (mut app, ..) = with_bodies();
        request(&mut app, GUARD, PlayerId::HOST, TalkCause::Activate);
        for _ in 0..5 {
            force(&mut app, "clerk");
            app.update();
        }
        force(&mut app, "guard");
        app.update();
        assert_eq!((talking(&app), waiting(&app)), (Some((GUARD, TalkCause::Activate)), 2), "the open talk stays");
        close(&mut app);
        app.update();
        assert_eq!(talking(&app), Some((CLERK, TalkCause::Script)));
        close(&mut app);
        app.update();
        assert_eq!((talking(&app), waiting(&app)), (None, 0));
    }

    /// A script that asks every tick until the talk changes something: one talk once it is changed, the next at once while
    /// it is not.
    #[test]
    fn a_script_that_asks_until_heard_gets_one_talk() {
        let (mut app, ..) = with_bodies();
        for heard in [false, true] {
            for _ in 0..3 {
                force(&mut app, "clerk");
                app.update();
            }
            assert_eq!(talking(&app), Some((CLERK, TalkCause::Script)), "{heard}");
            close(&mut app);
            app.update();
            assert_eq!((talking(&app), waiting(&app)), (None, 0), "{heard}");
        }
    }

    fn fade(app: &mut App, runs: bool) {
        app.insert_resource(if runs { FadeTransition::begun() } else { FadeTransition::default() });
    }

    /// Asked on arrival, a single time, before the body stands there: they talk once the fade is over and they are here,
    /// and nobody talks behind the fade. Someone who is not here by then is dropped.
    #[test]
    fn someone_asked_for_behind_a_fade_talks_after_it() {
        let mut app = synthetic();
        fade(&mut app, true);
        force(&mut app, "clerk");
        force(&mut app, "guard");
        app.update();
        assert_eq!((talking(&app), waiting(&app)), (None, 2));
        body(&mut app, GUARD);
        app.update();
        assert_eq!((talking(&app), waiting(&app)), (None, 2), "not on the black screen");
        fade(&mut app, false);
        app.update();
        assert_eq!((talking(&app), waiting(&app)), (Some((GUARD, TalkCause::Script)), 0), "the clerk did not come");
    }

    /// The clerk placed in "Room" ([`PLACED`]), the guard with a body; the player in `cell`. A frame is half a second.
    fn arriving(cell: &str) -> App {
        let mut db = records();
        let src = db.add_source("places", &[]);
        let mut room = Cell { name: "Room".into(), ..Default::default() };
        room.data.flags = tes3::esp::CellFlags::IS_INTERIOR;
        room.references.insert((1, 1), Reference { mast_index: 1, refr_index: 1, id: "clerk".into(), ..Default::default() });
        db.define(src, id("Room"), room).unwrap();
        let mut rpg = Rpg::new(Arc::new(db)).unwrap();
        assert!(rpg.add_actor(placed(), &id("clerk"), "Room") && rpg.add_actor(GUARD, &id("guard"), "Room"));
        let mut scripts = GlobalScripts::new_game(&mut rpg);
        scripts.set_region_centre(Some(RegionCell::interior(cell)));
        scripts.tick(&mut rpg, &NoSheets);
        let mut app = app(rpg);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(500)))
            .insert_resource(Time::<Virtual>::from_max_delta(Duration::from_secs(1)));
        app.finish();
        body(&mut app, GUARD);
        app.update();
        app
    }

    /// The clerk's key in [`arriving`].
    fn placed() -> ActorKey {
        ActorKey(mw_world::ids::placement_id("places", 1).0)
    }

    /// No fade, but their place is in the script region: waited for, while others talk, and heard once they are here.
    #[test]
    fn someone_whose_place_is_near_is_waited_for_and_holds_nobody_up() {
        let mut app = arriving("Room");
        force(&mut app, "clerk");
        app.update();
        assert_eq!((talking(&app), waiting(&app)), (None, 1));
        force(&mut app, "guard");
        app.update();
        assert_eq!((talking(&app), waiting(&app)), (Some((GUARD, TalkCause::Script)), 1), "the guard is not held up");
        close(&mut app);
        body(&mut app, placed());
        app.update();
        assert_eq!((talking(&app), waiting(&app)), (Some((placed(), TalkCause::Script)), 0));
    }

    /// The wait ends: after the tunable's time, at once when their place is not in the region or they are hidden.
    #[test]
    fn someone_who_never_comes_is_given_up() {
        let updates = |app: &mut App| {
            force(app, "clerk");
            (0..100).take_while(|_| { app.update(); waiting(app) > 0 }).count()
        };
        // The first frame starts the wait; a frame is half a second.
        assert_eq!(updates(&mut arriving("Room")), 20);
        let mut app = arriving("Room");
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let wait = t.id(GREETING_WAIT_S.name()).expect("registered by `add`");
        t.set_text(wait, "2").expect("in range");
        app.update();
        assert_eq!(updates(&mut app), 4, "the tunable's");
        assert_eq!(updates(&mut arriving("Elsewhere")), 0);
        let mut app = arriving("Room");
        app.world_mut().resource_mut::<Rpg>().run_console("\"clerk\"->Disable", None, &NoSheets).unwrap();
        assert_eq!(updates(&mut app), 0, "hidden");
    }

    /// A save during a script's talk names who talks, then who waits; an ordinary talk is not one. The load closes the old
    /// window, whose end does not take the speaker's entry: they talk again.
    #[test]
    fn a_load_opens_the_talk_a_save_was_made_in() {
        let (mut app, ..) = with_bodies();
        request(&mut app, GUARD, PlayerId::HOST, TalkCause::Activate);
        assert_eq!(unheard_greetings(app.world()), []);
        close(&mut app);
        for who in ["clerk", "guard"] {
            force(&mut app, who);
        }
        app.update();
        force(&mut app, "clerk");
        assert_eq!(talking(&app), Some((CLERK, TalkCause::Script)));
        let saved = unheard_greetings(app.world());
        assert_eq!(saved, [CLERK, GUARD]);

        app.world_mut().resource_mut::<ScreenStackRes>().0.clear(sf_ui::Layer::Menu);
        restore_greetings(app.world_mut(), saved);
        assert_eq!((talking(&app), waiting(&app)), (None, 2));
        app.update();
        assert_eq!((talking(&app), waiting(&app)), (Some((CLERK, TalkCause::Script)), 1));
        close(&mut app);
        assert_eq!(unheard_greetings(app.world()), [GUARD], "heard to the end");
    }

    /// A message box or a menu on screen: the talk opens once it is gone.
    #[test]
    fn a_scripts_talk_waits_for_a_box_and_a_menu() {
        for screen in ["sf.message_box", "journal"] {
            let (mut app, ..) = with_bodies();
            app.world_mut().resource_mut::<ScreenStackRes>().0.push(&mw_boot_bevy::ui_screens::screens(), screen).unwrap();
            force(&mut app, "clerk");
            app.update();
            app.update();
            assert_eq!((talking(&app), waiting(&app)), (None, 1), "{screen}");
            app.world_mut().resource_mut::<ScreenStackRes>().0.close(screen);
            app.update();
            assert_eq!(talking(&app), Some((CLERK, TalkCause::Script)), "{screen}");
        }
    }

    /// Someone dead (also one who died while waiting) or not here never talks, and holds nobody else up.
    #[test]
    fn the_dead_and_the_absent_say_nothing() {
        let (mut app, guard, clerk) = with_bodies();
        app.world_mut().entity_mut(guard).insert(Dead);
        force(&mut app, "guard");
        force(&mut app, "clerk");
        app.update();
        assert_eq!(talking(&app), Some((CLERK, TalkCause::Script)), "the guard is dead, the clerk not held up, not a frame");
        force(&mut app, "clerk");
        app.world_mut().entity_mut(clerk).insert(Dead);
        close(&mut app);
        app.update();
        assert_eq!((talking(&app), waiting(&app)), (None, 0), "died while waiting");

        let mut app = synthetic();
        force(&mut app, "clerk");
        app.update();
        assert_eq!((talking(&app), waiting(&app)), (None, 0), "no body: the cell is not loaded");
    }

    /// An arrest and a script in the same frame: the arrest talks first, the script's person after it.
    #[test]
    fn an_arrest_goes_before_a_scripts_talk() {
        let (mut app, ..) = with_bodies();
        force(&mut app, "clerk");
        request(&mut app, GUARD, PlayerId::HOST, TalkCause::Arrest);
        assert_eq!(talking(&app), Some((GUARD, TalkCause::Arrest)));
        close(&mut app);
        app.update();
        assert_eq!(talking(&app), Some((CLERK, TalkCause::Script)));
    }

    /// The whole way from the game's start scripts: one that says it a single time opens the talk.
    #[test]
    fn a_start_script_opens_a_talk() {
        let mut db = records();
        let src = db.add_source("scripts", &[]);
        let text = "Begin dq_hail\n\"clerk\"->ForceGreeting\nStopScript dq_hail\nEnd\n";
        db.define(src, id("dq_hail"), Script { id: "dq_hail".into(), text: text.into(), ..Default::default() }).unwrap();
        db.define(src, id("0"), StartScript { id: "0".into(), script: "dq_hail".into(), ..Default::default() }).unwrap();
        let mut rpg = Rpg::new(Arc::new(db)).unwrap();
        assert!(rpg.add_actor(CLERK, &id("clerk"), "Balmora"));
        let mut scripts = GlobalScripts::new_game(&mut rpg);
        let mut app = app(rpg);
        app.finish();
        body(&mut app, CLERK);
        for _ in 0..3 {
            scripts.tick(&mut app.world_mut().resource_mut::<Rpg>(), &NoSheets);
        }
        app.update();
        assert_eq!(talking(&app), Some((CLERK, TalkCause::Script)));
    }

    /// The first NPC of class Guard placed in Seyda Neen's exterior cells (by record id), past the chargen guards (their
    /// own scripted lines).
    fn seyda_neen_guard(db: &RecordDb) -> Option<String> {
        let mut guards: Vec<String> = db
            .iter::<Cell>()
            .filter(|(_, c)| !c.is_interior() && c.name.eq_ignore_ascii_case("Seyda Neen"))
            .flat_map(|(_, c)| c.references.values())
            .filter(|r| r.deleted != Some(true))
            .filter(|r| db.get::<Npc>(&RecordId::new(&r.id)).is_some_and(|n| n.class.eq_ignore_ascii_case("guard")))
            .map(|r| r.id.to_ascii_lowercase())
            .filter(|id| !id.starts_with("chargen"))
            .collect();
        guards.sort();
        guards.into_iter().next()
    }

    /// The real host (stats, crime hooks) after a conversation with a Seyda Neen guard opened for `cause`, the player
    /// with `bounty` and `gold`.
    fn arrested(db: &Arc<RecordDb>, guard: &str, bounty: f32, gold: u32, cause: TalkCause) -> App {
        let table = Arc::new(MwTable::from_db(db).unwrap());
        let (gmst, _) = MwGmst::from_db(db);
        let rules = openmw_rules(&table, &gmst);
        let stats = MwStats { table: table.clone(), gmst, db: db.clone() };
        let mut ops = stats.player_ops(None);
        ops.push(StatOp::CounterSet { stat: table.idx.bounty, value: bounty });
        let pc = Inputs { is_player: true, ..Inputs::default() };
        let player = mw_stats::new_sheet(&table, &rules, StatOwner::Player(HOST_KEY), &pc, &ops).0;
        let mut rpg = Rpg::new(db.clone()).unwrap();
        rpg.skip_chargen(); // as a new game does (dialogue::add): the chargen lines are off
        assert!(rpg.add_actor(GUARD, &id(guard), "Seyda Neen"));
        if gold > 0 {
            rpg.state.pc.loadout.add(id(GOLD), gold, sf_rpg::Attrs::new()).unwrap();
        }
        let mut app = app(rpg);
        crime_hooks::add(&mut app);
        app.init_resource::<Calls>().add_systems(Update, collect_calls.after(crime_hooks::send_crime_hooks));
        app.add_plugins(SfStatsPlugin)
            .insert_resource(StatTableRes(Arc::new(table.table.clone())))
            .insert_resource(StatRules(Arc::new(rules)))
            .insert_resource(stats);
        app.world_mut().spawn(Stats::new(StatOwner::Player(HOST_KEY), player, pc));
        app.finish();
        app.update();
        request(&mut app, GUARD, PlayerId::HOST, cause);
        assert_eq!(app.world().resource::<ActiveTalk>().cause, cause);
        app
    }

    /// The greeting a Seyda Neen guard opens with for `cause` (no gold): its text and which of `Alarmed` (a pursuit
    /// arrest) and `PcCrimeLevel` (a crime line) its filters read.
    fn greeting_for(db: &Arc<RecordDb>, guard: &str, bounty: f32, cause: TalkCause) -> (String, bool, bool) {
        let app = arrested(db, guard, bounty, 0, cause);
        let active = app.world().resource::<ActiveTalk>();
        let shown = active.talk.session.history().first().expect("the guard greets").clone();
        let info = db.get::<DialogueInfo>(&shown.response).expect("the greeting is an INFO");
        let reads = |function| info.filters.iter().any(|f| f.filter_type == FilterType::Function && f.function == function);
        (shown.text, reads(FilterFunction::Alarmed), reads(FilterFunction::PcCrimeLevel))
    }

    /// Every crime script call the host sent.
    #[derive(Resource, Default)]
    struct Calls(Vec<crime_hooks::MwCrimeScriptCall>);

    fn collect_calls(mut calls: MessageReader<crime_hooks::MwCrimeScriptCall>, mut seen: ResMut<Calls>) {
        seen.0.extend(calls.read().cloned());
    }

    /// The real install's records, or `None` (the test skips).
    fn install_db() -> Option<Arc<RecordDb>> {
        let Ok((install, _)) = MorrowindInstall::detect(None) else {
            eprintln!("no Morrowind install detected; skipping");
            return None;
        };
        let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
        Some(Arc::new(mw_records::load(&vfs, &install.game_files()).unwrap().db))
    }

    /// DQ-15d reachability (real install, skips without): a Seyda Neen guard arrests a player with bounty
    /// `iCrimeThreshold + 1` and gold to spare; his pursuit greeting (`Alarmed`, `PCHasCrimeGold` 1) offers a choice;
    /// picking the pay choice runs its result script: the whole bounty in gold leaves the inventory and one
    /// `MwCrimeScriptCall { PayFine }` from this guard to this player goes to crime. Crime's `run_crime_script` then
    /// zeroes the bounty in the arrest's jurisdiction (LW14).
    #[test]
    fn a_wanted_players_pay_fine_choice_reaches_crime() {
        let Some(db) = install_db() else { return };
        let guard = seyda_neen_guard(&db).expect("a guard placed in Seyda Neen");
        let threshold = MwCrimeGmst::from_db(&db).crime_threshold;
        let bounty = u32::try_from(threshold + 1).unwrap();
        let gold = 5000;
        #[allow(clippy::cast_precision_loss)] // a GMST bounty, far below 2^24
        let mut app = arrested(&db, &guard, bounty as f32, gold, TalkCause::Arrest);
        let has_gold = app.world().resource::<Rpg>().state.globals.get(&id("PCHasCrimeGold")).copied();
        assert_eq!(has_gold, Some(1.0), "the greeting's filters saw PCHasCrimeGold 1");
        let first = app.world().resource::<ActiveTalk>().talk.session.history().first().unwrap().response.clone();
        let filters = &db.get::<DialogueInfo>(&first).unwrap().filters;
        assert!(filters.iter().any(|f| f.function == FilterFunction::Alarmed), "the pursuit line: {filters:?}");
        let (screen, greeting, choices) = {
            let active = app.world().resource::<ActiveTalk>();
            let SessionState::Choosing(choices) = active.talk.session.state() else {
                panic!("the arrest greeting offers a choice: {:?}", active.talk.session.history())
            };
            let greeting = active.talk.session.history().first().unwrap().text.clone();
            (active.screen, greeting, choices.clone())
        };
        eprintln!("{guard}: {greeting:?}; choices {:?}", choices.iter().map(|c| (&c.label, c.value)).collect::<Vec<_>>());
        let before = app.world().resource::<Rpg>().state.pc.loadout.count(&id(GOLD)); // the new game's gold + ours
        let pay = choices.iter().find(|c| c.label.to_ascii_lowercase().contains("pay")).expect("a pay choice");
        app.world_mut().write_message(DialogueRequestEvent { screen, request: DialogueRequest::Choose(pay.value) });
        for _ in 0..3 {
            app.update();
        }
        let calls: Vec<_> = app.world().resource::<Calls>().0.iter().map(|c| (c.player, c.speaker, c.script)).collect();
        assert_eq!(calls, [(PlayerId::HOST, Some(GUARD), crime_hooks::MwCrimeScript::PayFine)], "one PayFine to crime");
        let left = app.world().resource::<Rpg>().state.pc.loadout.count(&id(GOLD));
        assert_eq!(left, before - u64::from(bounty), "the guard's result script took the bounty in gold");
        assert!(app.world().contains_resource::<ActiveTalk>(), "the guard's answer stays readable");
    }

    /// Real install (skips without), a Seyda Neen guard and a player with bounty `iCrimeThreshold + 1`: crime's arrest
    /// request opens his window on a pursuit arrest line (`Alarmed`); the player walking up to him instead gets the
    /// "turned yourself in" line (`PcCrimeLevel`, not `Alarmed`); a clean player gets his ordinary greeting.
    #[test]
    fn a_wanted_players_arrest_greets_with_the_guards_crime_line() {
        let Some(db) = install_db() else { return };
        let guard = seyda_neen_guard(&db).expect("a guard placed in Seyda Neen");
        let threshold = MwCrimeGmst::from_db(&db).crime_threshold;
        #[allow(clippy::cast_precision_loss)] // a GMST bounty, far below 2^24
        let bounty = (threshold + 1) as f32;
        let pursued = greeting_for(&db, &guard, bounty, TalkCause::Arrest);
        let turned_in = greeting_for(&db, &guard, bounty, TalkCause::Activate);
        let clean = greeting_for(&db, &guard, 0.0, TalkCause::Activate);
        eprintln!("{guard}, iCrimeThreshold {threshold}: pursued {pursued:?}; turned in {turned_in:?}; clean {clean:?}");
        assert!(pursued.1, "an arrest greets with the pursuit line (Alarmed)");
        assert!(!turned_in.1 && turned_in.2, "walking up to him: the turn-in line (PcCrimeLevel, not Alarmed)");
        assert!(!clean.1 && !clean.2, "a clean player gets the ordinary greeting");
    }
}
