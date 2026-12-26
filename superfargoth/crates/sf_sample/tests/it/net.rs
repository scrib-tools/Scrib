//! Two of the sample in one process, over 127.0.0.1.

use sf_action_bevy::ActionCharacter;
use sf_anim_bevy::Animator;
use sf_combat_bevy::Combatant;
use sf_controller::MoverMode;
use sf_net::{MAX_PLAYERS, PlayerKey};
use sf_net_bevy::{Person, Session};
use sf_sample::net::{Meeting, Together, key};
use sf_app_bevy::AppPhase;
use sf_save_bevy::SaveConfig;
use sf_ui_bevy::Toasts;
use sf_ui_screens::{MainMenuScreen, NameTag, PauseChoice, PauseMenuScreen, SheetScreen, SheetTyped};

use super::save::files;
use super::*;

impl Run {
    fn together(meeting: Meeting, name: &str, key: u128) -> Self {
        Self::with(&Content::load("together").expect("the level loads"), meeting, name, key)
    }

    fn with(from: &Content, meeting: Meeting, name: &str, key: u128) -> Self {
        let together = Together::new(from, meeting, name, PlayerKey(key)).expect("a level");
        Self::built(Content::load("together").expect("the level loads"), None, false, |app| _ = app.add_plugins(together))
    }

    /// Everybody else, where they are drawn.
    fn others(&mut self) -> Vec<(String, Vec3)> {
        let mut q = self.app.world_mut().query::<(&Person, &Transform)>();
        q.iter(self.app.world()).map(|(p, t)| (p.name.clone(), t.translation)).collect()
    }

    fn session(&self) -> Session {
        *self.app.world().resource::<Session>()
    }

    fn messages(&self) -> Vec<String> {
        self.app.world().resource::<Toasts>().queue().visible().iter().map(|t| t.text.clone()).collect()
    }
}

fn both(a: &mut Run, b: &mut Run, frames: u32) {
    for _ in 0..frames {
        a.frames(1);
        b.frames(1);
    }
}

/// Whoever stands next to one has a name to show, and nobody else has.
fn name_tags(run: &mut Run) -> Vec<String> {
    run.app.world_mut().query::<&NameTag>().iter(run.app.world()).map(|t| t.text.clone()).collect()
}

/// The test's own port, so that nothing on this machine is in the way: ports 0 are any free one, and nobody learns which.
fn free_port() -> u16 {
    std::net::UdpSocket::bind("0.0.0.0:0").and_then(|s| s.local_addr()).expect("a network").port()
}

#[test]
fn two_walk_in_one_yard_and_who_comes_back_is_where_they_were() {
    let port = free_port();
    let there = || Meeting::Join(format!("127.0.0.1:{port}"));
    let mut ann = Run::together(Meeting::Host(port), "Ann", 1);
    let mut ben = Run::together(there(), "Ben", 2);
    both(&mut ann, &mut ben, 60);
    assert!(matches!(ben.session(), Session::Joined(_)), "{:?} {:?}", ben.session(), ben.messages());
    assert!(ann.messages().contains(&"Ben is here.".to_owned()), "{:?}", ann.messages());
    assert!(ben.messages().contains(&"You are in the game.".to_owned()), "{:?}", ben.messages());
    assert_eq!((name_tags(&mut ann), name_tags(&mut ben)), (vec!["Ben".to_owned()], vec!["Ann".to_owned()]), "names over heads");
    let start = ben.feet();
    assert!((start.x - 1.5).abs() < 0.1 && (start.z - 8.0).abs() < 0.1, "Ben starts at {start}");

    // Ben runs ahead and jumps once; Ann stands, and sees it.
    ben.key(KeyCode::KeyW, true);
    both(&mut ann, &mut ben, 40);
    ben.key(KeyCode::Space, true);
    let mut top = 0.0_f32;
    for _ in 0..60 {
        both(&mut ann, &mut ben, 1);
        top = top.max(ann.others()[0].1.y);
    }
    ben.key(KeyCode::Space, false);
    ben.key(KeyCode::KeyW, false);
    both(&mut ann, &mut ben, 90);
    let gone = ben.feet();
    assert!(gone.distance(start) > 3.0, "Ben is at {gone}");
    assert!(top > 0.3, "Ann saw no jump: {top}");
    let seen = ann.others();
    assert_eq!((seen.len(), seen[0].0.as_str()), (1, "Ben"));
    assert!(seen[0].1.distance(gone) < 0.12, "Ann sees Ben at {}, he is at {gone}", seen[0].1);
    let seen = ben.others();
    assert!(seen[0].0 == "Ann" && seen[0].1.distance(ann.feet()) < 0.05, "{seen:?} {}", ann.feet());

    drop(ben);
    ann.frames(5);
    assert!(ann.others().is_empty() && ann.messages().contains(&"Ben has left.".to_owned()), "{:?}", ann.messages());
    let mut ben = Run::together(there(), "Ben", 2);
    both(&mut ann, &mut ben, 60);
    assert!(ben.feet().distance(gone) < 0.15, "Ben is back at {}, was at {gone}", ben.feet());
}

