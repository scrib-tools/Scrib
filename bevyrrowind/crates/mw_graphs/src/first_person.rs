//! The first-person body file (`bevyrrowind/base/animation/first-person.ron`; superfargoth
//! `docs/specs/first-person-eye.md`): the joint the eye rides and the parts of the drawn body it keeps clear of,
//! and what the first-person arms play and when ([`ArmsMotion`]).

use serde::Deserialize;
use sf_anim::Clip;

use crate::names::Stance;

/// The VFS path of the file.
pub const FIRST_PERSON_PATH: &str = "animation/first-person.ron";

/// A part of the body: the joints at both ends and a radius, metres.
pub type Part = (String, String, f32);

/// The default is no file: a body whose eye is not on a drawn head, and arms that take the body's pose.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FirstPersonBody {
    /// The joint the eye rides.
    pub head: String,
    /// What a low eye keeps out of.
    pub body: Vec<Part>,
    /// What the dip of a landing stops short of.
    pub arms: Vec<Part>,
    /// What the first-person arms play.
    pub motion: ArmsMotion,
}

/// The first-person arms' own clips, and when they play.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArmsMotion {
    /// The joint of the arms' skeleton the clips were made around, and the eye from it (right, up, ahead, metres): the first
    /// that a skeleton has.
    pub camera: Vec<(String, (f32, f32, f32))>,
    /// The first joint of each arm, and the foot it swings ahead with (the end of a `step` event's payload).
    pub arms: Vec<(String, String)>,
    /// The clip event of a foot that lands.
    pub step: String,
    /// The moves that play the clips: rule ids, or `kind.*`. Any other takes the body's pose.
    pub clips: Vec<String>,
    /// While one of these holds the arms take the body's pose whatever the move.
    pub body_while: Vec<BodyWhile>,
    /// Poses over the clips, in step with the feet: the first that fits.
    pub strides: Vec<StrideOver>,
    /// What the arms play while the body plays a clip in a slot.
    pub moves: ArmsMoves,
}

/// The arms' clips for the body's one-off clips (a draw, an attack, a block), each stretched to the body's.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArmsMoves {
    /// Seconds into a clip (and from one to the next), and out of the last.
    pub blend_in: f32,
    pub blend_out: f32,
    /// The clip groups of what the main hand holds: a weapon type of the records, or [`EMPTY_HAND`]. The first group with a
    /// clip for the move is taken.
    pub sets: Vec<(String, Vec<String>)>,
    /// Events that mean the same moment on the body's clip and on the arms'.
    pub marks: Vec<(String, String)>,
    /// Where a hand is brought to while a clip's [`MoveClip::in_view`] asks for it.
    pub reach: Reach,
    /// Parameters, by the start of their name, the arms do not take from the body.
    pub own_params: Vec<String>,
    /// The first that fits; with none the arms take the body's pose.
    pub clips: Vec<MoveClip>,
}

/// A box before the eye (right, up, ahead, metres) a hand is brought to the edge of, by bending its arm.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reach {
    /// The hands' joints.
    pub hands: Vec<String>,
    pub low: (f32, f32, f32),
    pub high: (f32, f32, f32),
    /// Metres past the box a hand still goes.
    pub soft: f32,
}

/// What [`ArmsMoves::sets`] calls a hand with no weapon in it.
pub const EMPTY_HAND: &str = "Empty";
/// What [`MoveClip::clip`] has for the group of the weapon held.
const SET: &str = "{set}";

/// One pairing of a clip of the body with a clip of the arms.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveClip {
    /// The clip in the body's slot; one `*` stands for anything.
    pub body: String,
    /// The clip of the arms' graph; `{set}` is the group of the weapon held.
    pub clip: String,
    /// The part of it (none: from its start, to its end). The same moment twice holds that pose.
    #[serde(default)]
    pub from: Option<Moment>,
    #[serde(default)]
    pub to: Option<Moment>,
    /// How far the hands are brought into [`ArmsMoves::reach`] (a clip made out of view): (share of the body's clip, 0 to 1), eased
    /// between.
    #[serde(default)]
    pub in_view: Vec<(f32, f32)>,
    /// Where else the clip is, besides the marks: (share of the body's clip, share of this one's part).
    #[serde(default)]
    pub pace: Vec<(f32, f32)>,
    /// Only for these of the `{set}` groups (none: all).
    #[serde(default)]
    pub only: Vec<String>,
    /// Only with a thing (not a light) in the other hand.
    #[serde(default)]
    pub off_hand: bool,
}

