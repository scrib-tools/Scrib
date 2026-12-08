//! Turns in place drawn by a clip (locomotion.md "Turns, starts, stops and pivots", Unreal's Lyra pattern).
//!
//! The mover's yaw turns to its goal at once, as ever. The *drawn* body lags it by a yaw offset, and a turn clip pays
//! the offset back along its own cooked root yaw, scaled to the angle asked for: the feet step as the clip has them and
//! the offset is zero when it ends. Presentation only: nothing here writes the motion state, so gameplay is the same
//! with the clips on or off.

use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::motion::wrap_angle;

/// `anim.turn.on`: [`BodyTurnParams::on`].
pub const TURN_CLIPS_ON: Def<bool> = def!(bool "anim.turn.on" = true)
    .help("Standing characters play a turn clip for a large turn in place (off: the drawn body follows the mover's yaw)")
    .source(Source::Reference("Unreal Lyra turn in place, locomotion.md \"Turns, starts, stops and pivots\" [1]"))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `anim.turn.min_deg`: [`BodyTurnParams::min_angle`].
pub const TURN_MIN_DEG: Def<f32> = def!(float "anim.turn.min_deg" = 60.0)
    .range(20.0, 180.0)
    .unit(Unit::Degrees)
    .help("Smallest turn in place that plays a turn clip; a smaller one turns as the mover does")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `anim.turn.max_stretch`: [`BodyTurnParams::max_stretch`].
pub const TURN_MAX_STRETCH: Def<f32> = def!(float "anim.turn.max_stretch" = 1.55)
    .range(1.0, 3.0)
    .help("How far a turn clip's angle may be stretched or shrunk (a ratio) to the one asked for; further off, the body turns without a clip")
    .source(Source::Measured("mw_walkers_bevy measure_turn_slides 2026-12-08: planted feet hold at every angle from 60 to 180 with a 90 and a 180 clip"))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `anim.turn.slack_deg`: [`BodyTurnParams::slack`].
pub const TURN_SLACK_DEG: Def<f32> = def!(float "anim.turn.slack_deg" = 30.0)
    .range(0.0, 90.0)
    .unit(Unit::Degrees)
    .help("How far the facing asked for may move during a turn clip before the clip is given up for a new one")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `anim.turn.settle_halflife_s`: [`BodyTurnParams::settle_halflife`].
pub const TURN_SETTLE_HALFLIFE_S: Def<f32> = def!(float "anim.turn.settle_halflife_s" = 0.08)
    .range(0.0, 1.0)
    .unit(Unit::Seconds)
    .help("Half-life of what is left of the yaw offset once a turn clip is interrupted (a step, an attack, a new order)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `anim.turn.join_s`: [`BodyTurnParams::join`].
pub const TURN_JOIN_S: Def<f32> = def!(float "anim.turn.join_s" = 0.25)
    .range(0.05, 2.0)
    .unit(Unit::Seconds)
    .help("How long a turn waits for its clip to start before the body turns without it")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The turn clips' live tunables (`anim.turn.*`).
pub const BODY_TURN_TUNABLES: &[&dyn AnyDef] = &[&TURN_CLIPS_ON, &TURN_MIN_DEG, &TURN_MAX_STRETCH, &TURN_SLACK_DEG, &TURN_SETTLE_HALFLIFE_S, &TURN_JOIN_S];

/// Under this an offset is none, radians (0.06 degrees: under a millimeter at the feet).
const OFFSET_EPS: f32 = 1e-3;

/// [`BodyTurn`]'s numbers (angles in radians).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyTurnParams {
    pub on: bool,
    pub min_angle: f32,
    pub max_stretch: f32,
    pub slack: f32,
    pub settle_halflife: f32,
    pub join: f32,
}

impl Default for BodyTurnParams {
    fn default() -> Self {
        Self {
            on: TURN_CLIPS_ON.default_value(),
            min_angle: TURN_MIN_DEG.default_value().to_radians(),
            max_stretch: TURN_MAX_STRETCH.default_value(),
            slack: TURN_SLACK_DEG.default_value().to_radians(),
            settle_halflife: TURN_SETTLE_HALFLIFE_S.default_value(),
            join: TURN_JOIN_S.default_value(),
        }
    }
}

/// A turn clip the body can play.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TurnClip {
    /// The clip's whole root yaw, radians, positive to the left.
    pub yaw: f32,
    /// Seconds.
    pub duration: f32,
}