impl Run {
    /// A number the game told the model's graph.
    fn graph_number(&self, model: Entity, name: &str) -> f32 {
        let animator = self.app.world().get::<Animator>(model).expect("animated");
        animator.instance.params.get(animator.asset.graph.param(name).expect("such a number"))[0]
    }

    /// Which clip's state it is in.
    fn graph_state(&self, model: Entity) -> String {
        let animator = self.app.world().get::<Animator>(model).expect("animated");
        let node = animator.asset.graph.node("body").expect("the graph's states");
        ["ground", "air", "water"][animator.instance.current_state(node).expect("a state")].to_owned()
    }

    /// The model the one other person wears.
    fn their_model(&mut self) -> Option<Entity> {
        let worn = self.worn();
        let world = self.app.world();
        worn.into_iter().find(|w| world.get::<ChildOf>(*w).is_some_and(|of| world.get::<Person>(of.parent()).is_some()))
    }
}

/// `walker` walks, jumps and stops; `watcher` sees their legs do it.
fn legs_follow(walker: &mut Run, watcher: &mut Run) {
    let model = watcher.their_model().expect("dressed");
    let still = |walker: &mut Run, watcher: &mut Run| {
        let (mut least, mut most) = (f32::MAX, f32::MIN);
        for _ in 0..60 {
            both(walker, watcher, 1);
            let apart = watcher.apart(model);
            (least, most) = (least.min(apart), most.max(apart));
            assert_eq!((watcher.graph_state(model).as_str(), watcher.graph_number(model, "air")), ("ground", 0.0));
        }
        (most - least, watcher.graph_number(model, "speed"))
    };
    let (swing, speed) = still(walker, watcher);
    assert!(swing < 0.05 && speed < 0.05, "at rest: {swing} m, {speed} m/s");

    walker.key(KeyCode::KeyW, true);
    both(walker, watcher, 40);
    let from = walker.feet();
    let (swing, speed) = still(walker, watcher);
    let own = from.distance(walker.feet());
    assert!(swing > 0.5 && (speed - own).abs() < 0.15 * own, "they go {own} m/s, seen: {swing} m, {speed} m/s");

    walker.key(KeyCode::Space, true);
    let mut flew = false;
    for _ in 0..60 {
        both(walker, watcher, 1);
        flew |= watcher.graph_state(model) == "air";
    }
    assert!(flew, "no jump seen");
    walker.key(KeyCode::Space, false);
    walker.key(KeyCode::KeyW, false);
    both(walker, watcher, 90);
    let (swing, speed) = still(walker, watcher);
    assert!(swing < 0.05 && speed < 0.05, "at rest again: {swing} m, {speed} m/s");
}