impl MoveClip {
    /// [`Self::in_view`] at `share` of the body's clip.
    #[must_use]
    pub fn in_view_at(&self, share: f32) -> f32 {
        let after = self.in_view.iter().position(|k| k.0 > share).unwrap_or(self.in_view.len());
        match (after.checked_sub(1).and_then(|i| self.in_view.get(i)), self.in_view.get(after)) {
            (Some(a), Some(b)) => {
                let t = (share - a.0) / (b.0 - a.0).max(1e-6);
                a.1 + (b.1 - a.1) * t * t * (3.0 - 2.0 * t)
            }
            (Some(k), None) | (None, Some(k)) => k.1,
            (None, None) => 0.0,
        }
    }
}

/// A moment of a clip: an event's name and its payload (empty: any).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub enum Moment {
    Start(String, String),
    End(String, String),
}

impl Moment {
    fn of(&self, clip: &Clip) -> Option<f32> {
        let (Self::Start(name, payload) | Self::End(name, payload)) = self;
        let event = clip.events.iter().find(|e| e.name == *name && (payload.is_empty() || e.payload == *payload))?;
        if matches!(self, Self::End(..)) { event.end } else { Some(event.time) }
    }
}

/// The arms' clip time by the body's: pairs of seconds (the body's, the arms'), straight between them.
#[derive(Clone, Debug, PartialEq)]
pub struct Stretch(Vec<(f32, f32)>);

impl Stretch {
    /// The arms' clip time at `t` of the body's clip.
    #[must_use]
    pub fn at(&self, t: f32) -> f32 {
        let after = self.0.iter().position(|k| k.0 > t).unwrap_or(self.0.len());
        match (after.checked_sub(1).and_then(|i| self.0.get(i)), self.0.get(after)) {
            (Some(a), Some(b)) => a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0).max(1e-6),
            (Some(k), None) | (None, Some(k)) => k.1,
            (None, None) => 0.0,
        }
    }
}

impl ArmsMoves {
    /// The arms' clips that may go with `body` (a clip of the body's slots), best first. `weapon`: the type of the weapon
    /// held; `off_hand`: the other hand holds something.
    pub fn clips_for<'a>(&'a self, body: &'a str, weapon: Option<&'a str>, off_hand: bool) -> impl Iterator<Item = (&'a MoveClip, String)> {
        let held = weapon.unwrap_or(EMPTY_HAND);
        let sets = self.sets.iter().find(|(w, _)| w == held).map_or(&[][..], |(_, sets)| sets.as_slice());
        self.clips.iter().filter(move |c| (off_hand || !c.off_hand) && fits(&c.body, body)).flat_map(move |c| {
            let own = (!c.clip.contains(SET)).then(|| c.clip.clone());
            let by_set = own.is_none().then(|| sets.iter().filter(|set| c.only.is_empty() || c.only.contains(set)).map(|set| c.clip.replace(SET, set))).into_iter().flatten();
            own.into_iter().chain(by_set).map(move |clip| (c, clip))
        })
    }

    /// The part of `arms` that `entry` names over the whole of `body`, with the moments both have ([`Self::marks`]) at the same
    /// time. `None`: `arms` lacks an end of the part.
    #[must_use]
    pub fn stretch(&self, entry: &MoveClip, body: &Clip, arms: &Clip) -> Option<Stretch> {
        let end = |at: &Option<Moment>, whole: f32| at.as_ref().map_or(Some(whole), |m| m.of(arms));
        let (from, to) = (end(&entry.from, 0.0)?, end(&entry.to, arms.duration)?);
        let mut knots = Vec::new();
        for (ours, theirs) in &self.marks {
            let inside = |t: f32| (from..=to).contains(&t);
            let Some(a) = body.events.iter().find(|e| e.name == *ours) else { continue };
            let Some(b) = arms.events.iter().find(|e| e.name == *theirs && inside(e.time)) else { continue };
            knots.push((a.time, b.time));
            knots.extend(a.end.zip(b.end.filter(|t| inside(*t))));
        }
        knots.extend(entry.pace.iter().map(|(ours, theirs)| (ours * body.duration, from + theirs * (to - from))));
        knots.sort_by(|a, b| a.0.total_cmp(&b.0));
        // The ends, unless a mark sits on them; time never runs back.
        let mut all: Vec<(f32, f32)> = vec![(0.0, from)];
        for k in knots {
            let last = *all.last().expect("the start");
            if k.0 <= last.0 + 1e-4 {
                all.last_mut().expect("the start").1 = last.1.max(k.1);
            } else if k.1 >= last.1 {
                all.push(k);
            }
        }
        if all.last().is_some_and(|k| k.0 < body.duration - 1e-4) {
            all.push((body.duration, to));
        }
        Some(Stretch(all))
    }

    fn check(&self) -> Result<(), String> {
        let bad = self.clips.iter().find(|c| c.body.matches('*').count() > 1 || c.clip.is_empty());
        if let Some(c) = bad {
            return Err(format!("{FIRST_PERSON_PATH}: moves: {}: one `*` at most, and a clip", c.body));
        }
        let share = |v: f32| (0.0..=1.0).contains(&v);
        let keys = self.clips.iter().all(|c| c.in_view.iter().chain(&c.pace).all(|k| share(k.0) && share(k.1)) && c.in_view.is_sorted_by(|a, b| a.0 < b.0));
        let (r, at) = (&self.reach, |(x, y, z): (f32, f32, f32)| [x, y, z]);
        let room = at(r.low).into_iter().zip(at(r.high)).all(|(low, high)| low < high) && r.soft.is_finite() && r.soft >= 0.0;
        let blends = keys && room && [self.blend_in, self.blend_out].into_iter().all(|s| s.is_finite() && s >= 0.0);
        if blends { Ok(()) } else { Err(format!("{FIRST_PERSON_PATH}: moves: blends in seconds, `in_view` and `pace` in shares, the first going up, a box with room in it")) }
    }
}

