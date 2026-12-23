//! Which music when, as data (audio.md "Moods"): record kind [`MUSIC_KIND`], one per mood, says what it plays and when it
//! applies. Of the moods that apply and have something to play, the one of highest priority is wanted. Pure: the host says
//! what is true now ([`MusicFacts`]) and ticks.

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};

use crate::MusicPlayer;

/// Record kind of a mood; the record id is its name.
pub const MUSIC_KIND: &str = "sf.audio.music";

/// Registers the music kind.
///
/// # Errors
/// It is registered already.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<MusicMood>(MUSIC_KIND)
}

/// When a mood applies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MoodWhen {
    #[default]
    Always,
    /// Somebody fights the player, and a while after ([`MusicMoods::battle_hold_s`]).
    Fighting,
    /// The player is dead.
    Dead,
}

/// One mood of the music (record [`MUSIC_KIND`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MusicMood {
    /// Folders whose tracks it plays, whatever is in them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<String>,
    /// Single tracks, by path.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<String>,
    #[serde(default)]
    pub when: MoodWhen,
    /// Of the moods that apply the highest plays; of two alike the first by name.
    #[serde(default)]
    pub priority: i32,
    /// One track, then the next mood that applies: again only once this one stopped applying.
    #[serde(default)]
    pub once: bool,
}

/// What is true in the game now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MusicFacts {
    /// Somebody fights the player.
    pub fighting: bool,
    /// The player is dead.
    pub dead: bool,
}

/// The loaded moods and which of them is wanted.
#[derive(Clone, Debug)]
pub struct MusicMoods {
    /// Highest priority first.
    moods: Vec<(RecordId, MusicMood)>,
    since_fight_s: f32,
    /// The moods of a fight and of a death apply at all (`audio.music.battle`).
    pub battle: bool,
    /// How long [`MoodWhen::Fighting`] still applies after the fight.
    pub battle_hold_s: f32,
}

impl Default for MusicMoods {
    fn default() -> Self {
        Self {
            moods: Vec::new(),
            since_fight_s: f32::INFINITY,
            battle: crate::MUSIC_BATTLE.default_value(),
            battle_hold_s: crate::MUSIC_BATTLE_HOLD_S.default_value(),
        }
    }
}

impl MusicMoods {
    /// Takes the moods of `db`, in place of those it had, and gives `player` their tracks: `files` lists the playable
    /// tracks of a folder. What plays now plays on.
    pub fn load(&mut self, db: &RecordDb, player: &mut MusicPlayer, files: impl Fn(&str) -> Vec<String>) {
        self.moods = db.iter::<MusicMood>().map(|(id, mood)| (id.clone(), mood.clone())).collect();
        self.moods.sort_by(|(a, x), (b, y)| y.priority.cmp(&x.priority).then_with(|| a.as_str().cmp(b.as_str())));
        player.clear_playlists();
        for (id, mood) in &self.moods {
            let mut tracks: Vec<String> = mood.folders.iter().flat_map(|f| files(f)).chain(mood.tracks.iter().cloned()).collect();
            tracks.sort();
            tracks.dedup();
            player.set_playlist(id.as_str(), tracks);
            player.set_once(id.as_str(), mood.once);
        }
    }

    /// The loaded moods, highest priority first.
    pub fn iter(&self) -> impl Iterator<Item = (&RecordId, &MusicMood)> {
        self.moods.iter().map(|(id, mood)| (id, mood))
    }

