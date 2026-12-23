//! Music player (audio.md "Music"): playlists keyed by a generic mood tag ("explore", "battle",
//! whatever the content defines), shuffle without repeats, crossfade on a mood change and the
//! next track when one ends. A track asked for by name ([`MusicPlayer::play_now`]) holds the moods until it ends. Pure state machine: the host plays the commands and reports ends.

use std::collections::HashMap;

use crate::{Rng, fade_toward};

/// Identifies one playing track instance.
pub type MusicVoiceId = u32;

/// What the host must do with its music voices.
#[derive(Clone, Debug, PartialEq)]
pub enum MusicCommand {
    /// Start `path` (non-positional, Music bus) at gain `equal_power(level)` from `voices()`.
    Start { voice: MusicVoiceId, path: String },
    /// Stop and drop the voice.
    Stop { voice: MusicVoiceId },
}

#[derive(Clone, Debug)]
struct Playing {
    id: MusicVoiceId,
    path: String,
    level: f32,
    target: f32,
}

#[derive(Clone, Debug, Default)]
struct Playlist {
    tracks: Vec<String>,
    bag: Vec<usize>,
    last: Option<usize>,
    /// One track, then the list is [`Playlist::spent`].
    once: bool,
    spent: bool,
}

/// Mood-driven music state machine.
#[derive(Clone, Debug)]
pub struct MusicPlayer {
    playlists: HashMap<String, Playlist>,
    wanted: Option<String>,
    playing: Option<String>,
    /// The voice of the [`Self::play_now`] track, until it ends.
    now: Option<MusicVoiceId>,
    voices: Vec<Playing>,
    next_id: MusicVoiceId,
    since_switch_s: f32,
    rng: Rng,
    out: Vec<MusicCommand>,
    /// Crossfade length on a mood change.
    pub crossfade_s: f32,
    /// A mood plays at least this long before another may replace it (stops music flicking
    /// between moods; 0 = switch at once). Silence (`request(None)`) is not held.
    pub min_hold_s: f32,
}

impl MusicPlayer {
    pub fn new(seed: u64) -> Self {
        Self {
            playlists: HashMap::new(),
            wanted: None,
            playing: None,
            now: None,
            voices: Vec::new(),
            next_id: 0,
            since_switch_s: 0.0,
            rng: Rng::new(seed),
            out: Vec::new(),
            crossfade_s: crate::MUSIC_CROSSFADE_S.default_value(),
            min_hold_s: crate::MUSIC_MIN_HOLD_S.default_value(),
        }
    }

    /// Sets a mood's tracks (VFS paths). Replacing a playlist does not stop what is playing.
    pub fn set_playlist(&mut self, tag: &str, tracks: Vec<String>) {
        self.playlists.insert(tag.to_owned(), Playlist { tracks, ..Playlist::default() });
    }

    /// Whether `tag` plays one track and then no more until [`Self::rearm`].
    pub fn set_once(&mut self, tag: &str, once: bool) {
        if let Some(list) = self.playlists.get_mut(tag) {
            list.once = once;
        }
    }

    /// A list that played its one track may play again.
    pub fn rearm(&mut self, tag: &str) {
        if let Some(list) = self.playlists.get_mut(tag) {
            list.spent = false;
        }
    }

    /// `tag` has a track to play now.
    pub fn can_play(&self, tag: &str) -> bool {
        self.playlists.get(tag).is_some_and(|l| !l.tracks.is_empty() && !l.spent)
    }

    /// Forgets every mood's tracks. What is playing plays on.
    pub fn clear_playlists(&mut self) {
        self.playlists.clear();
    }

    /// The mood the game wants now (`None` = silence). A mood that [cannot play](Self::can_play) changes nothing. Cheap to
    /// call every frame.
    pub fn request(&mut self, tag: Option<&str>) {
        if self.wanted.as_deref() != tag {
            self.wanted = tag.map(str::to_owned);
        }
    }

    /// Crossfades to the one track `path`, over any mood and any track asked for before. The moods wait until it ends, cannot
    /// play or is [cleared](Self::clear_now); then the one wanted at that moment fades in.
    pub fn play_now(&mut self, path: &str) {
        self.drop_unstarted();
        self.fade_out();
        self.playing = None;
        self.now = Some(self.start_track(path.to_owned(), 0.0));
    }

