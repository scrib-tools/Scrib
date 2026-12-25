//! The windows of playing together, both the engine's window of rows: "Join a game" over the main menu (the open games on this
//! network, the hosts one was at before, a line for an address) and "Play together" over the pause menu (who is here; open, close
//! or leave the game). Their entries: `menu.rs` ([`WithOthers`]) and `records/ui.ron`.

use bevy::prelude::*;
use sf_app_bevy::AppPhase;
use sf_app_bevy::bevy_state::prelude::in_state;
use sf_menu_bevy::leave::ToFrontEnd;
use sf_menu_bevy::pause::PauseMenuSystems;
use sf_net::PlayerId;
use sf_net::wire::tidy_name;
use sf_net_bevy::{NearGames, Person, Session, look_away, look_near, own_address};
use sf_save_bevy::SaveSession;
use sf_ui::Localizer;
use sf_ui_bevy::UiLocalizer;
use sf_ui_screens::{
    MainMenuEvent, PauseChoice, PauseMenuEvent, ScreenSystems, SheetField, SheetRow, SheetRowChosen, SheetScreen, SheetScreenModel, SheetSectionView, SheetTyped,
};

use super::{Meeting, PORT, Together, address_of, near, open, say_in};
use crate::menu::{JOIN, MAIN, Screens, WithOthers, new_game};

/// The screen records of the two windows; the first is called as its entry.
const GAMES: &str = JOIN;
const OTHERS: &str = "together"; // content: code (the screen this module fills)

/// What a row of [`OTHERS`] does.
const LET: &str = "let"; // content: code (the row this module carries out)
const CLOSE: &str = "close"; // content: code (as above)
const LEAVE: &str = "leave"; // content: code (as above)

/// On the window "Join a game".
#[derive(Component, Default)]
struct GamesWindow {
    /// Why it did not work the last time.
    note: Option<String>,
}

/// On the window "Play together".
#[derive(Component)]
struct OthersWindow;

pub(super) fn add(app: &mut App) {
    app.insert_resource(WithOthers)
        .add_message::<MainMenuEvent>()
        .add_observer(|_: On<Remove<GamesWindow>>, mut commands: Commands| commands.queue(look_away))
        .add_systems(Update, (chosen, again, picked, list).chain().before(ScreenSystems::Spawn).run_if(in_state(AppPhase::Frontend)))
        .add_systems(Update, asked.in_set(PauseMenuSystems::Answer))
        .add_systems(Update, (done, who).chain().before(ScreenSystems::Spawn).run_if(any_with_component::<OthersWindow>));
}

fn open_games(screens: &mut Screens, note: Option<String>) {
    screens.open(GAMES, (SheetScreen::default(), GamesWindow { note }));
    screens.commands.queue(|world: &mut World| {
        if let Err(e) = look_near(world, near()) {
            warn!("no look for games near by: {e}");
        }
    });
}

fn chosen(mut choices: MessageReader<MainMenuEvent>, mut screens: Screens) {
    if choices.read().any(|c| c.id == JOIN) {
        open_games(&mut screens, None);
    }
}

/// The host said no, or nobody answered: back at the window, which says so.
fn again(mut together: ResMut<Together>, mut screens: Screens) {
    if together.note.is_some() && screens.stack.0.is_open(MAIN) {
        let note = together.note.take();
        open_games(&mut screens, note);
    }
}

/// A row or what was typed: to that game.
fn picked(mut rows: MessageReader<SheetRowChosen>, mut typed: MessageReader<SheetTyped>, mut commands: Commands) {
    let row = rows.read().filter(|r| r.screen.as_str() == GAMES).last().and_then(|r| r.key.split_once(' ')).map(|(_, address)| address.to_owned());
    let typed = typed.read().filter(|t| t.screen.as_str() == GAMES).last().map(|t| t.text.clone());
    if let Some(address) = row.or(typed) {
        commands.queue(move |world: &mut World| go(world, address));
    }
}

fn go(world: &mut World, address: String) {
    world.resource_mut::<Together>().address.clone_from(&address);
    if address_of(&address).is_none() {
        let note = say_in(&world.resource::<UiLocalizer>().0, "net-no-address", &[("address", &address)]);
        for mut window in world.query::<&mut GamesWindow>().iter_mut(world) {
            window.note = Some(note.clone());
        }
        return;
    }
    let mut together = world.resource_mut::<Together>();
    together.next = Some(Meeting::Join(address));
    together.from_menu = true;
    new_game(world);
}