/// One frame's inputs.
#[derive(Clone, Copy, Debug)]
pub struct TurnInput<'a> {
    /// The mover's yaw as drawn without an offset (its tick poses blended).
    pub yaw: f32,
    /// The yaw the body was drawn at last frame: where a turn starts (the mover has already moved on).
    pub drawn: f32,
    /// The facing the mover turns to.
    pub goal: f32,
    /// It stands and nothing else owns its body: a turn may start or go on.
    pub stands: bool,
    /// The clips its graph has.
    pub clips: &'a [TurnClip],
    /// The clip the graph plays now, and its playhead at the graph's last update.
    pub playing: Option<(usize, f32)>,
    pub dt: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Run {
    clip: usize,
    /// The drawn yaw it started from, the angle it covers now and the one it was chosen for.
    from: f32,
    angle: f32,
    asked: f32,
    goal: f32,
    time: f32,
    /// Seconds waited for the graph to enter the clip; `None` once it has.
    waiting: Option<f32>,
}

/// The drawn body's lag behind the mover's yaw (module docs).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BodyTurn {
    offset: f32,
    /// What the clip itself turned by in the last step, unscaled.
    clip_yaw: f32,
    /// A clip goes into or out of the standing pose in the last step (not an interruption).
    holds_feet: bool,
    /// The last step gave a running turn up.
    gave_up: bool,
    run: Option<Run>,
    /// A goal no clip is near enough for, or whose clip never started (the graph was in a state that can't turn): not
    /// asked for again.
    refused: Option<f32>,
}

impl BodyTurn {
    /// Drawn yaw minus the mover's, radians.
    pub fn offset(&self) -> f32 {
        self.offset
    }

    /// The yaw the clip itself turned by in the last [`Self::step`], radians: the drawn body turned by it scaled to the
    /// angle asked for (foot locks tell the clip's own pivots from the stretch).
    pub fn clip_yaw(&self) -> f32 {
        self.clip_yaw
    }

    /// Planted feet stay where they stand if the graph switches state now: a turn clip starts, runs or has just ended by
    /// itself. An interrupted one lets them go with the rest of the body.
    pub fn holds_feet(&self) -> bool {
        self.holds_feet
    }

    /// The last [`Self::step`] gave the running turn up (a step, an attack, a new order): the feet it held let go.
    pub fn gave_up(&self) -> bool {
        self.gave_up
    }

    /// The clip the graph should play (an index in [`TurnInput::clips`]).
    pub fn clip(&self) -> Option<usize> {
        self.run.map(|r| r.clip)
    }

    /// The drawn body has not caught up with the mover yet.
    pub fn turning(&self) -> bool {
        self.run.is_some() || self.offset != 0.0
    }

    /// Whether [`Self::step`] has nothing to do for a body drawn at `drawn` last frame whose mover turns to `goal`.
    pub fn idle(&self, drawn: f32, goal: f32, p: &BodyTurnParams) -> bool {
        !self.turning() && !self.holds_feet && !self.gave_up && self.refused.is_none() && (!p.on || wrap_angle(goal - drawn).abs() < p.min_angle)
    }

    /// One drawn frame. `yaw_at(clip, time)` is the clip's root yaw at `time`.
    pub fn step(&mut self, i: &TurnInput, yaw_at: impl Fn(usize, f32) -> f32, p: &BodyTurnParams) {
        if self.refused.is_some_and(|g| wrap_angle(i.goal - g).abs() > p.slack || wrap_angle(i.goal - i.drawn).abs() < p.min_angle) {
            self.refused = None;
        }
        self.clip_yaw = 0.0;
        self.holds_feet = false;
        let was = self.run.take();
        let run = was.and_then(|was| self.go_on(was, i, p));
        self.gave_up = was.is_some() && run.is_none();
        if let (Some(was), Some(run)) = (was, run) {
            let clip = i.clips[run.clip];
            let turned = yaw_at(run.clip, run.time);
            self.clip_yaw = turned - yaw_at(run.clip, was.time);
            self.offset = wrap_angle(run.from + run.angle * turned / clip.yaw - i.yaw);
            self.holds_feet = true;
            if run.time < clip.duration {
                self.run = Some(run);
            }
            return;
        }
        self.offset *= if p.settle_halflife > 0.0 { 0.5f32.powf(i.dt / p.settle_halflife) } else { 0.0 };
        if self.offset.abs() < OFFSET_EPS {
            self.offset = 0.0;
        }
        // Never a clip over itself: the graph leaves the last one first.
        if p.on && i.stands && i.playing.is_none() && self.refused.is_none() {
            self.start(i, p);
        }
    }

