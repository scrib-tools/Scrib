//! Motion verbs and what plays them (inventory.md "Feel"). The verbs are code ([`Motion`]); which action plays which verb,
//! for how long and with which sound cue is data (`ui.feel`, [`FeelTable`]). An action's result never waits for its motion.

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

macro_rules! motion_tunable {
    ($(#[$doc:meta])* $name:ident, $id:literal, $default:literal, $lo:literal, $hi:literal, $unit:expr, $help:literal) => {
        $(#[$doc])*
        pub const $name: Def<f32> = def!(float $id = $default)
            .range($lo, $hi)
            .unit($unit)
            .help($help)
            .source(Source::Guess)
            .scope(Scope::Dev)
            .net(Net::Presentation)
            .lifetime(Lifetime::Live);
    };
}

motion_tunable!(/// How far a slide and a pop go past their end.
    OVERSHOOT, "ui.motion.overshoot", 0.08, 0.0, 0.4, Unit::Ratio, "How far a sliding or popping interface part goes past its end, as a share of the way");
motion_tunable!(/// How much smaller a popping part starts.
    POP, "ui.motion.pop", 0.2, 0.0, 0.8, Unit::Ratio, "How much smaller an interface part starts when it pops, as a share of its size");
motion_tunable!(/// How far a refused part shakes.
    SHAKE_PX, "ui.motion.shake_px", 7.0, 0.0, 40.0, Unit::Pixels, "How far a refused interface part shakes to each side, in pixels");
motion_tunable!(/// How far a dropped part falls.
    FALL_PX, "ui.motion.fall_px", 220.0, 0.0, 800.0, Unit::Pixels, "How far a dropped interface part falls while it fades, in pixels");
motion_tunable!(/// The fade that stands in for every movement with reduced motion.
    REDUCED_FADE_S, "ui.motion.reduced_fade_s", 0.1, 0.0, 0.5, Unit::Seconds, "Seconds of the short fade that replaces interface movement when reduced motion is on");

motion_tunable!(/// Seconds a screen takes to come in; the spec's upper bound is 0.2.
    OPEN_S, "ui.screen.open_s", 0.15, 0.0, 0.2, Unit::Seconds, "Seconds a full screen's content takes to come in");
motion_tunable!(/// How far below its place a screen's content starts.
    OPEN_PX, "ui.screen.open_px", 16.0, 0.0, 80.0, Unit::Pixels, "How far below its place a full screen's content starts when it comes in, in pixels");

/// The player's reduced-motion option.
pub const REDUCE: Def<bool> = def!(bool "ui.motion.reduce" = false)
    .help("Interface parts fade briefly instead of moving")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Every tunable of the motion verbs.
pub const MOTION_TUNABLES: &[&dyn sf_tunables::AnyDef] = &[&OVERSHOOT, &POP, &SHAKE_PX, &FALL_PX, &REDUCED_FADE_S, &OPEN_S, &OPEN_PX, &REDUCE];

/// Record kind of [`FeelDef`].
pub const FEEL_KIND: &str = "ui.feel";

/// Registers [`FEEL_KIND`].
pub fn register_feel_kind(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<FeelDef>(FEEL_KIND)
}

/// How a part of the interface moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Motion {
    /// From where it was to where it is, a little past it and back.
    Slide,
    /// From where it was to where it is, easing out and never past it (a page turned).
    Glide,
    /// Starts smaller, grows a little past its size and back.
    Pop,
    /// A copy of its picture flies from another node to it.
    Fly,
    /// A copy of its picture falls and fades.
    Fall,
    /// To the sides and back, fading out.
    Shake,
    /// From clear to its colour.
    Fade,
}

/// `ui.feel`: what one action plays. Its id is the action, or `<action>.<variant>` for one kind of thing it is done to
/// (`equip.armor.heavy`); what a row leaves out comes from the next shorter id.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeelDef {
    #[serde(default)]
    pub motion: Option<Motion>,
    /// Id of the tunable that holds its seconds.
    #[serde(default)]
    pub time: Option<String>,
    /// Cue id, resolved by the game's audio.
    #[serde(default)]
    pub sound: Option<RecordId>,
    /// More cues of the same action, played in turn with `sound` (a page turned, then the other page).
    #[serde(default)]
    pub sounds: Vec<RecordId>,
    /// Loudness of the cue, 1 = as authored.
    #[serde(default)]
    pub volume: Option<f32>,
}

