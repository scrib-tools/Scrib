//! The verb `fight`: beats one foe, as well as the skill says.
//!
//! Where the foe is is known at once (eyes follow a body well), but a change in what it does only after the player's reaction
//! time. So a foe that winds up is still "recovering" to a slow player, who walks into the blow.

use std::collections::{BTreeSet, VecDeque};

use glam::Vec2;
use serde::Deserialize;
use sf_action::{ActionClass, CharacterId, LockRequest, Tick};

use crate::skill::around;
use crate::{Dice, Doing, Hands, How, Progress, Seen, Sight, Skill};

/// How long a finger stays on a button, ticks.
pub(crate) const PRESS_TICKS: u32 = 3; // tunables: const (long enough to be a press, shorter than any hold)
/// Off the wanted distance by less than this one stands still, m.
const STILL_M: f32 = 0.15; // tunables: const (a hand's width: else the stick flips every tick)
/// The view is on somebody within this, radians.
pub(crate) const ON_IT: f32 = 0.2; // tunables: const (inside any lock-on's cone)

/// Nobody left in view for so long: the fight is over, ticks.
const EMPTY_TICKS: u32 = 240; // tunables: const (a full look round at the slowest turn a skill has, and a little)

/// `with: (foe: "<name>")`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FightArgs {
    /// The foe by its name; of several, the nearest.
    pub foe: String,
    /// Fights on for so many ticks against everybody of that name, one after the other, and is done then or once nobody of them is left. If none was seen at
    /// all, it fails. None: until the first of them is dead.
    #[serde(default)]
    pub for_ticks: Option<u32>,
    /// With `for_ticks`: so many of them there are, so the fight is over as soon as that many lie dead. Else it ends after a look all round.
    #[serde(default)]
    pub of: Option<usize>,
}

/// A change in what the foe does, and when the player will have noticed it.
#[derive(Clone, Copy, Debug)]
struct Change {
    doing: Doing,
    since: Tick,
    noticed: Tick,
}

/// One fight (module docs).
#[derive(Clone, Debug)]
pub struct Fight {
    args: FightArgs,
    skill: Skill,
    dice: Dice,
    foe: Option<CharacterId>,
    /// The oldest is what the player believes.
    changes: VecDeque<Change>,
    /// The attack the last defence roll was for, and how it fell.
    answered: Option<(Tick, bool)>,
    /// The foe's move the player goes in on, and the swings made in it.
    opening: Option<(Tick, u32)>,
    pressed: Option<Tick>,
    next_press: Option<Tick>,
    aim_error: f32,
    began: Option<Tick>,
    /// When a living foe was last in view, in a fight for a time.
    saw: Option<Tick>,
    /// Who was seen dead, in a fight for a time.
    fallen: BTreeSet<CharacterId>,
}

impl Fight {
    #[must_use]
    pub fn new(args: FightArgs, skill: Skill, dice: Dice) -> Self {
        Self { args, skill, dice, foe: None, changes: VecDeque::new(), answered: None, opening: None, pressed: None, next_press: None, aim_error: 0.0, began: None, saw: None, fallen: BTreeSet::new() }
    }

    /// One tick: what the hands do, and how far the fight is.
    pub fn tick(&mut self, sight: &Sight) -> (Hands, Progress) {
        let mut hands = Hands::default();
        if !sight.me.alive {
            return (hands, Progress::Failed("the player died".to_owned()));
        }
        if let Some(most) = self.args.for_ticks {
            if sight.seen.iter().any(|s| s.name == self.args.foe && s.doing != Doing::Dead) {
                self.saw = Some(sight.tick);
            }
            self.fallen.extend(sight.seen.iter().filter(|s| s.name == self.args.foe && s.doing == Doing::Dead).map(|s| s.id));
            if self.args.of.is_some_and(|of| self.fallen.len() >= of) {
                return (hands, Progress::Done);
            }
            let up = sight.tick.since(*self.began.get_or_insert(sight.tick)) >= most;
            match self.saw {
                None if up => return (hands, Progress::Failed(format!("no {:?} came into view in {most} ticks: there was no fight", self.args.foe))),
                Some(saw) if up || sight.tick.since(saw) >= EMPTY_TICKS => return (hands, Progress::Done),
                _ => {}
            }
            // The one it was at is dead or out of sight: whoever is nearest now.
            if self.foe.is_some() && !sight.seen.iter().any(|s| Some(s.id) == self.foe && s.doing != Doing::Dead) {
                self.changes.clear();
                (self.foe, self.answered, self.opening, self.pressed) = (None, None, None, None);
            }
        }
        if self.foe.is_none() {
            let there = sight.seen.iter().filter(|s| s.name == self.args.foe && s.doing != Doing::Dead);
            self.foe = there.min_by(|a, b| a.gap.total_cmp(&b.gap)).map(|s| s.id);
        }
        let Some(foe) = sight.seen.iter().find(|s| Some(s.id) == self.foe) else {
            // Nobody there: look round.
            hands.view = Some(self.skill.turned_round(sight.me.view));
            return (hands, Progress::Going);
        };
        if foe.doing == Doing::Dead {
            return (hands, Progress::Done);
        }
        let toward = Vec2::new(foe.to.x, foe.to.z).normalize_or(Vec2::Y);
        let yaw = toward.x.atan2(toward.y);
        self.look(sight, yaw, &mut hands);
        let (doing, since) = self.believed(sight.tick, foe);
        if matches!(doing, Doing::WindingUp | Doing::Striking | Doing::Casting) && self.defends(since) {
            self.pressed = None;
            match self.skill.defends.how {
                How::Guard => hands.held.insert(ActionClass::Guard),
                // Back, never nearer.
                How::StepBack if foe.gap < self.skill.stands_m => hands.stick = -toward,
                How::StepBack => {}
            }
            return (hands, Progress::Going);
        }
        self.attack(sight.tick, foe.gap, toward, (doing, since), &mut hands);
        (hands, Progress::Going)
    }