    /// The running turn after this frame; `None`: interrupted.
    fn go_on(&mut self, mut r: Run, i: &TurnInput, p: &BodyTurnParams) -> Option<Run> {
        r.angle += wrap_angle(i.goal - r.goal);
        r.goal = i.goal;
        if !p.on || !i.stands || (r.angle - r.asked).abs() > p.slack {
            return None;
        }
        let clip = i.clips.get(r.clip)?;
        match (i.playing, r.waiting) {
            // The graph updates after this and not every frame (animation LOD): lead its playhead, smoothly.
            (Some((c, t)), _) if c == r.clip => {
                r.waiting = None;
                r.time = (r.time + i.dt).clamp(t, t + 3.0 * i.dt).min(clip.duration);
            }
            // The graph left the clip (a hit, a fall), or plays another.
            (_, None) => return None,
            (_, Some(waited)) if waited + i.dt > p.join => {
                self.refused = Some(i.goal);
                return None;
            }
            (_, Some(waited)) => r.waiting = Some(waited + i.dt),
        }
        Some(r)
    }

    fn start(&mut self, i: &TurnInput, p: &BodyTurnParams) {
        let from = i.drawn;
        let angle = wrap_angle(i.goal - from);
        if angle.abs() < p.min_angle {
            return;
        }
        // The clip nearest by ratio: the planted feet take (ratio - 1) of the body's turn over them.
        let stretch = |c: &TurnClip| (angle / c.yaw).max(c.yaw / angle);
        let best = i.clips.iter().enumerate().filter(|(_, c)| c.yaw * angle > 0.0).min_by(|(_, a), (_, b)| stretch(a).total_cmp(&stretch(b)));
        if let Some((clip, _)) = best.filter(|(_, c)| stretch(c) <= p.max_stretch) {
            self.offset = wrap_angle(from - i.yaw);
            self.holds_feet = true;
            self.run = Some(Run { clip, from, angle, asked: angle, goal: i.goal, time: 0.0, waiting: Some(0.0) });
        } else {
            // It turns without one to the end, never into a clip halfway.
            self.refused = Some(i.goal);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI};

    use super::*;

    const DT: f32 = 1.0 / 60.0;
    const CLIPS: [TurnClip; 4] = [
        TurnClip { yaw: FRAC_PI_2, duration: 1.6 },
        TurnClip { yaw: -FRAC_PI_2, duration: 1.6 },
        TurnClip { yaw: PI, duration: 2.0 },
        TurnClip { yaw: -PI, duration: 2.0 },
    ];

    /// A mover that turns at once and a graph that plays what it is asked for, a frame later.
    struct Rig {
        turn: BodyTurn,
        yaw: f32,
        goal: f32,
        playing: Option<(usize, f32)>,
        enters: bool,
        params: BodyTurnParams,
    }

    impl Rig {
        fn new(goal: f32) -> Self {
            Self { turn: BodyTurn::default(), yaw: 0.0, goal, playing: None, enters: true, params: BodyTurnParams::default() }
        }

        fn frame(&mut self, stands: bool) {
            let drawn = self.drawn();
            self.yaw += wrap_angle(self.goal - self.yaw) * 0.2;
            let input = TurnInput { yaw: self.yaw, drawn, goal: self.goal, stands, clips: &CLIPS, playing: self.playing, dt: DT };
            self.turn.step(&input, |c, t| CLIPS[c].yaw * (t / CLIPS[c].duration), &self.params);
            self.playing = match (self.turn.clip().filter(|_| self.enters), self.playing) {
                (Some(c), Some((was, t))) if c == was => Some((c, t + DT)),
                (Some(c), _) => Some((c, 0.0)),
                (None, _) => None,
            };
        }

        fn drawn(&self) -> f32 {
            self.yaw + self.turn.offset()
        }
    }

    #[test]
    fn the_clip_of_the_nearest_angle_pays_the_whole_offset_back() {
        for (deg, clip) in [(60.5f32, 0), (90.0, 0), (125.0, 0), (130.0, 2), (179.0, 2), (-90.0, 1), (-120.0, 1), (-170.0, 3)] {
            let mut r = Rig::new(deg.to_radians());
            r.frame(true);
            assert_eq!(r.turn.clip(), Some(clip), "{deg}");
            let mut last = r.drawn();
            let mut frames = 0;
            while r.turn.turning() {
                r.frame(true);
                let step = wrap_angle(r.drawn() - last);
                assert!(step * deg >= -1e-3 && step.abs() < 0.06, "{deg}: smooth, one way round ({step})");
                last = r.drawn();
                frames += 1;
                assert!(frames < 200, "{deg}: it ends");
            }
            assert!(!r.turn.turning());
            assert!(wrap_angle(r.drawn() - r.goal).abs() < 2e-3, "{deg}");
            #[allow(clippy::cast_precision_loss)]
            let secs = frames as f32 * DT;
            assert!((secs - CLIPS[clip].duration).abs() < 0.2, "{deg}: the clip's own time, {secs}");
        }
    }

    #[test]
    fn small_turns_and_the_switch_leave_the_body_on_the_mover() {
        let mut small = Rig::new(55f32.to_radians());
        let mut off = Rig::new(PI * 0.9);
        off.params.on = false;
        for _ in 0..120 {
            small.frame(true);
            off.frame(true);
            assert!(!small.turn.turning() && !off.turn.turning());
        }
    }

    /// A body with only the 90s: a half turn is too far for them and stays the mover's to the end.
    #[test]
    fn a_turn_past_the_stretch_limit_plays_no_clip_even_halfway() {
        let (mut turn, mut yaw, goal) = (BodyTurn::default(), 0.0f32, 3.0f32);
        let p = BodyTurnParams::default();
        for _ in 0..120 {
            let drawn = yaw;
            yaw += wrap_angle(goal - yaw) * 0.1;
            let input = TurnInput { yaw, drawn, goal, stands: true, clips: &CLIPS[..2], playing: None, dt: DT };
            turn.step(&input, |c, t| CLIPS[c].yaw * (t / CLIPS[c].duration), &p);
            assert_eq!((turn.offset(), turn.clip()), (0.0, None));
        }
        assert!(turn.idle(yaw, goal, &p), "and it may turn again");
    }

    /// The feet's hold ends a step after the clip, also when nothing is left to settle.
    #[test]
    fn a_turn_that_ends_lets_the_feet_go() {
        let mut r = Rig::new(FRAC_PI_2);
        while r.turn.clip().is_some() || !r.turn.holds_feet() {
            r.frame(true);
        }
        assert!(!r.turn.idle(r.drawn(), r.goal, &r.params), "one more step is due");
        r.frame(true);
        assert!(!r.turn.holds_feet() && r.turn.clip_yaw() == 0.0);
    }

    /// The feet are told the clip's own turn, not the stretched one.
    #[test]
    fn the_clip_yaw_sums_to_the_clips_own_angle() {
        let mut r = Rig::new(120f32.to_radians());
        let mut sum = 0.0;
        for _ in 0..200 {
            r.frame(true);
            sum += r.turn.clip_yaw();
        }
        assert!((sum - FRAC_PI_2).abs() < 1e-3, "{sum}");
        assert!(r.turn.clip_yaw().abs() < f32::EPSILON);
    }

    #[test]
    fn every_interruption_ends_at_zero() {
        type Break = fn(&mut Rig) -> bool;
        let breaks: [(&str, Break); 4] = [
            ("it walks or plays something else", |_| false),
            ("a hit takes the graph", |r| {
                r.enters = false;
                r.playing = None;
                true
            }),
            ("the switch", |r| {
                r.params.on = false;
                true
            }),
            ("a small new order", |r| {
                r.goal = 0.3;
                true
            }),
        ];
        for (name, brk) in breaks {
            let mut r = Rig::new(PI * 0.9);
            for _ in 0..40 {
                r.frame(true);
            }
            assert!(r.turn.offset().abs() > 0.5, "{name}: mid-turn");
            assert!(r.turn.holds_feet(), "{name}");
            let stands = brk(&mut r);
            let gave_up = (0..3).filter(|_| {
                r.frame(stands);
                r.turn.gave_up()
            });
            assert_eq!(gave_up.count(), 1, "{name}: the feet are told once");
            for _ in 0..290 {
                r.frame(stands);
            }
            assert_eq!((r.turn.offset(), r.turn.clip()), (0.0, None), "{name}");
        }
    }

    #[test]
    fn a_new_order_mid_turn_plays_its_own_clip_from_where_the_body_is() {
        let mut r = Rig::new(FRAC_PI_2);
        for _ in 0..30 {
            r.frame(true);
        }
        r.goal = -FRAC_PI_2;
        let before = r.drawn();
        let mut clips = Vec::new();
        for _ in 0..300 {
            r.frame(true);
            clips.extend(r.turn.clip().filter(|c| clips.last() != Some(c)));
        }
        assert!(before > 0.1);
        assert!(clips.iter().any(|&c| CLIPS[c].yaw < 0.0), "{clips:?}");
        assert!(!r.turn.turning());
        assert!(wrap_angle(r.drawn() - r.goal).abs() < 2e-3);
    }

    #[test]
    fn a_clip_that_never_starts_is_asked_for_once() {
        let mut r = Rig::new(FRAC_PI_2);
        r.enters = false;
        let mut asked = 0;
        let mut was = None;
        for _ in 0..300 {
            r.frame(true);
            asked += usize::from(r.turn.clip().is_some() && was.is_none());
            was = r.turn.clip();
        }
        assert_eq!((asked, r.turn.offset()), (1, 0.0));
    }
}
