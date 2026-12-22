//! How gameplay asks for an effect (feature `bevy`): one message type, so that a caller links no renderer and what it sends in a
//! frame is answered in the order it was sent. `sf_fx_bevy` answers it.

use bevy_ecs::prelude::*;
use glam::Vec3;
use sf_coords::WorldPos;
use sf_records::RecordId;

/// Start or stop an effect. Answered in the order written, within a frame too: a stop ends what was asked for before it under that
/// key, never what is asked for after it.
#[derive(Message, Clone, Debug, PartialEq)]
pub enum FxRequest {
    Play(PlayFx),
    /// Nothing more is born under this key; what is there lives on to its end.
    Stop(FxKey),
}

impl From<PlayFx> for FxRequest {
    fn from(play: PlayFx) -> Self {
        Self::Play(play)
    }
}

/// Names something that runs, so that it can be stopped: the caller's own number, unique among all callers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FxKey(pub u64);

/// Where an effect plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FxPlace {
    /// Here, in the worldspace the eye is in.
    World(WorldPos),
    /// Where `entity` goes, `offset` metres from it (the world's axes). Gone or in another worldspace, it stops.
    Follow { entity: Entity, offset: Vec3 },
}

/// Start the effect `effect`. One that does not end by itself needs a `key`, unless it follows something.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayFx {
    pub effect: RecordId,
    pub at: FxPlace,
    /// Where its +Y points.
    pub dir: Vec3,
    /// Times the colours of the emitters that take it.
    pub tint: Vec3,
    /// Times the size of the emitters that take it: cards, shape and speeds.
    pub size: f32,
    /// What already runs under this key stops.
    pub key: Option<FxKey>,
}

impl PlayFx {
    /// `effect` as its file says, upward.
    #[must_use]
    pub fn new(effect: RecordId, at: FxPlace) -> Self {
        Self { effect, at, dir: Vec3::Y, tint: Vec3::ONE, size: 1.0, key: None }
    }
}
