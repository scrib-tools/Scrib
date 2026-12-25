//! Two of the sample in one process, over 127.0.0.1.

use sf_action_bevy::ActionCharacter;
use sf_combat_bevy::Combatant;
use sf_net::{MAX_PLAYERS, PlayerKey};
use sf_net_bevy::{Person, Session};
use sf_sample::net::{Meeting, Together, key};
use sf_ui_bevy::Toasts;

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
    let source = include_str!("../../src/net.rs");
    let content = Content::load("together").expect("the level loads");
    let keys: Vec<_> = source.split('"').filter(|s| s.starts_with("net-") && !s.contains(' ')).collect();
    assert!(keys.len() > 20, "{keys:?}");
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