/// `name` is `pattern`, in which one `*` stands for anything.
fn fits(pattern: &str, name: &str) -> bool {
    pattern.split_once('*').map_or(pattern == name, |(head, tail)| name.len() >= head.len() + tail.len() && name.starts_with(head) && name.ends_with(tail))
}

/// A reason for the body's pose.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub enum BodyWhile {
    /// This parameter of the body's graph is above 0.
    Param(String),
    /// A clip plays in this slot of the body's graph.
    Slot(String),
    /// A prop is carried.
    Carrying,
    /// A thing is being used.
    Using,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum StrideGait {
    Walk,
    Run,
    Sprint,
    Sneak,
}

/// The arms over their clips at one gait, degrees.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StrideOver {
    pub gait: StrideGait,
    /// The stances it is for ([`crate::names::Stance::name`]); none: all.
    #[serde(default)]
    pub stances: Vec<String>,
    /// The stance whose clips play instead of the own one's.
    #[serde(default)]
    pub plays: Option<String>,
    pub raise: f32,
    pub swing: f32,
    /// Hands outward, each to its own side.
    #[serde(default)]
    pub apart: f32,
    /// Both arms as one, not in turn.
    #[serde(default)]
    pub together: bool,
}

impl ArmsMotion {
    /// Whether a move (its rule id) plays the arms' own clips.
    #[must_use]
    pub fn has_clips(&self, rule: &str) -> bool {
        self.clips.iter().any(|c| fits(c, rule))
    }

    /// What lies over the clips at `gait` in `stance` (a value of the `stance` parameter).
    #[must_use]
    pub fn stride(&self, gait: StrideGait, stance: f32) -> Option<&StrideOver> {
        let is = |name: &String| stance_value(name).is_some_and(|v| (v - stance).abs() < 0.5);
        self.strides.iter().find(|s| s.gait == gait && (s.stances.is_empty() || s.stances.iter().any(is)))
    }

    fn check(&self) -> Result<(), String> {
        self.moves.check()?;
        let stances = self.strides.iter().flat_map(|s| s.stances.iter().chain(&s.plays));
        if let Some(name) = stances.into_iter().find(|name| stance_value(name).is_none()) {
            return Err(format!("{FIRST_PERSON_PATH}: no stance {name}"));
        }
        let finite = self.strides.iter().all(|s| [s.raise, s.swing, s.apart].iter().all(|a| a.is_finite()));
        if finite && !self.camera.is_empty() && !self.arms.is_empty() { Ok(()) } else { Err(format!("{FIRST_PERSON_PATH}: motion: a camera joint, arms and finite angles")) }
    }
}

/// The `stance` parameter of a stance's name.
#[must_use]
pub fn stance_value(name: &str) -> Option<f32> {
    Stance::ALL.into_iter().find(|s| s.name() == name).map(Stance::value)
}

impl FirstPersonBody {
    /// # Errors
    /// Text that is not the format, no head joint, or a radius that is not a positive length.
    pub fn parse(text: &str) -> Result<Self, String> {
        let body: Self = ron::from_str(text).map_err(|e| format!("{FIRST_PERSON_PATH}: {e}"))?;
        if body.head.is_empty() {
            return Err(format!("{FIRST_PERSON_PATH}: no head joint"));
        }
        match body.body.iter().chain(&body.arms).find(|p| !(p.2.is_finite() && p.2 > 0.0)) {
            Some((from, to, radius)) => Err(format!("{FIRST_PERSON_PATH}: {from} to {to}: radius {radius}")),
            None => body.motion.check().map(|()| body),
        }
    }
}