    /// Fades the [`Self::play_now`] track out; the moods go on. Without one nothing happens.
    pub fn clear_now(&mut self) {
        if self.now.take().is_some() {
            self.drop_unstarted();
            self.fade_out();
        }
    }

    /// The [`Self::play_now`] track that holds the moods.
    pub fn playing_now(&self) -> Option<&str> {
        self.voices.iter().find(|v| Some(v.id) == self.now).map(|v| v.path.as_str())
    }

    /// The mood currently playing (or fading in); `None` while a [`Self::play_now`] track plays.
    pub fn playing(&self) -> Option<&str> {
        self.playing.as_deref()
    }

    /// Voices and their linear fade levels (apply `equal_power` for the output gain).
    pub fn voices(&self) -> impl Iterator<Item = (MusicVoiceId, f32)> + '_ {
        self.voices.iter().map(|v| (v.id, v.level))
    }

    /// The host reports that `voice` reached its end: the next track of the same mood starts.
    pub fn finished(&mut self, voice: MusicVoiceId) {
        let Some(i) = self.voices.iter().position(|v| v.id == voice) else { return };
        let was_current = self.voices[i].target > 0.0;
        self.voices.remove(i);
        self.out.push(MusicCommand::Stop { voice });
        if self.now == Some(voice) {
            self.now = None;
        }
        if was_current && let Some(tag) = self.playing.clone() {
            match self.playlists.get_mut(&tag).filter(|l| l.once) {
                Some(list) => {
                    list.spent = true;
                    self.playing = None;
                }
                None => self.start(&tag, 1.0),
            }
        }
    }

    /// The host cannot play `voice`'s track (its file is missing or broken): it leaves every
    /// playlist and the next one starts, or silence when none is left.
    pub fn failed(&mut self, voice: MusicVoiceId) {
        let Some(path) = self.voices.iter().find(|v| v.id == voice).map(|v| v.path.clone()) else { return };
        for list in self.playlists.values_mut() {
            while let Some(i) = list.tracks.iter().position(|t| *t == path) {
                list.tracks.remove(i);
                // The bag holds indices into the tracks.
                list.bag.retain(|t| *t != i);
                list.last = list.last.filter(|t| *t != i);
                list.bag.iter_mut().chain(&mut list.last).filter(|t| **t > i).for_each(|t| *t -= 1);
            }
        }
        self.finished(voice);
    }

    /// Advances fades and mood switches by `dt` seconds; returns the commands to play.
    pub fn tick(&mut self, dt: f32) -> Vec<MusicCommand> {
        self.since_switch_s += dt.max(0.0);
        let held = self.playing.is_none() || self.wanted.is_none() || self.since_switch_s >= self.min_hold_s;
        let playable = self.wanted.as_deref().is_none_or(|tag| self.can_play(tag));
        if self.now.is_none() && self.wanted != self.playing && held && playable {
            self.fade_out();
            self.playing.clone_from(&self.wanted);
            self.since_switch_s = 0.0;
            if let Some(tag) = self.wanted.clone() {
                self.start(&tag, 0.0);
            }
        }
        let fade = self.crossfade_s;
        let mut stops = Vec::new();
        self.voices.retain_mut(|v| {
            v.level = fade_toward(v.level, v.target, dt, fade);
            let done = v.level <= 0.0 && v.target <= 0.0;
            if done {
                stops.push(MusicCommand::Stop { voice: v.id });
            }
            !done
        });
        self.out.extend(stops);
        std::mem::take(&mut self.out)
    }

    /// Forgets the tracks the host was not told of yet: started and stopped in one go, it would never find them to stop.
    fn drop_unstarted(&mut self) {
        let out = std::mem::take(&mut self.out);
        for c in out {
            match c {
                MusicCommand::Start { voice, .. } => self.voices.retain(|v| v.id != voice),
                stop @ MusicCommand::Stop { .. } => self.out.push(stop),
            }
        }
    }

    fn fade_out(&mut self) {
        for v in &mut self.voices {
            v.target = 0.0;
        }
    }

    fn start_track(&mut self, path: String, level: f32) -> MusicVoiceId {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        self.voices.push(Playing { id, path: path.clone(), level, target: 1.0 });
        self.out.push(MusicCommand::Start { voice: id, path });
        id
    }

    fn start(&mut self, tag: &str, level: f32) {
        let Some(list) = self.playlists.get_mut(tag) else { return };
        let n = list.tracks.len();
        if n == 0 {
            return;
        }
        if list.bag.is_empty() {
            // Shuffle bag (Fisher-Yates), never opening with the track that just played.
            list.bag = (0..n).collect();
            for i in (1..n).rev() {
                let j = self.rng.index(i + 1);
                list.bag.swap(i, j);
            }
            if n > 1 && list.bag.last().copied() == list.last {
                list.bag.swap(0, n - 1);
            }
        }
        let Some(track) = list.bag.pop() else { return };
        list.last = Some(track);
        let path = list.tracks[track].clone();
        self.start_track(path, level);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MUSIC_FADE_S: f32 = crate::MUSIC_CROSSFADE_S.default_value();

    fn player() -> MusicPlayer {
        let mut p = MusicPlayer::new(5);
        p.set_playlist("explore", vec!["e1.mp3".into(), "e2.mp3".into(), "e3.mp3".into()]);
        p.set_playlist("battle", vec!["b1.mp3".into(), "b2.mp3".into()]);
        p
    }

    fn started(cmds: &[MusicCommand]) -> Vec<(MusicVoiceId, &str)> {
        cmds.iter()
            .filter_map(|c| match c {
                MusicCommand::Start { voice, path } => Some((*voice, path.as_str())),
                MusicCommand::Stop { .. } => None,
            })
            .collect()
    }

    #[test]
    fn mood_change_crossfades_old_out_and_new_in() {
        let mut p = player();
        p.request(Some("explore"));
        let c = p.tick(0.0);
        let s = started(&c);
        assert_eq!(s.len(), 1);
        assert!(s[0].1.starts_with('e'));
        let explore = s[0].0;
        p.tick(MUSIC_FADE_S);
        assert_eq!(p.voices().collect::<Vec<_>>(), vec![(explore, 1.0)]);

        p.request(Some("battle"));
        let c = p.tick(0.0);
        let s = started(&c);
        assert!(s.len() == 1 && s[0].1.starts_with('b'));
        let battle = s[0].0;
        assert_eq!(p.playing(), Some("battle"));
        p.tick(MUSIC_FADE_S / 2.0);
        let levels: HashMap<_, _> = p.voices().collect();
        assert!((levels[&explore] - 0.5).abs() < 1e-5 && (levels[&battle] - 0.5).abs() < 1e-5);
        let c = p.tick(MUSIC_FADE_S / 2.0);
        assert!(c.contains(&MusicCommand::Stop { voice: explore }));
        assert_eq!(p.voices().collect::<Vec<_>>(), vec![(battle, 1.0)]);
    }

    #[test]
    fn track_end_starts_the_next_without_repeats() {
        let mut p = player();
        p.request(Some("explore"));
        let mut cmds = p.tick(0.0);
        let mut order = Vec::new();
        for _ in 0..9 {
            let (voice, path) = started(&cmds)[0];
            order.push(path.to_owned());
            p.finished(voice);
            cmds = p.tick(0.1);
            assert!(cmds.contains(&MusicCommand::Stop { voice }));
        }
        for w in order.windows(2) {
            assert_ne!(w[0], w[1], "{order:?}");
        }
        // Each bag of three holds every track once.
        for bag in order.chunks(3) {
            let mut b = bag.to_vec();
            b.sort();
            assert_eq!(b, ["e1.mp3", "e2.mp3", "e3.mp3"]);
        }
    }

    #[test]
    fn a_track_that_cannot_play_leaves_the_playlist() {
        let mut p = player();
        p.request(Some("explore"));
        let mut cmds = p.tick(0.0);
        let mut heard = Vec::new();
        for _ in 0..8 {
            let (voice, path) = started(&cmds)[0];
            if path == "e2.mp3" {
                p.failed(voice);
            } else {
                heard.push(path.to_owned());
                p.finished(voice);
            }
            cmds = p.tick(0.1);
        }
        assert!(heard.len() == 7 && heard.windows(2).all(|w| w[0] != w[1]), "{heard:?}");
        // The last good ones go too: silence, and no more starts.
        for _ in 0..2 {
            p.failed(started(&cmds)[0].0);
            cmds = p.tick(0.1);
        }
        assert_eq!(cmds.len(), 1, "{cmds:?}");
        assert_eq!(p.voices().count(), 0);
    }

    #[test]
    fn min_hold_delays_a_switch_and_silence_fades_out() {
        let mut p = player();
        p.min_hold_s = 10.0;
        p.request(Some("battle"));
        p.tick(0.0);
        p.request(Some("explore"));
        assert!(started(&p.tick(5.0)).is_empty());
        assert_eq!(p.playing(), Some("battle"));
        assert_eq!(started(&p.tick(5.0)).len(), 1);
        assert_eq!(p.playing(), Some("explore"));
        p.request(None);
        p.tick(0.0);
        assert_eq!(p.playing(), None);
        p.tick(MUSIC_FADE_S);
        assert_eq!(p.voices().count(), 0);
    }

    #[test]
    fn an_empty_mood_keeps_the_old_track() {
        let mut p = player();
        p.set_playlist("tavern", Vec::new());
        p.request(Some("explore"));
        let explore = started(&p.tick(0.0))[0].0;
        p.tick(MUSIC_FADE_S);
        for tag in ["tavern", "nobody named this"] {
            p.request(Some(tag));
            assert!(p.tick(MUSIC_FADE_S).is_empty());
            assert_eq!((p.playing(), p.voices().collect::<Vec<_>>()), (Some("explore"), vec![(explore, 1.0)]), "{tag}");
        }
        // It ends as ever: its own mood's next track.
        p.finished(explore);
        assert!(started(&p.tick(0.1))[0].1.starts_with('e'));
    }

    #[test]
    fn play_now_holds_moods_until_it_ends() {
        let mut p = player();
        p.request(Some("explore"));
        let explore = started(&p.tick(0.0))[0].0;
        p.tick(MUSIC_FADE_S);
        p.play_now("song.mp3");
        let song = started(&p.tick(MUSIC_FADE_S / 2.0))[0].0;
        let levels: HashMap<_, _> = p.voices().collect();
        assert!((levels[&explore] - 0.5).abs() < 1e-5 && (levels[&song] - 0.5).abs() < 1e-5, "a crossfade: {levels:?}");
        // The old mood's track ending meanwhile starts no other; a wish and new playlists wait.
        p.finished(explore);
        p.request(Some("battle"));
        p.clear_playlists();
        p.set_playlist("battle", vec!["b1.mp3".into()]);
        for _ in 0..5 {
            assert!(started(&p.tick(MUSIC_FADE_S)).is_empty());
            assert_eq!((p.playing(), p.playing_now()), (None, Some("song.mp3")));
        }
        p.finished(song);
        let c = p.tick(0.1);
        assert!(c.contains(&MusicCommand::Stop { voice: song }));
        assert_eq!(started(&c)[0].1, "b1.mp3");
        assert_eq!((p.playing(), p.playing_now()), (Some("battle"), None));
    }

    #[test]
    fn a_newer_track_replaces_and_a_cleared_or_broken_one_gives_the_mood_back() {
        let mut p = player();
        // Both before a tick: the host never hears of the first.
        p.play_now("a.mp3");
        p.play_now("b.mp3");
        assert_eq!(p.tick(0.1), [MusicCommand::Start { voice: 1, path: "b.mp3".into() }]);
        assert_eq!(p.voices().count(), 1);
        p.play_now("c.mp3");
        assert_eq!(started(&p.tick(MUSIC_FADE_S)), [(2, "c.mp3")]);
        assert_eq!(p.voices().collect::<Vec<_>>(), [(2, 1.0)]);

        p.request(Some("explore"));
        p.clear_now();
        assert!(started(&p.tick(0.1))[0].1.starts_with('e'));
        assert_eq!((p.playing(), p.playing_now()), (Some("explore"), None));

        p.play_now("broken.mp3");
        let broken = started(&p.tick(0.1))[0].0;
        p.failed(broken);
        assert!(started(&p.tick(0.1))[0].1.starts_with('e'));
        p.play_now("a.mp3");
        p.clear_now();
        assert!(started(&p.tick(0.1))[0].1.starts_with('e'), "never heard of");
        p.clear_now();
        assert_eq!(p.playing(), Some("explore"), "nothing to clear");
        assert!(p.voices().any(|(_, level)| level > 0.0));
    }

    #[test]
    fn unknown_or_empty_mood_is_silence() {
        let mut p = player();
        p.request(Some("tavern"));
        assert!(p.tick(1.0).is_empty());
        assert_eq!(p.voices().count(), 0);
    }
}
