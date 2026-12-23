//! What needs no running game; the rest is played in `sf_sample` (`tests/it/playtest.rs`).

use super::*;

#[test]
fn a_caster_is_seen_to_cast_until_the_spell_is_out() {
    let release = Some(ClockTime(40 * ClockTime::TICK.0));
    let at = |ticks: u32| ClockTime(ticks * ClockTime::TICK.0);
    // `phase_of` reads a casting move as idle, whatever its time.
    assert_eq!(move_of(TargetPhase::Idle, release, at(0)), Doing::Casting);
    assert_eq!(move_of(TargetPhase::Idle, release, at(39)), Doing::Casting);
    assert_eq!(move_of(TargetPhase::Idle, release, at(40)), Doing::Recovering);
    assert_eq!(move_of(TargetPhase::Casting, None, at(0)), Doing::Casting);
    assert_eq!(move_of(TargetPhase::Idle, None, at(0)), Doing::Nothing);
    assert_eq!(move_of(TargetPhase::Active, None, at(0)), Doing::Striking);
}