impl FeelDef {
    /// The cue of the `n`-th time this row plays: `sound`, then `sounds`, round again.
    #[must_use]
    pub fn cue(&self, n: usize) -> Option<&RecordId> {
        let count = usize::from(self.sound.is_some()) + self.sounds.len();
        if count == 0 {
            return None;
        }
        let i = n % count;
        match &self.sound {
            Some(first) if i == 0 => Some(first),
            Some(_) => self.sounds.get(i - 1),
            None => self.sounds.get(i),
        }
    }
}

/// The `ui.feel` rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FeelTable(pub Vec<(RecordId, FeelDef)>);

impl FeelTable {
    #[must_use]
    pub fn from_db(db: &RecordDb) -> Self {
        Self(db.iter::<FeelDef>().map(|(id, r)| (id.clone(), r.clone())).collect())
    }

    /// What `action` plays when done to a `variant` of thing.
    #[must_use]
    pub fn resolve(&self, action: &str, variant: Option<&str>) -> FeelDef {
        let mut id = variant.map_or_else(|| action.to_owned(), |v| format!("{action}.{v}"));
        let mut out = FeelDef::default();
        while id.len() >= action.len() {
            if let Some((_, row)) = self.0.iter().find(|(k, _)| k.as_str().eq_ignore_ascii_case(&id)) {
                out.motion = out.motion.or(row.motion);
                out.time = out.time.or_else(|| row.time.clone());
                out.sound = out.sound.or_else(|| row.sound.clone());
                if out.sounds.is_empty() {
                    out.sounds.clone_from(&row.sounds);
                }
                out.volume = out.volume.or(row.volume);
            }
            let Some(dot) = id.rfind('.') else { break };
            id.truncate(dot);
        }
        out
    }
}

/// The verbs' strengths, bound to the `ui.motion.*` tunables.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotionStyle {
    pub overshoot: f32,
    pub pop: f32,
    pub shake_px: f32,
    pub fall_px: f32,
    pub reduced_fade_s: f32,
    /// How far below its place a screen's content starts.
    pub open_px: f32,
    pub reduce: bool,
}

impl Default for MotionStyle {
    fn default() -> Self {
        Self {
            overshoot: OVERSHOOT.default_value(),
            pop: POP.default_value(),
            shake_px: SHAKE_PX.default_value(),
            fall_px: FALL_PX.default_value(),
            reduced_fade_s: REDUCED_FADE_S.default_value(),
            open_px: OPEN_PX.default_value(),
            reduce: REDUCE.default_value(),
        }
    }
}

/// Where a moving part is, relative to its place at rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub offset: [f32; 2],
    pub scale: f32,
    pub alpha: f32,
}

impl Pose {
    pub const REST: Self = Self { offset: [0.0, 0.0], scale: 1.0, alpha: 1.0 };
}

/// 0 to 1, past 1 by `overshoot` on the way.
fn ease_past(t: f32, overshoot: f32) -> f32 {
    // Penner's "back" ease-out; its peak over 1 is 4s^3 / 27(s+1)^2, solved for s.
    let (mut lo, mut hi) = (0.0_f32, 12.0_f32);
    for _ in 0..24 {
        let s = f32::midpoint(lo, hi);
        if 4.0 * s.powi(3) / (27.0 * (s + 1.0).powi(2)) < overshoot { lo = s } else { hi = s }
    }
    let u = t - 1.0;
    1.0 + (lo + 1.0) * u.powi(3) + lo * u.powi(2)
}

