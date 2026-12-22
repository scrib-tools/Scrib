//! How a follower keeps up with its leader (`docs/specs/followers.md` "Following as built"): from the distance to
//! the leader, stand beside it, walk after it or run ([`follow_step`]), and how fast ([`follow_speed`]). Pure and
//! exact; the host finds the leader, steers and turns the body. No places in a formation, commands or stealth yet.
//! The other way round, someone who leads waits for whoever falls behind ([`EscortTuning::waits`]).
//!
//! **Canonical technique:** distance bands with hysteresis (`OpenMW` `aifollow.cpp` @ 4e718b50: stop at
//! :124-140, start again at :193-211, run and walk again at :217-228). Ours beyond it: a follower whose leader
//! moves faster than it walks keeps running instead of falling back to a walk every few meters, and once it is
//! close it takes the leader's own speed, so the gap holds instead of closing and opening.

/// What a follower does this tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FollowPace {
    /// Close enough: it stands.
    #[default]
    Stand,
    Walk,
    Run,
}

/// The distances (m, feet to feet) and speeds of following; the defaults are `ai.follow.*`'s (`sf_ai_bevy::follow`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FollowTuning {
    /// Stops this far from the leader...
    pub stand_m: f32,
    /// ...give or take this: stops this much closer, starts again this much farther.
    pub band_m: f32,
    /// Runs past this.
    pub run_m: f32,
    /// A running follower walks again under this.
    pub walk_m: f32,
    /// Every follower but the leader's first keeps all distances this much larger.
    pub next_m: f32,
    /// A follower that was not told in person joins once the leader is this near its stop distance.
    pub join_m: f32,
    /// Running speed over the walking speed.
    pub run_ratio: f32,
    /// A running follower that is behind moves at least this much faster than its leader.
    pub catch_up_ratio: f32,
    /// No follower runs faster than this (m/s), however fast its leader is.
    pub max_mps: f32,
    /// A leader at this share of the follower's walking speed or more is walked with, not caught up with.
    pub match_share: f32,
    /// Aims again once the leader is this far from where the follower was heading...
    pub reaim_m: f32,
    /// ...or this share of the distance to it, whichever is more.
    pub reaim_share: f32,
    /// A standing follower turns to the leader once it looks this far away from it (degrees).
    pub face_deg: f32,
}

/// How far behind the one an escort leads may fall (m, feet to feet, on top of half the escort's size); the defaults
/// are `ai.escort.*`'s (`sf_ai_bevy::follow`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EscortTuning {
    /// A walking escort stops and waits past this...
    pub wait_m: f32,
    /// ...and goes on within this.
    pub resume_m: f32,
}

impl EscortTuning {
    /// Whether an escort `half_size` m big waits (`waiting`: it did) for whoever it leads, `distance` away; `None`: they
    /// are not here (`OpenMW` `aiescort.cpp` @ 4e718b50, 96-133).
    #[must_use]
    pub fn waits(&self, distance: Option<f32>, waiting: bool, half_size: f32) -> bool {
        // A resume distance set past the wait distance would flicker.
        let far = if waiting { self.resume_m.min(self.wait_m) } else { self.wait_m };
        distance.is_none_or(|d| d > far + half_size)
    }
}

impl FollowTuning {
    /// The same for a follower that is not its leader's `first`: every distance `next_m` larger.
    #[must_use]
    pub fn for_place(self, first: bool) -> Self {
        let extra = if first { 0.0 } else { self.next_m };
        Self { stand_m: self.stand_m + extra, run_m: self.run_m + extra, walk_m: self.walk_m + extra, ..self }
    }

    /// Whether the leader is near enough for a follower that waits for it to set off.
    #[must_use]
    pub fn joins(&self, distance: f32) -> bool {
        distance < self.stand_m + self.join_m
    }

    /// Whether the leader, now `moved` from the point the follower heads for and `distance` away, needs a new aim.
    #[must_use]
    pub fn reaims(&self, moved: f32, distance: f32) -> bool {
        moved > self.reaim_m.max(self.reaim_share * distance)
    }
}

/// The pace at `distance` from the leader, after `was`; `outpaced`: the leader moves faster than the follower walks.
#[must_use]
pub fn follow_step(distance: f32, was: FollowPace, outpaced: bool, t: &FollowTuning) -> FollowPace {
    let stop = if was == FollowPace::Stand { t.stand_m + t.band_m } else { t.stand_m - t.band_m };
    if distance <= stop {
        return FollowPace::Stand;
    }
    let runs_on = was == FollowPace::Run && (outpaced || distance >= t.walk_m);
    if distance > t.run_m || runs_on { FollowPace::Run } else { FollowPace::Walk }
}

/// The speed (m/s) at `pace`, for a follower that walks at `walk` behind a leader moving at `leader`.
#[must_use]
pub fn follow_speed(pace: FollowPace, distance: f32, walk: f32, leader: f32, t: &FollowTuning) -> f32 {
    let behind = distance > t.walk_m;
    match pace {
        FollowPace::Stand => 0.0,
        FollowPace::Walk if !behind && leader >= t.match_share * walk => leader.min(walk),
        FollowPace::Walk => walk,
        FollowPace::Run => {
            let top = (walk * t.run_ratio).max(leader * t.catch_up_ratio).min(t.max_mps.max(walk));
            if behind { top } else { leader.clamp(walk.min(top), top) }
        }
    }
}
