use bevy_math::Vec3;
use sf_effects_bevy::sf_effects::{EffectEntry, EffectKey, Range, SourceClass, SourceDef};
use sf_records::RecordId;

use super::{CastSettings, leaves_as, next_source, touch_target};

fn def(class: SourceClass, ranges: &[Range]) -> SourceDef {
    let entry = |range: &Range| EffectEntry { effect: EffectKey::new("made_up"), arg: None, range: *range, area: 0.0, duration: 0.0, magnitude: (1.0, 1.0) };
    SourceDef::new("made up", class, ranges.iter().map(entry).collect())
}

#[test]
fn the_first_entry_says_how_a_spell_leaves_the_hand() {
    use Range::{OnSelf, Target, Touch};
    assert_eq!(leaves_as(&def(SourceClass::Cast, &[Touch, OnSelf]), true), Some("touch"));
    assert_eq!(leaves_as(&def(SourceClass::Power, &[OnSelf]), true), Some("self"));
    assert_eq!(leaves_as(&def(SourceClass::Cast, &[Target, OnSelf]), true), Some("target"), "the first entry names it");
    assert_eq!(leaves_as(&def(SourceClass::Cast, &[Target]), true), Some("target"), "a bolt alone");
    assert_eq!(leaves_as(&def(SourceClass::Innate, &[OnSelf]), true), None, "an ability is not cast");
    assert_eq!(leaves_as(&def(SourceClass::Cast, &[]), true), None);
    // Without bolts only what is target entries alone is not offered.
    assert_eq!(leaves_as(&def(SourceClass::Cast, &[Target, Target]), false), None);
    assert_eq!(leaves_as(&def(SourceClass::Cast, &[Target, OnSelf]), false), Some("target"));
    assert_eq!(leaves_as(&def(SourceClass::Cast, &[Touch]), false), Some("touch"));
}

#[test]
fn the_next_spell_goes_round_the_offered_ones() {
    let known = ["a", "b", "c", "d"].map(RecordId::new);
    let offered = |id: &RecordId| *id != known[1];
    assert_eq!(next_source(&known, None, offered), Some(&known[0]));
    assert_eq!(next_source(&known, Some(&known[0]), offered), Some(&known[2]), "skips what is not offered");
    assert_eq!(next_source(&known, Some(&known[3]), offered), Some(&known[0]), "round");
    assert_eq!(next_source(&known, Some(&known[0]), |id| *id == known[0]), Some(&known[0]), "alone: itself");
    assert_eq!(next_source(&known, None, |_| false), None);
}

#[test]
fn a_touch_lands_on_the_nearest_fighter_in_front() {
    let s = CastSettings { reach_m: 2.0, half_angle_deg: 45.0, name_shown_s: 0.0 };
    let ahead = sf_controller::forward(0.0);
    let side = Vec3::new(-ahead.z, 0.0, ahead.x);
    let touch = |bodies: &[(&'static str, Vec3)]| touch_target(Vec3::ZERO, 0.0, &s, bodies.iter().copied());
    assert_eq!(touch(&[("far", ahead * 1.9), ("near", ahead * 1.0)]), Some("near"));
    assert_eq!(touch(&[("behind", -ahead), ("beside", side), ("out of reach", ahead * 2.1)]), None);
    assert_eq!(touch(&[("a step up", ahead + Vec3::Y * 0.5)]), Some("a step up"));
}