/// A host and a guest in `level`, each wearing a body that the other sees.
fn dressed(level: &str) -> (Run, Run) {
    let port = free_port();
    let open = |meeting, name: &str, key| {
        let content = Content::load(level).expect("the level loads");
        let together = Together::new(&content, meeting, name, PlayerKey(key)).expect("a level");
        Run::built(content, None, false, |app| {
            bodies::drawn(app);
            app.add_plugins(together);
        })
    };
    let mut ann = open(Meeting::Host(port), "Ann", 1);
    let mut ben = open(Meeting::Join(format!("127.0.0.1:{port}")), "Ben", 2);
    let begun = std::time::Instant::now();
    while ann.their_model().is_none() || ben.their_model().is_none() {
        assert!(begun.elapsed() < Duration::from_secs(120), "nobody was dressed");
        std::thread::sleep(Duration::from_millis(20));
        both(&mut ann, &mut ben, 1);
    }
    both(&mut ann, &mut ben, 90);
    (ann, ben)
}

/// `walker` goes into the deep water; `watcher` sees them swim there, not fall.
fn seen_swimming(walker: &mut Run, watcher: &mut Run) {
    let model = watcher.their_model().expect("dressed");
    assert_eq!(watcher.graph_state(model), "ground");
    walker.key(KeyCode::KeyW, true);
    let deep = (0..600).any(|_| {
        both(walker, watcher, 1);
        matches!(walker.body().loco.mode, MoverMode::Swim { .. }) && walker.feet().z < 6.0
    });
    walker.key(KeyCode::KeyW, false);
    assert!(deep, "no water at {}", walker.feet());
    both(walker, watcher, 60);
    for _ in 0..60 {
        both(walker, watcher, 1);
        assert_eq!((watcher.graph_state(model).as_str(), watcher.graph_number(model, "air")), ("water", 0.0));
    }
}

#[test]
fn each_sees_the_other_swim() {
    let (mut ann, mut ben) = dressed("pool");
    seen_swimming(&mut ann, &mut ben);
    seen_swimming(&mut ben, &mut ann);
}

/// On the host the other's body moves them, on the guest the host's poses do.
#[test]
fn each_sees_the_other_walk_jump_and_stand_as_a_body() {
    let (mut ann, mut ben) = dressed("together");
    legs_follow(&mut ben, &mut ann);
    legs_follow(&mut ann, &mut ben);

    drop(ben);
    ann.frames(5);
    assert_eq!(ann.worn().len(), 1, "who leaves takes their body along");
}

/// A screen takes the keys and the click, not the time: the others go on.
#[test]
fn no_screen_stops_a_game_with_others_in_it() {
    let mut ann = Run::together(Meeting::Host(free_port()), "Ann", 1);
    ann.frames(60);
    ann.tap(KeyCode::Escape);
    let there = ann.feet();
    ann.key(KeyCode::KeyW, true);
    ann.frames(30);
    assert!(!ann.app.world().resource::<Time<Virtual>>().is_paused());
    assert!(ann.feet().distance(there) < 0.05, "the menu has the keys");
    ann.key(KeyCode::KeyW, false);
    ann.tap(KeyCode::Escape);
    sf_net_bevy::leave(ann.app.world_mut());
    ann.tap(KeyCode::Escape);
    ann.frames(2);
    assert!(ann.app.world().resource::<Time<Virtual>>().is_paused(), "alone it waits as ever");
}

/// A swing would hurt on one machine only.
#[test]
fn nobody_swings_in_a_session() {
    let port = free_port();
    let mut ann = Run::together(Meeting::Host(port), "Ann", 1);
    let mut ben = Run::together(Meeting::Join(format!("127.0.0.1:{port}")), "Ben", 2);
    both(&mut ann, &mut ben, 60);
    ben.app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
    both(&mut ann, &mut ben, 30);
    for run in [&mut ann, &mut ben] {
        let mut all = run.app.world_mut().query::<(&Combatant, &ActionCharacter)>();
        assert!(all.iter(run.app.world()).all(|(c, _)| c.fight.swing.is_none()));
    }
}

