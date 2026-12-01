//! Jail sentences on the host (`docs/specs/crime.md` "Reactions, arrest, jail", "Saves"; slice
//! `LW15a`). Settling `Jail` already zeroed the bounty, confiscated, pardoned and wrote
//! `SentenceStarted`; this module keeps the sentence until it is served.
//!
//! - **Held** ([`CrimeSentences`]): every `LawEffect(SentenceStarted)` of the stream (a framework
//!   `Choose`, a game's own settlement), one sentence per player, waiting for its scene.
//! - **Scene** ([`JailRequest::Begin`], from the game once its arrest screen closed and it moved
//!   the player): the short local scene starts, `crime.jail.scene_s` long (counted in fixed ticks:
//!   a paused game pauses it). A `place` names the spot the game jailed the player at (its closest
//!   prison, say), which becomes the release place.
//! - **Served** (the scene's end): [`sf_crime::Sentence::serve`] with the game's
//!   [`CrimeJurisdictions::jail`] rules (`None`: [`StandardJail`], Modern: a `Jailed` fact) goes
//!   out as `LawEffect`s: the days pass (`AdvanceTime`, solo) or are credited (`CreditDays`,
//!   co-op), the rules' effects, `MoveTo` the release place, `SentenceServed`. The sentence is gone.
//! - **Saved** (`crate::save`): an unserved sentence is part of `PlayerLaw::sentence`; a loaded one
//!   is held again, marked resumed, and waits for a new `Begin` (its scene restarts: a save
//!   mid-scene resumes before the days pass).
//!
//! The system runs in [`CrimeHostSystems::Jail`], after the concern set, so a game's settlement
//! written after the arrests reaches it on the same tick.
//!
//! [`CrimeHostSystems::Jail`]: crate::CrimeHostSystems::Jail

use std::collections::BTreeMap;

use bevy_ecs::message::{MessageCursor, Messages};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time};
use sf_crime::{CrimeEffect, JailRules, PlaceView, Sentence, StandardJail};
use sf_ids::PlayerId;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, def};

use crate::arrest::{CrimeJurisdictions, ticks_of};
use crate::reports::LawEffect;

// --- Tunables ---------------------------------------------------------------------------------

pub const SCENE_S: Def<f32> = def!(float "crime.jail.scene_s" = 12.0)
    .range(3.0, 60.0)
    .help("Seconds of the jail's local scene before the days pass and the player is released (KCD2)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The jail tunables, bound by [`crate::CrimeHostPlugin`].
pub const JAIL_TUNABLES: &[&dyn AnyDef] = &[&SCENE_S];

/// The values of [`JAIL_TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct CrimeJailSettings {
    pub scene_s: f32,
}

impl Default for CrimeJailSettings {
    fn default() -> Self {
        Self { scene_s: SCENE_S.default_value() }
    }
}

// --- State and messages -------------------------------------------------------------------------

/// One held sentence (module docs).
#[derive(Clone, Debug, PartialEq)]
pub struct Serving {
    pub sentence: Sentence,
    /// Ticks left of the scene; `None` while it waits for [`JailRequest::Begin`].
    pub scene_left: Option<u64>,
    /// Loaded from a save (the game begins it again on its own, no arrest screen to wait for).
    pub resumed: bool,
}

/// The sentences being served, one per player (module docs).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct CrimeSentences {
    pub(crate) by_player: BTreeMap<PlayerId, Serving>,
}

impl CrimeSentences {
    /// A player's sentence while it is held (waiting or in its scene).
    #[must_use]
    pub fn get(&self, player: PlayerId) -> Option<&Serving> {
        self.by_player.get(&player)
    }

    /// Whether `player` is in jail (a sentence held, waiting or in its scene).
    #[must_use]
    pub fn in_jail(&self, player: PlayerId) -> bool {
        self.by_player.contains_key(&player)
    }

    /// Every held sentence, by player.
    pub fn iter(&self) -> impl Iterator<Item = (PlayerId, &Serving)> {
        self.by_player.iter().map(|(p, s)| (*p, s))
    }

    /// Holds a loaded sentence for `player` (its `player` remapped to the live id).
    pub(crate) fn resume(&mut self, player: PlayerId, mut sentence: Sentence) {
        sentence.player = player;
        self.by_player.insert(player, Serving { sentence, scene_left: None, resumed: true });
    }
}

/// The game to the jail host.
#[derive(Message, Clone, Debug, PartialEq)]
pub enum JailRequest {
    /// The player is in jail: start the scene. `place` (the game's jail spot) becomes the release
    /// place; `None` keeps the jurisdiction's. Nothing without a held sentence, or once begun.
    Begin { player: PlayerId, place: Option<PlaceView> },
}

// --- System -------------------------------------------------------------------------------------

/// Holds started sentences, begins scenes, serves the ones whose scene ended (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn advance_jail(
    mut sentences: ResMut<CrimeSentences>,
    mut requests: MessageReader<JailRequest>,
    jurisdictions: Res<CrimeJurisdictions>,
    settings: Res<CrimeJailSettings>,
    fixed: Option<Res<Time<Fixed>>>,
    mut effects: ResMut<Messages<LawEffect>>,
    mut cursor: Local<MessageCursor<LawEffect>>,
) {
    let started: Vec<Sentence> = cursor
        .read(&effects)
        .filter_map(|LawEffect(e)| match e {
            CrimeEffect::SentenceStarted(s) => Some(s.clone()),
            _ => None,
        })
        .collect();
    for sentence in started {
        sentences.by_player.insert(sentence.player, Serving { sentence, scene_left: None, resumed: false });
    }
    let scene = ticks_of(settings.scene_s, fixed.as_deref());
    for JailRequest::Begin { player, place } in requests.read() {
        let Some(s) = sentences.by_player.get_mut(player) else { continue };
        if s.scene_left.is_some() {
            continue;
        }
        if let Some(place) = place {
            s.sentence.release_place = place.clone();
        }
        s.scene_left = Some(scene);
    }

    let mut served = Vec::new();
    for (player, s) in &mut sentences.by_player {
        let Some(left) = s.scene_left.as_mut() else { continue };
        *left = left.saturating_sub(1);
        if *left == 0 {
            served.push(*player);
        }
    }
    let standard = StandardJail;
    let rules: &dyn JailRules = jurisdictions.jail.as_deref().unwrap_or(&standard);
    for player in served {
        let Some(mut s) = sentences.by_player.remove(&player) else { continue };
        for e in s.sentence.serve(rules).unwrap_or_default() {
            effects.write(LawEffect(e));
        }
    }
}
