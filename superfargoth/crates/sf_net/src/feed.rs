//! The host's side of a guest's commands. A guest numbers them by its own ticks and they come when they come; the host takes
//! exactly one every tick of its own.
//!
//! The first few wait ([`Settings::reserve`]), so that small delays are not seen. Where one is missing, the last is repeated
//! for a moment and then nothing is pressed ([`CommandFeed`]); after that the reserve fills up again, which moves the guest a
//! little further back for good. A burst after a break leaves too many: two of them become one, with the presses of both, first
//! as many as were made up in the break, then slowly until the reserve is left.

use std::collections::VecDeque;

use sf_action::{Command, CommandFeed, LockRequest, PlayerId, Tick};

use crate::tunables::Settings;
use crate::wire::sound;

/// More waiting than this is no game any more: the oldest go.
const MOST: usize = 600; // tunables: const (ten seconds of memory a guest may fill)

/// One guest's commands (module docs).
#[derive(Clone, Debug, Default)]
pub struct HostFeed {
    /// Not taken yet, by the guest's ticks.
    waiting: VecDeque<Command>,
    /// Says what a missing one is, by the host's ticks.
    feed: CommandFeed,
    /// The newest tick of the guest's that was taken.
    ack: Option<Tick>,
    /// Commands are taken: the reserve was full once and has not run out since.
    flows: bool,
    /// Ticks the host made up and the guest has sent since, or will.
    owed: u32,
    /// Host ticks of the present look at how many wait, and the fewest in it.
    look: (u32, usize),
}

impl HostFeed {
    /// Takes in what a packet brought; what is known already, or makes no sense, is left out.
    pub fn hear(&mut self, commands: impl IntoIterator<Item = Command>) {
        for command in commands.into_iter().filter(sound) {
            if self.ack.is_some_and(|ack| !after(command.tick, ack)) {
                continue;
            }
            let at = self.waiting.iter().rposition(|w| !after(w.tick, command.tick));
            if at.is_none_or(|i| self.waiting[i].tick != command.tick) {
                self.waiting.insert(at.map_or(0, |i| i + 1), command);
            }
        }
        while self.waiting.len() > MOST {
            self.waiting.pop_front();
        }
    }

    /// The newest of the guest's ticks that is in what [`Self::take`] gave so far.
    #[must_use]
    pub fn ack(&self) -> Option<Tick> {
        self.ack
    }

    /// How many wait.
    #[must_use]
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }

    /// What `player` does in the host's tick `now`. Once a tick.
    pub fn take(&mut self, now: Tick, player: PlayerId, settings: &Settings) -> Command {
        let reserve = settings.reserve as usize;
        self.flows = if self.flows { !self.waiting.is_empty() } else { self.waiting.len() > reserve };
        if self.flows && let Some(first) = self.waiting.pop_front() {
            let shorten = self.shorten(reserve, settings.shorten);
            let command = match self.waiting.front().copied() {
                Some(second) if shorten => {
                    self.waiting.pop_front();
                    both(&first, &second)
                }
                _ => first,
            };
            self.ack = Some(command.tick);
            self.feed.insert(Command { tick: now, ..command });
        } else if self.ack.is_some() {
            self.owed += 1;
            self.look = (0, usize::MAX);
        }
        Command { player: Some(player), ..self.feed.take(now) }
    }

    /// Whether the command just popped and the next become one.
    fn shorten(&mut self, reserve: usize, look: u32) -> bool {
        let left = self.waiting.len();
        let more = left > reserve;
        if more && self.owed > 0 {
            self.owed -= 1;
            return true;
        }
        let (ticks, fewest) = self.look;
        self.look = (ticks + 1, if ticks == 0 { left } else { fewest.min(left) });
        if self.look.0 < look {
            return false;
        }
        // What was made up and never came late is not owed any more.
        self.owed = 0;
        let too_many = self.look.1 > reserve;
        self.look = (0, usize::MAX);
        more && too_many
    }
}

/// Whether `a` is later than `b`, over the counter's wrap too.
#[must_use]
pub fn after(a: Tick, b: Tick) -> bool {
    let ahead = a.since(b);
    ahead != 0 && ahead < u32::MAX / 2
}

/// Two ticks in one: where the second goes, with every press and release of both.
fn both(first: &Command, second: &Command) -> Command {
    let mut one = *second;
    one.buttons.pressed = first.buttons.pressed.union(second.buttons.pressed);
    one.buttons.released = first.buttons.released.union(second.buttons.released);
    if one.lock_request == LockRequest::None {
        one.lock_request = first.lock_request;
    }
    one
}

#[cfg(test)]
mod tests {
    use glam::Vec2;
    use sf_action::{ActionClass, ButtonEdges, ClassSet};

    use super::*;

    const SETTINGS: fn() -> Settings = || Settings { reserve: 2, shorten: 10, ..Settings::default() };

    /// The guest walks; at `jumps` it presses jump.
    fn command(tick: u32, jumps: &[u32]) -> Command {
        let pressed = if jumps.contains(&tick) { ClassSet::of(&[ActionClass::Jump]) } else { ClassSet::EMPTY };
        Command { tick: Tick(tick), stick: Vec2::Y, buttons: ButtonEdges { pressed, held: pressed, released: ClassSet::EMPTY }, ..Command::default() }
    }

