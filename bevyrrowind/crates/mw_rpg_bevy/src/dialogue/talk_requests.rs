//! Conversations other systems ask for (DQ-15c; `bevyrrowind/docs/specs/dialogue-crime-hooks.md` "Arrest
//! hand-off"): a [`TalkRequest`] opens the dialogue window as activation does (`open_dialogue`), so a
//! pursuing guard's greeting is the ordinary selection and Morrowind's guard greetings (filters on
//! `PcCrimeLevel` and the arrest globals, `crime_hooks`) are the arrest screen. A request the host cannot
//! honour (a conversation or a menu already up, a speaker it does not know, a player other than the host:
//! `Rpg::open` talks for the host only) is answered at once with [`TalkClosed`] `opened: false`; an opened
//! one gets its `TalkClosed { opened: true, cause }` from `end_closed_talk`, the one close point, so crime
//! sees an arrest the player walked away from. `OpenMW` pushes the dialogue window on the guard the same way
//! (`mwmechanics/aipursue.cpp` 30-79 at 4e718b50). Dialogue never touches crime's `ArrestSession`.

use bevy_app::App;
use bevy_ecs::prelude::*;
use sf_rpg::PlayerId;
use sf_rpg::talk::{TalkClosed, TalkRequest};
use sf_ui_bevy::{ScreenStackRes, UiRegistryRes};

use super::{ActiveTalk, DialogueSheets, Rpg, menu_open, open_dialogue};

/// Opens the windows other systems asked for, in order; the first that opens makes the rest busy.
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
) {
    let mut busy = active.is_some();
    for req in requests.read() {
        let free = !busy && !menu_open(&stack) && req.player == PlayerId::HOST && rpg.knows_actor(req.speaker);
        if free && open_dialogue(&mut commands, &mut rpg, &mut stack, &registry, req.speaker, &sheets, req.cause) {
            busy = true;
        } else {
            closed.write(req.refused());
        }
    }
}

/// The two messages (the system runs in the host's activation chain, `dialogue::add`).
pub(super) fn add(app: &mut App) {
    app.add_message::<TalkRequest>().add_message::<TalkClosed>();
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bevy_app::{App, Update};
    use mw_crime::MwCrimeGmst;
    use mw_game_core::player::HOST_KEY;
    use mw_install::MorrowindInstall;
    use mw_stats::{MwGmst, MwTable, openmw_rules};
    use sf_records::{RecordDb, RecordId};
    use sf_rpg::ActorKey;
    use sf_rpg::talk::TalkCause;
    use sf_stats_bevy::sf_stats::{Inputs, StatOp, StatOwner};
    use sf_stats_bevy::{SfStatsPlugin, StatRules, StatTableRes, Stats};
    use tes3::esp::{Cell, Dialogue, DialogueInfo, DialogueType2, FilterFunction, FilterType, Npc};

    use super::super::{DialogueClose, DialogueRequestEvent, add_ui_router, close_dialogue, end_closed_talk, host_dialogue, id, registry};
    use super::*;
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
            .insert_resource(UiRegistryRes(registry()))
            .init_resource::<ScreenStackRes>()
            .init_resource::<Closed>()
            .add_systems(Update, (talk_on_request, host_dialogue, end_closed_talk, collect).chain());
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

    /// The first NPC of class Guard placed in Seyda Neen's exterior cells (by record id).
    fn seyda_neen_guard(db: &RecordDb) -> Option<String> {
        let mut guards: Vec<String> = db
            .iter::<Cell>()
            .filter(|(_, c)| !c.is_interior() && c.name.eq_ignore_ascii_case("Seyda Neen"))
            .flat_map(|(_, c)| c.references.values())
            .filter(|r| r.deleted != Some(true))
            .filter(|r| db.get::<Npc>(&RecordId::new(&r.id)).is_some_and(|n| n.class.eq_ignore_ascii_case("guard")))
            .map(|r| r.id.to_ascii_lowercase())
            .collect();
        guards.sort();
        guards.into_iter().next()
    }

    /// The greeting the real host picks when crime asks a Seyda Neen guard to arrest a player with `bounty`: the
    /// INFO's text and whether one of its filters reads `PcCrimeLevel`.
    fn arrest_greeting(db: &Arc<RecordDb>, guard: &str, bounty: f32) -> (String, bool) {
        let table = Arc::new(MwTable::from_db(db).unwrap());
        let (gmst, _) = MwGmst::from_db(db);
        let rules = openmw_rules(&table, &gmst);
        let stats = MwStats { table: table.clone(), gmst, db: db.clone() };
        let mut ops = stats.player_ops();
        ops.push(StatOp::CounterSet { stat: table.idx.bounty, value: bounty });
        let pc = Inputs { is_player: true, ..Inputs::default() };
        let player = mw_stats::new_sheet(&table, &rules, StatOwner::Player(HOST_KEY), &pc, &ops).0;
        let mut rpg = Rpg::new(db.clone()).unwrap();
        assert!(rpg.add_actor(GUARD, &id(guard), "Seyda Neen"));
        let mut app = app(rpg);
        app.add_plugins(SfStatsPlugin)
            .insert_resource(StatTableRes(Arc::new(table.table.clone())))
            .insert_resource(StatRules(Arc::new(rules)))
            .insert_resource(stats);
        app.world_mut().spawn(Stats::new(StatOwner::Player(HOST_KEY), player, pc));
        app.finish();
        app.update();
        request(&mut app, GUARD, PlayerId::HOST, TalkCause::Arrest);
        let active = app.world().resource::<ActiveTalk>();
        assert_eq!(active.cause, TalkCause::Arrest);
        let shown = active.talk.session.history().first().expect("the guard greets").clone();
        let info = db.get::<DialogueInfo>(&shown.response).expect("the greeting is an INFO");
        let reads_crime = info.filters.iter().any(|f| f.filter_type == FilterType::Function && f.function == FilterFunction::PcCrimeLevel);
        (shown.text, reads_crime)
    }

    /// Real install (skips without): crime's arrest request on a Seyda Neen guard with the player's bounty over
    /// `iCrimeThreshold` opens his window on a greeting whose filters read `PcCrimeLevel`; with bounty 0 his
    /// ordinary greeting, another INFO.
    #[test]
    fn a_wanted_players_arrest_greets_with_the_guards_crime_line() {
        let Ok((install, _)) = MorrowindInstall::detect(None) else {
            eprintln!("no Morrowind install detected; skipping");
            return;
        };
        let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
        let db = Arc::new(mw_records::load(&vfs, &install.game_files()).unwrap().db);
        let guard = seyda_neen_guard(&db).expect("a guard placed in Seyda Neen");
        let threshold = MwCrimeGmst::from_db(&db).crime_threshold;
        #[allow(clippy::cast_precision_loss)] // a GMST bounty, far below 2^24
        let wanted = arrest_greeting(&db, &guard, (threshold + 1) as f32);
        let clean = arrest_greeting(&db, &guard, 0.0);
        eprintln!("{guard}, iCrimeThreshold {threshold}: wanted {wanted:?}; clean {clean:?}");
        assert!(wanted.1, "the arrest greeting reads PcCrimeLevel");
        assert_ne!(wanted.0, clean.0, "a clean player gets the ordinary greeting");
        assert!(!clean.1, "the ordinary greeting is not a crime line");
    }
}