/// With another mod one hears which, in words; nothing of a key is left in them.
#[test]
fn who_brings_another_mod_reads_which_one() {
    let folder = tempfile::tempdir().expect("a folder");
    std::fs::write(folder.path().join("mod.toml"), "id = \"teapots\"\nname = \"Teapots\"\nversion = \"1.0.0\"\n").expect("a file");
    let port = free_port();
    let mut ann = Run::together(Meeting::Host(port), "Ann", 1);
    let other = Content::load_mod(folder.path(), "together").expect("the mod loads");
    let mut ben = Run::with(&other, Meeting::Join(format!("127.0.0.1:{port}")), "Ben", 2);
    both(&mut ann, &mut ben, 60);
    assert_eq!(ben.session(), Session::Alone);
    let told = "Your mods are not the same as the host's: the host does not have teapots. Both need the same.";
    assert!(ben.messages().iter().any(|t| t == told), "{:?}", ben.messages());
}

/// Every refusal and every end is said in words of the file.
#[test]
fn every_word_the_session_says_is_in_the_file() {
    let source = [include_str!("../../src/net.rs"), include_str!("../../src/net/screens.rs")].concat();
    let content = Content::load("together").expect("the level loads");
    let keys: Vec<_> = source.split('"').filter(|s| ["net-", "join-", "together-"].iter().any(|p| s.starts_with(p)) && !s.contains(' ')).collect();
    assert!(keys.len() > 40, "{keys:?}");
    for key in keys {
        assert!(content.strings.has(key), "no words for {key}");
    }
}

#[test]
fn the_yard_has_a_start_for_everybody_and_a_player_keeps_their_key() {
    let content = Content::load("together").expect("the level loads");
    assert!(content.left_out.is_empty(), "{:?}", content.left_out);
    for n in 2..=MAX_PLAYERS {
        assert!(content.level.spawn(&format!("start-{n}")).is_some(), "start-{n}");
    }
    let folder = tempfile::tempdir().expect("a folder");
    let ann = key(folder.path(), "Ann");
    assert_eq!(ann, key(folder.path(), "Ann"));
    assert_ne!(ann, key(folder.path(), "Ben"));
}

impl Run {
    /// On the main menu of the first level, as the program starts without a word.
    fn at_front(folder: &std::path::Path, name: &str, key: u128) -> Self {
        let content = Content::load("start").expect("the level loads");
        let together = Together::new(&content, None, name, PlayerKey(key)).expect("a level").keeping_in(folder);
        let mut run = Self::built(content, Some(folder), true, |app| _ = app.add_plugins(together));
        run.app.world_mut().resource_mut::<SaveConfig>().background = false;
        run.frames(30);
        run
    }

    /// The open window of rows.
    fn sheet(&mut self) -> Option<SheetScreen> {
        let world = self.app.world_mut();
        world.query::<&SheetScreen>().iter(world).next().cloned()
    }

    fn rows(&mut self) -> Vec<String> {
        let sheet = self.sheet().expect("a window");
        sheet.model.columns.iter().flatten().flat_map(|s| &s.rows).map(|r| r.name.clone()).collect()
    }

    /// Down to the main menu's entry `id`, and in.
    fn choose(&mut self, id: &str) {
        let world = self.app.world_mut();
        let at = world.query::<&MainMenuScreen>().single(world).expect("the main menu").model.ids().iter().position(|i| i == id).expect("the entry");
        self.taps(&vec![KeyCode::ArrowDown; at]);
        self.tap(KeyCode::Enter);
    }

    /// The pause menu's window of who plays along.
    fn open_others(&mut self) {
        self.tap(KeyCode::Escape);
        let world = self.app.world_mut();
        let choices = world.query::<&PauseMenuScreen>().single(world).expect("the pause menu").model.choices();
        let at = choices.iter().position(|c| *c == PauseChoice::Others).expect("the entry");
        self.taps(&vec![KeyCode::ArrowDown; at]);
        self.tap(KeyCode::Enter);
        assert!(self.open("together"));
    }

    fn type_address(&mut self, text: &str) {
        let screen = "join".into();
        self.app.world_mut().write_message(SheetTyped { screen, text: text.into() });
        self.frames(3);
    }
}