    /// Plays 200 host ticks: `arrives(t)` is the host tick at which the packet of the guest's tick `t` is there (`None`:
    /// lost), which holds the newest `repeats`. What the host took, tick by tick, with what was acknowledged then.
    fn play(repeats: u32, jumps: &[u32], arrives: impl Fn(u32) -> Option<u32>) -> (Vec<(Command, Option<Tick>)>, HostFeed) {
        let (mut feed, player) = (HostFeed::default(), PlayerId::new(1).unwrap());
        let taken = (0..200).map(|now| {
            for t in (0..200).filter(|t| arrives(*t) == Some(now)) {
                feed.hear((t.saturating_sub(repeats - 1)..=t).map(|t| command(t, jumps)));
            }
            let c = feed.take(Tick(1000 + now), player, &SETTINGS());
            (c, feed.ack())
        });
        (taken.collect(), feed)
    }

    fn jumps_in(taken: &[(Command, Option<Tick>)]) -> usize {
        taken.iter().filter(|(c, _)| c.pressed(ActionClass::Jump)).count()
    }

    fn walked(taken: &[(Command, Option<Tick>)]) -> usize {
        taken.iter().filter(|(c, _)| c.stick != Vec2::ZERO).count()
    }

    #[test]
    fn on_a_steady_line_each_command_is_taken_once_behind_the_reserve() {
        let (taken, feed) = play(1, &[50], |t| Some(t + 5));
        // The third arrives in host tick 7, and with it the first is taken.
        for (now, (c, ack)) in taken.iter().enumerate() {
            let guest = u32::try_from(now).unwrap().checked_sub(7).map(Tick);
            assert_eq!((c.tick, *ack), (Tick(1000 + u32::try_from(now).unwrap()), guest));
            assert_eq!(c.player, PlayerId::new(1));
        }
        assert_eq!((jumps_in(&taken), feed.waiting()), (1, 2));
    }

    #[test]
    fn lost_packets_lose_nothing_while_the_next_repeats_them() {
        // Two of three are lost.
        let (taken, _) = play(4, &[50, 51, 52, 90], |t| (t % 3 == 0).then_some(t + 5));
        assert_eq!(jumps_in(&taken), 4);
        let acks: Vec<_> = taken.iter().filter_map(|(_, ack)| *ack).collect();
        assert!(acks.windows(2).all(|w| w[1].since(w[0]) <= 1), "{acks:?}");
    }

    #[test]
    fn after_a_break_the_burst_is_made_up_for_and_no_press_is_lost() {
        // What was sent in 60..80 comes in one heap at 85.
        let (taken, feed) = play(1, &[62, 70, 79], |t| Some(if (60..80).contains(&t) { 85 } else { t + 5 }));
        assert_eq!(jumps_in(&taken), 3);
        // The host walked on for a moment, then stood; the 20 ticks it lacked were run through in fewer.
        let (last, ack) = taken[199];
        assert_eq!((last.tick, ack), (Tick(1199), Some(Tick(192))), "it is as near as before");
        assert_eq!(feed.waiting(), 2);
        let stood = taken[7..].iter().filter(|(c, _)| c.stick == Vec2::ZERO).count();
        assert_eq!(stood, 20 - 2 - 6, "of a break of 20 the reserve hid two and the repeats (sf_action's REPEAT_MISSING_TICKS) six");
    }

    #[test]
    fn a_short_break_is_walked_through_and_costs_no_way() {
        let (smooth, _) = play(1, &[], |t| Some(t + 5));
        let (taken, _) = play(1, &[], |t| Some(if (60..65).contains(&t) { 71 } else { t + 5 }));
        assert_eq!(walked(&taken), walked(&smooth));
        assert_eq!(taken[199].1, smooth[199].1);
    }

    #[test]
    fn a_line_that_gets_longer_only_answers_later() {
        let (taken, feed) = play(1, &[100], |t| Some(if t < 60 { t + 5 } else { t + 15 }));
        assert_eq!((jumps_in(&taken), feed.waiting()), (1, 2));
        assert_eq!(taken[199].1, Some(Tick(199 - 17)));
    }

    #[test]
    fn a_queue_that_stays_long_is_shortened_without_a_press_lost() {
        let all: Vec<u32> = (20..100).step_by(2).collect();
        // The line is ten ticks shorter from 60 on.
        let (taken, feed) = play(1, &all, |t| Some(if t < 60 { (t + 15).min(74) } else { t + 5 }));
        let pressed: usize = jumps_in(&taken);
        assert!(feed.waiting() <= 4, "{} wait", feed.waiting());
        // Two presses can fall into one tick only where neighbours press, and here none do.
        assert_eq!(pressed, all.len());
    }

    #[test]
    fn silence_presses_nothing() {
        let (taken, _) = play(1, &[], |t| (t < 50).then_some(t + 5));
        let (last, _) = taken[199];
        assert_eq!((last.stick, last.buttons), (Vec2::ZERO, ButtonEdges::default()));
        assert_eq!(HostFeed::default().take(Tick(3), PlayerId::HOST, &SETTINGS()).stick, Vec2::ZERO);
    }

    #[test]
    fn nonsense_and_old_ticks_are_not_heard() {
        let mut feed = HostFeed::default();
        feed.hear([Command { stick: Vec2::splat(99.0), ..command(1, &[]) }]);
        assert_eq!(feed.waiting(), 0);
        feed.hear((1..=5).chain(1..=5).map(|t| command(t, &[])));
        assert_eq!(feed.waiting(), 5);
        assert_eq!(feed.take(Tick(9), PlayerId::HOST, &SETTINGS()).tick, Tick(9));
        feed.hear([command(1, &[])]);
        assert_eq!((feed.waiting(), feed.ack()), (4, Some(Tick(1))));
        feed.hear((10..2000).map(|t| command(t, &[])));
        assert_eq!(feed.waiting(), MOST);
    }
}