impl Motion {
    /// The pose at `t` (0 to 1) of a motion that started `from` its place (pixels; a slide's and a flight's).
    #[must_use]
    pub fn pose(self, t: f32, from: [f32; 2], style: &MotionStyle) -> Pose {
        let t = t.clamp(0.0, 1.0);
        if t >= 1.0 {
            let gone = self == Self::Fall;
            return Pose { offset: [0.0, if gone { style.fall_px } else { 0.0 }], alpha: if gone { 0.0 } else { 1.0 }, ..Pose::REST };
        }
        match self {
            Self::Slide => {
                let left = 1.0 - ease_past(t, style.overshoot);
                Pose { offset: from.map(|v| v * left), ..Pose::REST }
            }
            Self::Pop => Pose { scale: 1.0 - style.pop * (1.0 - ease_past(t, style.overshoot)), ..Pose::REST },
            Self::Fly | Self::Glide => {
                let left = (1.0 - t).powi(3);
                Pose { offset: from.map(|v| v * left), ..Pose::REST }
            }
            Self::Fall => Pose { offset: [0.0, style.fall_px * t * t], alpha: 1.0 - t, ..Pose::REST },
            Self::Shake => {
                // Two full swings, dying out.
                let swing = (t * 2.0 * std::f32::consts::TAU).sin() * (1.0 - t);
                Pose { offset: [style.shake_px * swing, 0.0], ..Pose::REST }
            }
            Self::Fade => Pose { alpha: t, ..Pose::REST },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_motion_ends_at_rest_and_a_slide_goes_past_by_its_overshoot() {
        let style = MotionStyle { overshoot: 0.2, ..Default::default() };
        for m in [Motion::Slide, Motion::Glide, Motion::Pop, Motion::Fly, Motion::Shake, Motion::Fade] {
            assert_eq!(m.pose(1.0, [50.0, 0.0], &style), Pose::REST, "{m:?}");
        }
        assert!(Motion::Fall.pose(1.0, [0.0; 2], &style).alpha.abs() < 1e-6);
        let least = |style: &MotionStyle| (0..=200_u16).map(|i| Motion::Slide.pose(f32::from(i) / 200.0, [100.0, 0.0], style).offset[0]).fold(0.0, f32::min);
        assert!((Motion::Slide.pose(0.0, [100.0, 0.0], &style).offset[0] - 100.0).abs() < 1e-3);
        assert!((least(&style) + 20.0).abs() < 0.5, "{}", least(&style));
        assert!((least(&MotionStyle { overshoot: 0.0, ..style })).abs() < 0.1);
    }

    #[test]
    fn a_row_with_several_cues_plays_them_in_turn() {
        let id = |s: &str| RecordId::new(s);
        let row = FeelDef { sound: Some(id("flip")), sounds: vec![id("flop"), id("flap")], ..Default::default() };
        let seen: Vec<_> = (0..5).map(|n| row.cue(n).unwrap().as_str().to_owned()).collect();
        assert_eq!(seen, ["flip", "flop", "flap", "flip", "flop"]);
        assert_eq!(FeelDef::default().cue(3), None);
        let only_list = FeelDef { sounds: vec![id("a"), id("b")], ..Default::default() };
        assert_eq!((only_list.cue(0).unwrap().as_str(), only_list.cue(1).unwrap().as_str(), only_list.cue(2).unwrap().as_str()), ("a", "b", "a"));
        let table = FeelTable(vec![(id("x"), row.clone())]);
        assert_eq!(table.resolve("x", Some("y")).sounds, row.sounds);
    }

    #[test]
    fn a_variant_takes_what_it_leaves_out_from_the_shorter_id() {
        let row = |motion, sound: Option<&str>| FeelDef { motion, sound: sound.map(RecordId::new), ..Default::default() };
        let table = FeelTable(vec![
            (RecordId::new("bag.equip"), row(Some(Motion::Fly), Some("cloth"))),
            (RecordId::new("bag.equip.gadget.brass"), row(None, Some("clank"))),
        ]);
        let of = |v| table.resolve("bag.equip", v);
        assert_eq!(of(Some("gadget.brass")), row(Some(Motion::Fly), Some("clank")));
        assert_eq!(of(Some("gadget.tin")), row(Some(Motion::Fly), Some("cloth")));
        assert_eq!(of(None), row(Some(Motion::Fly), Some("cloth")));
        assert_eq!(table.resolve("bag.drop", None), FeelDef::default());
    }
}