fn list(games: Res<NearGames>, together: Res<Together>, strings: Res<UiLocalizer>, mut windows: Query<(Ref<GamesWindow>, &mut SheetScreen)>) {
    for (window, mut screen) in &mut windows {
        if !window.is_changed() && !games.is_changed() {
            continue;
        }
        let say = |key: &str, told: &[(&'static str, &str)]| say_in(&strings.0, key, told);
        let near = games.0.iter().map(|game| {
            let (notice, address) = (&game.notice, game.address.to_string());
            SheetRow {
                name: notice.name.clone(),
                value: say("join-here", &[("here", &notice.here.to_string()), ("most", &notice.most.to_string())]),
                detail: format!("{}\n{address}", say("join-level", &[("level", &notice.level)])),
                key: format!("near {address}"),
                muted: notice.here >= notice.most,
                ..SheetRow::default()
            }
        });
        let before = together.before.iter().map(|address| SheetRow { name: address.clone(), key: format!("before {address}"), ..SheetRow::default() });
        let sections = [("join-near", near.collect::<Vec<_>>()), ("join-before", before.collect())];
        let sections = sections.into_iter().filter(|(_, rows)| !rows.is_empty()).map(|(title, rows)| SheetSectionView { title: say(title, &[]), rows });
        let about = window.note.clone().unwrap_or_else(|| say(if games.0.is_empty() { "join-looking" } else { "join-about" }, &[]));
        let field = SheetField { label: say("join-field", &[]), button: say("join-go", &[]), value: together.address.clone() };
        let model = SheetScreenModel { heading: say("join-title", &[]), about, columns: vec![sections.collect()], field: Some(field) };
        // The list grows and shrinks under the focus: it stays on its game.
        let at = screen.focused().map(|row| row.key.clone());
        screen.model = model;
        if let Some(key) = at {
            screen.focus_key(&key);
        }
    }
}

fn asked(mut choices: MessageReader<PauseMenuEvent>, mut screens: Screens) {
    if choices.read().any(|c| c.choice == PauseChoice::Others) {
        screens.open(OTHERS, (SheetScreen::default(), OthersWindow));
    }
}

/// Who is here, and what one can do about it.
fn who(session: Res<Session>, together: Res<Together>, strings: Res<UiLocalizer>, people: Query<&Person>, mut windows: Query<&mut SheetScreen, With<OthersWindow>>) {
    let l: &Localizer = &strings.0;
    let say = |key: &str| say_in(l, key, &[]);
    let me = if let Session::Joined(me) = *session { me } else { PlayerId::HOST };
    let mut here: Vec<_> = people.iter().map(|p| (p.player.index(), p.name.clone(), String::new())).collect();
    here.push((me.index(), tidy_name(&together.who.name, me), say("together-you")));
    here.sort();
    let here = here.into_iter().map(|(_, name, value)| SheetRow { name, value, ..SheetRow::default() }).collect();
    let (about, act) = match *session {
        Session::Alone => (say("together-alone"), (LET, "together-let", None)),
        Session::Hosting => {
            let port = together.port.to_string();
            let about = match together.at {
                Some(at) => say_in(l, "together-open", &[("address", &if together.port == PORT { at.to_string() } else { format!("{at}:{port}") })]),
                None => say_in(l, "together-open-unknown", &[("port", &port)]),
            };
            (about, (CLOSE, "together-close", Some("together-close-about")))
        }
        Session::Joining => (say("together-joining"), (LEAVE, "together-leave", None)),
        Session::Joined(_) => (say("together-visit"), (LEAVE, "together-leave", Some("together-leave-about"))),
    };
    let (key, name, detail) = act;
    let act = SheetRow { name: say(name), detail: detail.map(say).unwrap_or_default(), key: key.into(), ..SheetRow::default() };
    let sections = vec![SheetSectionView { title: String::new(), rows: vec![act] }, SheetSectionView { title: say("together-here"), rows: here }];
    let model = SheetScreenModel { heading: say("together-title"), about, columns: vec![sections], field: None };
    for mut screen in windows.iter_mut().filter(|s| s.model != model) {
        screen.model = model.clone();
    }
}

fn done(mut rows: MessageReader<SheetRowChosen>, mut commands: Commands) {
    for row in rows.read().filter(|r| r.screen.as_str() == OTHERS) {
        match row.key.as_str() {
            // The usual port, so that an address alone is enough; else any free one.
            LET => commands.queue(|world: &mut World| open(world, &[PORT, 0], "net-no-network")),
            CLOSE => commands.queue(sf_net_bevy::leave),
            LEAVE => commands.queue(out),
            _ => {}
        }
    }
}

/// Out of somebody else's game: to the main menu, where there is one.
fn out(world: &mut World) {
    if !world.contains_resource::<SaveSession>() {
        sf_net_bevy::leave(world);
    } else if let Err(e) = world.run_system_cached(|mut front: ToFrontEnd| front.go()) {
        error!("no way to the main menu: {e}");
    }
}