/// The shipped text.
pub fn builtin_first_person() -> String {
    mw_base::GAME.text(FIRST_PERSON_PATH)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_first_person_file_reads_and_takes_one_more_part() {
        let text = builtin_first_person();
        let shipped = FirstPersonBody::parse(&text).expect("the shipped file");
        let more = text.replacen("arms: [", "arms: [(\"Made up A\", \"Made up B\", 0.1),", 1);
        assert_eq!(FirstPersonBody::parse(&more).unwrap().arms.len(), shipped.arms.len() + 1);
        assert!(FirstPersonBody::parse(&text.replacen("0.15", "-0.15", 1)).is_err());
    }
    /// A move of a made-up name, and one more stride pose, by the file alone.
    #[test]
    fn a_move_and_a_stride_pose_are_one_entry_each() {
        let text = builtin_first_person();
        let shipped = FirstPersonBody::parse(&text).unwrap().motion;
        assert!(shipped.has_clips("loco") && shipped.has_clips("air.fall") && shipped.has_clips("land.hard"));
        assert!(!shipped.has_clips("loco.swim") && !shipped.has_clips("juggle.three"), "unnamed: the body's pose");
        let more = text.replacen("clips: [", "clips: [\"juggle.*\", ", 1).replacen("strides: [", "strides: [(gait: Sneak, stances: [\"spell\"], raise: 1, swing: 2, apart: 3),", 1);
        let more = FirstPersonBody::parse(&more).unwrap().motion;
        assert!(more.has_clips("juggle.three"));
        let spell = stance_value("spell").unwrap();
        assert!(shipped.stride(StrideGait::Sneak, spell).is_none());
        assert_eq!(more.stride(StrideGait::Sneak, spell).map(|s| (s.swing, s.apart)), Some((2.0, 3.0)));
        assert!(more.stride(StrideGait::Sneak, 0.0).is_none());
        assert!(FirstPersonBody::parse(&text.replacen("plays: Some(\"hh\")", "plays: Some(\"made up\")", 1)).is_err());
    }

    /// Time goes straight between the moments both clips have, from the part's start to its end, and never back.
    #[test]
    fn a_clip_is_stretched_to_the_moves_moments() {
        let k = Stretch(vec![(0.0, 1.0), (0.4, 1.2), (0.6, 2.0), (1.0, 2.1)]);
        for (t, at) in [(-1.0, 1.0), (0.0, 1.0), (0.2, 1.1), (0.4, 1.2), (0.5, 1.6), (0.6, 2.0), (3.0, 2.1)] {
            assert!((k.at(t) - at).abs() < 1e-5, "{t}: {}", k.at(t));
        }
        let moves = FirstPersonBody::parse(&builtin_first_person()).unwrap().motion.moves;
        let first = |body, weapon, off| moves.clips_for(body, weapon, off).next().map(|(_, clip)| clip);
        assert_eq!(first("attack.any.slash", Some("SpearTwoWide"), false).as_deref(), Some("WeaponTwoWide@slash"));
        assert_eq!(first("attack.any.slash", None, false).as_deref(), Some("HandToHand@slash"));
        // An entry for some groups only.
        let only = builtin_first_person().replacen("(body: \"*@equip\"", "(body: \"juggle\", clip: \"{set}@x\", only: [\"HandToHand\"]), (body: \"*@equip\"", 1);
        let only = FirstPersonBody::parse(&only).unwrap().motion.moves;
        assert_eq!((only.clips_for("juggle", None, false).count(), only.clips_for("juggle", Some("SpearTwoWide"), false).count()), (1, 0));
        // A hand in view is keys in the file, eased, held at both ends; none: as the clip has it.
        let text = builtin_first_person().replacen("(body: \"*@equip\"", "(body: \"juggle\", clip: \"x\", in_view: [(0.2, 0.0), (0.6, 0.5)]), (body: \"*@equip\"", 1);
        let juggle = |text: &str| FirstPersonBody::parse(text).map(|b| b.motion.moves.clips.into_iter().find(|c| c.body == "juggle").unwrap());
        let one = juggle(&text).unwrap();
        for (t, share) in [(0.0, 0.0), (0.2, 0.0), (0.4, 0.25), (0.6, 0.5), (1.0, 0.5)] {
            assert!((one.in_view_at(t) - share).abs() < 1e-4, "{t}");
        }
        assert!(juggle(&text.replacen("(0.6, 0.5)", "(0.1, 0.5)", 1)).is_err());
        assert_eq!((first("guard.any.raise", None, false), first("roll", None, true)), (None, None), "no entry: the body's pose");
    }
}
