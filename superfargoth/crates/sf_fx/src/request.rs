//! How gameplay asks for an effect (feature `bevy`): one message type, so that a caller links no renderer and what it sends in a
//! frame is answered in the order it was sent. `sf_fx_bevy` answers it.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use glam::{Quat, Vec3};
use sf_coords::WorldPos;
use sf_records::RecordId;

use crate::EffectDef;

/// Start or stop an effect. Answered in the order written, within a frame too: a stop ends what was asked for before it under that
/// key, never what is asked for after it.
#[derive(Message, Clone, Debug, PartialEq)]
pub enum FxRequest {
    Play(PlayFx),
    /// Nothing more is born under this key; what is there lives on to its end.
    Stop(FxKey),
    /// What runs under this key gives birth to so many times what its file says, until told otherwise; a new one starts with 1.
    Amount(FxKey, f32),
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
    /// The half size of what its particles are born in, metres, +Y its direction, in place of the one its file says: a tree's
    /// crown, however large its leaves. For [`crate::Shape::Sphere`] and [`crate::Shape::Box`].
    pub spread: Option<Vec3>,
    /// The ground below it: a place on it, and the way up from it. Particles that lie down ([`crate::EmitterDef::lies_s`]) do so there;
    /// without one they never do.
    pub ground: Option<(WorldPos, Vec3)>,
    /// What already runs under this key stops.
    pub key: Option<FxKey>,
}

impl PlayFx {
    /// `effect` as its file says, upward.
    #[must_use]
    pub fn new(effect: RecordId, at: FxPlace) -> Self {
        Self { effect, at, dir: Vec3::Y, tint: Vec3::ONE, size: 1.0, spread: None, ground: None, key: None }
    }
}

/// Which effect a [`StandingFx`] plays.
#[derive(Clone, Debug, PartialEq)]
pub enum FxSource {
    /// One of the loaded records, while `fx.enabled` is on; it follows a reload.
    Record(RecordId),
    /// One made by the caller, checked by them ([`EffectDef::check`]) and switched by them: `fx.enabled` does not count.
    Made(Arc<EffectDef>),
}

/// On an entity: this effect burns there for as long as the entity is there and shown. Nobody asks again: far away, out of sight or
/// over the budget it rests, and it is already burning when it comes into view. Its streams alone ([`crate::Spawn::Rate`]). Its
/// size is `size` times the entity's scale. Emitters of the same effect near each other share an instance.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct StandingFx {
    pub effect: FxSource,
    /// Its place in the entity's space, and how it is turned there; +Y is the effect's direction.
    pub offset: Vec3,
    pub turn: Quat,
    /// 1: as large as the effect says. Does not move `offset`.
    pub size: f32,
}

/// There while somebody plays [`StandingFx`]: without it they stay unseen.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct StandingFxRuns;