/// The files below `folder` but the list of hosts.
fn saves(folder: &std::path::Path) -> Vec<String> {
    files(folder).iter().filter(|f| !f.ends_with("hosts.txt")).map(|f| f.display().to_string()).collect()
}

/// Both by the menus alone; the visit is not saved, and the way there is kept.
#[test]
fn one_opens_the_game_from_the_pause_and_the_other_joins_from_the_main_menu() {
    let (home, away) = (tempfile::tempdir().expect("a folder"), tempfile::tempdir().expect("a folder"));
    let mut ann = Run::at_front(home.path(), "Ann", 1);
    ann.choose("new");
    ann.open_others();
    assert_eq!(ann.rows(), ["Let others join", "Ann"]);
    ann.tap(KeyCode::Enter);
    assert_eq!((ann.session(), ann.rows()), (Session::Hosting, vec!["Close the game to others".to_owned(), "Ann".to_owned()]));
    let open = ann.messages().join(" ");
    let port: u16 = open.chars().filter(char::is_ascii_digit).collect::<String>().parse().expect("the port is said");

    let mut ben = Run::at_front(away.path(), "Ben", 2);
    ben.choose("join");
    assert!(ben.open("join") && ben.sheet().expect("the window").typing(), "nothing to choose: the address first");
    let address = format!("127.0.0.1:{port}");
    ben.type_address(&address);
    assert_eq!(ben.phase(), AppPhase::InGame);
    both(&mut ann, &mut ben, 60);
    assert!(matches!(ben.session(), Session::Joined(_)), "{:?} {:?}", ben.session(), ben.messages());
    assert_eq!(ann.rows(), ["Close the game to others", "Ann", "Ben"]);

    ben.open_others();
    assert_eq!(ben.rows(), ["Leave this game", "Ann", "Ben"]);
    ben.tap(KeyCode::Enter);
    both(&mut ann, &mut ben, 30);
    assert_eq!((ben.phase(), ben.session()), (AppPhase::Frontend, Session::Alone));
    assert!(ann.others().is_empty());
    assert_eq!(saves(away.path()), [""; 0], "the visit would be what Continue leads to");
    ben.choose("join");
    assert!(ben.rows().contains(&address), "{:?}", ben.rows());
    assert_eq!(std::fs::read_to_string(away.path().join("hosts.txt")).expect("kept"), format!("{address}\n"));

    // A game of one's own afterwards joins nobody and is saved as ever.
    // The menu is where it was left: on "Join a game", right under "New game".
    ben.taps(&[KeyCode::Escape, KeyCode::ArrowUp, KeyCode::Enter]);
    assert_eq!((ben.phase(), ben.session()), (AppPhase::InGame, Session::Alone));
    ben.tap(KeyCode::F5);
    ben.frames(10);
    assert_eq!(saves(away.path()).len(), 1);
}

/// Who gets no answer is back at the window, which says why; a word that is no address does not leave it.
#[test]
fn a_door_nobody_opens_leads_back_to_the_window() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut ben = Run::at_front(folder.path(), "Ben", 2);
    ben.choose("join");
    ben.type_address("no such place!");
    assert!(ben.phase() == AppPhase::Frontend && ben.sheet().expect("the window").model.about.contains("no such place!"));
    let nobody = format!("127.0.0.1:{}", free_port());
    ben.type_address(&nobody);
    assert_eq!(ben.phase(), AppPhase::InGame);
    let begun = std::time::Instant::now();
    while ben.phase() == AppPhase::InGame {
        assert!(begun.elapsed() < Duration::from_secs(60), "it waits for ever");
        ben.frames(1);
    }
    ben.frames(10);
    let sheet = ben.sheet().expect("the window");
    assert!(ben.open("join") && sheet.model.about.contains(&nobody), "{}", sheet.model.about);
    assert_eq!(sheet.model.field.expect("the line").value, nobody, "to be mended, not typed again");
}