    /// Advances by `dt` seconds and asks `player` for the mood wanted now: every frame, or a mood held back by the
    /// player's `min_hold_s` would still be waiting when nobody wants it any more. Without moods the player is the host's.
    pub fn update(&mut self, dt: f32, facts: MusicFacts, player: &mut MusicPlayer) {
        if self.moods.is_empty() {
            return;
        }
        self.since_fight_s = match facts.fighting {
            _ if !self.battle => f32::INFINITY,
            true => 0.0,
            false => self.since_fight_s + dt.max(0.0),
        };
        let applies = |when| match when {
            MoodWhen::Always => true,
            MoodWhen::Fighting => self.since_fight_s <= self.battle_hold_s,
            MoodWhen::Dead => self.battle && facts.dead,
        };
        let mut wanted = None;
        for (id, mood) in &self.moods {
            if !applies(mood.when) {
                player.rearm(id.as_str());
            } else if wanted.is_none() && player.can_play(id.as_str()) {
                wanted = Some(id.as_str());
            }
        }
        player.request(wanted);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MusicCommand;

    /// Made-up moods: `(name, folder, when, priority, once)`; each folder has two tracks, `void` none.
    fn moods(rows: &[(&str, &str, MoodWhen, i32, bool)]) -> (MusicMoods, MusicPlayer) {
        let mut db = RecordDb::new();
        register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        for (name, folder, when, priority, once) in rows {
            let mood = MusicMood { folders: vec![(*folder).into()], when: *when, priority: *priority, once: *once, ..Default::default() };
            db.define(src, RecordId::new(name), mood).unwrap();
        }
        let (mut moods, mut player) = (MusicMoods { battle: true, ..Default::default() }, MusicPlayer::new(3));
        moods.load(&db, &mut player, |f| if f == "void" { Vec::new() } else { vec![format!("{f}/1"), format!("{f}/2")] });
        (moods, player)
    }

    /// One frame; the tracks it started.
    fn frame(moods: &mut MusicMoods, player: &mut MusicPlayer, dt: f32, facts: MusicFacts) -> Vec<(u32, String)> {
        moods.update(dt, facts, player);
        let started = |c| if let MusicCommand::Start { voice, path } = c { Some((voice, path)) } else { None };
        player.tick(dt).into_iter().filter_map(started).collect()
    }

    const CALM: MusicFacts = MusicFacts { fighting: false, dead: false };
    const FIGHT: MusicFacts = MusicFacts { fighting: true, dead: false };
    const DEAD: MusicFacts = MusicFacts { fighting: false, dead: true };

    #[test]
    fn the_highest_matching_mood_wins() {
        let (mut m, mut p) = moods(&[
            ("calm", "calm", MoodWhen::Always, 0, false),
            ("brawl", "brawl", MoodWhen::Fighting, 10, false),
            ("duel", "duel", MoodWhen::Fighting, 20, false),
            ("silent duel", "void", MoodWhen::Fighting, 30, false),
        ]);
        frame(&mut m, &mut p, 0.1, CALM);
        assert_eq!(p.playing(), Some("calm"));
        let started = frame(&mut m, &mut p, 0.1, FIGHT);
        assert_eq!(p.playing(), Some("duel"), "the highest one with something to play");
        assert!(started.len() == 1 && started[0].1.starts_with("duel/"), "{started:?}");
        // Held after the fight, then calm again.
        let hold = m.battle_hold_s;
        frame(&mut m, &mut p, hold, CALM);
        assert_eq!(p.playing(), Some("duel"));
        frame(&mut m, &mut p, 0.1, CALM);
        assert_eq!(p.playing(), Some("calm"));
        // Off: neither a fight nor a death changes anything.
        m.battle = false;
        frame(&mut m, &mut p, 0.1, FIGHT);
        assert_eq!(p.playing(), Some("calm"));
    }

    #[test]
    fn a_mood_that_plays_once_gives_way_and_comes_back_only_when_it_applies_again() {
        let (mut m, mut p) = moods(&[("calm", "calm", MoodWhen::Always, 0, false), ("dirge", "dirge", MoodWhen::Dead, 5, true)]);
        frame(&mut m, &mut p, 0.1, CALM);
        for _ in 0..2 {
            let dirge = frame(&mut m, &mut p, 0.1, DEAD);
            assert!(dirge.len() == 1 && dirge[0].1.starts_with("dirge/"), "{dirge:?}");
            p.finished(dirge[0].0);
            let next: Vec<_> = (0..20).flat_map(|_| frame(&mut m, &mut p, 1.0, DEAD)).collect();
            assert!(next.len() == 1 && next[0].1.starts_with("calm/"), "{next:?}");
            frame(&mut m, &mut p, 0.1, CALM);
        }
    }

    /// With a minimum hold, a fight that is over before battle music could start leaves no wish behind.
    #[test]
    fn a_fight_shorter_than_the_hold_leaves_no_wish_behind() {
        let (mut m, mut p) = moods(&[("calm", "calm", MoodWhen::Always, 0, false), ("brawl", "brawl", MoodWhen::Fighting, 10, false)]);
        (p.min_hold_s, m.battle_hold_s) = (10.0, 0.5);
        frame(&mut m, &mut p, 0.1, CALM);
        frame(&mut m, &mut p, 1.0, FIGHT);
        assert_eq!(p.playing(), Some("calm"), "held");
        for _ in 0..20 {
            assert!(frame(&mut m, &mut p, 1.0, CALM).is_empty());
        }
        assert_eq!(p.playing(), Some("calm"));
    }

    /// Nothing left for calm days: the battle music does not play on for ever.
    #[test]
    fn silence_when_no_mood_has_a_track() {
        let (mut m, mut p) = moods(&[("calm", "void", MoodWhen::Always, 0, false), ("brawl", "brawl", MoodWhen::Fighting, 10, false)]);
        frame(&mut m, &mut p, 0.1, FIGHT);
        assert_eq!(p.playing(), Some("brawl"));
        frame(&mut m, &mut p, 6.0, CALM);
        assert_eq!(p.playing(), None);
    }
}