    /// The view follows the foe, or the lock does it.
    fn look(&self, sight: &Sight, yaw: f32, hands: &mut Hands) {
        let me = &sight.me;
        if self.skill.locks_on && me.can_lock {
            if me.locked == self.foe {
                return;
            }
            if me.locked.is_some() || around(yaw - me.view.yaw).abs() < ON_IT {
                hands.lock = LockRequest::Toggle;
            }
        }
        hands.view = Some(self.skill.turned(me.view, yaw));
    }

    /// What the player believes the foe does: the latest change they had the time to notice.
    fn believed(&mut self, now: Tick, foe: &Seen) -> (Doing, Tick) {
        if self.changes.back().is_none_or(|c| (c.doing, c.since) != (foe.doing, foe.since)) {
            let late = if self.changes.is_empty() { 0 } else { self.dice.ticks(self.skill.reaction_ticks, self.skill.reaction_spread_ticks) };
            self.changes.push_back(Change { doing: foe.doing, since: foe.since, noticed: Tick(now.0.wrapping_add(late)) });
        }
        while self.changes.get(1).is_some_and(|c| c.noticed <= now) {
            self.changes.pop_front();
        }
        self.changes.front().map_or((foe.doing, foe.since), |c| (c.doing, c.since))
    }

    /// Rolled once for each attack.
    fn defends(&mut self, attack: Tick) -> bool {
        if let Some((of, does)) = self.answered
            && of == attack
        {
            return does;
        }
        let does = self.dice.chance(self.skill.defends.chance);
        self.answered = Some((attack, does));
        does
    }

    /// Goes in and swings while the foe leaves an opening, else keeps the distance.
    fn attack(&mut self, now: Tick, gap: f32, toward: Vec2, (doing, since): (Doing, Tick), hands: &mut Hands) {
        let swings = &self.skill.swings;
        if self.opening.is_none_or(|(of, _)| of != since) {
            self.opening = Some((since, 0));
        }
        let made = self.opening.map_or(0, |(_, n)| n);
        let goes_in = swings.into.contains(&doing) && made < swings.most;
        // The aim holds until the finger is up again.
        let aimed = Vec2::from_angle(self.aim_error).rotate(toward);
        if let Some(down) = self.pressed {
            hands.stick = aimed;
            if now.since(down) < PRESS_TICKS {
                hands.held.insert(ActionClass::Light);
            } else {
                self.pressed = None;
            }
        } else if goes_in && gap <= swings.at_m {
            if self.next_press.is_none_or(|t| t <= now) {
                self.aim_error = self.dice.error(swings.aim_error_deg.to_radians());
                self.next_press = Some(Tick(now.0.wrapping_add(self.dice.ticks(swings.every_ticks, swings.spread_ticks).max(PRESS_TICKS + 1))));
                self.pressed = Some(now);
                self.opening = Some((since, made + 1));
                hands.held.insert(ActionClass::Light);
            }
            hands.stick = aimed;
        } else {
            // Waiting, one goes no nearer, but gives no ground either: backing off from whoever only comes closer has no end.
            let wanted = if goes_in { swings.at_m - STILL_M } else { self.skill.stands_m };
            if gap - wanted > STILL_M {
                hands.stick = toward;
            }
        }
    }
}
