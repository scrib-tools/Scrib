//! What a failed step looked like, to read without having been there.

use std::fmt;

use sf_action::TICK_HZ;

use crate::{EventLog, Failure, Sight, Step};

/// So much of the log before the end, seconds.
const LAST_S: u32 = 10; // tunables: const (a page to read; the whole log is the runner's)

/// The page about a failed step: which, why, where, what stood on the screens, who was in view, what had just happened.
#[derive(Clone, Copy, Debug)]
pub struct Report<'a> {
    pub name: &'a str,
    pub seed: u64,
    pub failure: &'a Failure,
    /// As the file has it.
    pub step: &'a Step,
    /// In the tick it failed.
    pub sight: &'a Sight,
    pub log: &'a EventLog,
}

impl fmt::Display for Report<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { name, seed, failure, step, sight, log } = self;
        writeln!(f, "playtest {name}, seed {seed}: {failure}")?;
        writeln!(f, "  with: {}", step.with.get_ron().trim())?;
        writeln!(f, "  expect: {:?}", step.expect)?;
        let (me, view) = (&sight.me, sight.me.view);
        writeln!(f, "\nthe player: at {:.2} {:.2} {:.2}, looks to yaw {:.0} pitch {:.0} degrees{}", me.at.x, me.at.y, me.at.z, view.yaw.to_degrees(), view.pitch.to_degrees(), if me.alive { "" } else { ", dead or not there" })?;
        if let Some(locked) = me.locked {
            writeln!(f, "  locked on {}", locked.0)?;
        }
        writeln!(f, "\nin view: {}", if sight.seen.is_empty() { "nobody" } else { "" })?;
        for s in &sight.seen {
            writeln!(f, "  {}#{}: {:?} since tick {}, {:.2} m off, {:.2} m of air", s.name, s.id.0, s.doing, s.since.0, s.to.length(), s.gap)?;
        }
        let screen = &sight.screen;
        writeln!(f, "\nscreens open: {:?}", screen.open)?;
        for line in &screen.lines {
            writeln!(f, "  {}: {:?}", if line.screen.is_empty() { "(notice)" } else { &line.screen }, line.words)?;
        }
        writeln!(f, "prompt: {:?}", screen.prompt)?;
        writeln!(f, "to choose from:")?;
        for row in &screen.rows {
            writeln!(f, "  {} {:?}{}", if screen.lit == Some(row.id) { ">" } else { " " }, row.words, if row.greyed { " (greyed out)" } else { "" })?;
        }
        writeln!(f, "\nthe last {LAST_S} seconds (tick, what):")?;
        let from = failure.tick.0.saturating_sub(LAST_S * TICK_HZ);
        for event in log.0.iter().filter(|e| e.tick.0 >= from) {
            writeln!(f, "  {event}")?;
        }
        Ok(())
    }
}
