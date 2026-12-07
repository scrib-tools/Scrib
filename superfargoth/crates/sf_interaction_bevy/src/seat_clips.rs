//! The seat clip binder (`AN26c`, `docs/specs/action.md` "Per-character slot aliases"): the seat
//! rules name fixed slots (`interact.sit.enter`, `.loop`, `.exit`); the clips a use plays depend on
//! the seat ([`SeatClips`]: family, band, sides). [`bind_seat_clips`] writes them into the user's
//! [`ActionAliases`] before the step.
//!
//! - **Sets.** [`SeatClipSets`] indexes the host's clip slot names once by the naming contract
//!   `<family>[.b<band cm>][.<style>].{enter[.<side>], loop, exit[.<side>]}` (sides lower-case, none = front; the
//!   family is everything before the `.b<digits>.` segment, a variant included: `seat.chair.old`; no band: band 0,
//!   the family is everything before the part; one segment after the band is a generated style such as `auto`, which
//!   only fills the parts the band's plain clips lack). Other names are ignored (`loop.fidget` too, for now).
//! - **Resolve.** A use takes its family's set with the nearest band (tie: the lower band), else the
//!   fallback family's nearest (host data), else nothing. A side lookup takes the asked side, else
//!   `front`, else nothing. A seat rules' user (the binder below) takes its family's nearest **whole** chain, else its family's
//!   nearest loop ([`SeatClipSets::resolve_chain`]), since a host's sets can be partial.
//! - **Bind** (`FixedUpdate`, [`SeatClipSystems`], after `SeatSystems::Offer`, which inserts
//!   [`SeatClips`] through commands: the ordering puts a sync point between them, so the offer's
//!   tick already binds; before `ActionSystems::Step`). With clips and a set (`resolve_chain`): enter -> the set's
//!   enter of `clips.enter`, loop -> its loop, exit -> its exit of `clips.exit`; a clip the set
//!   lacks unbinds that slot (the action layer then runs the procedural enter or exit, `sf_action::PoseBlendPath`). Without clips or a set:
//!   the three slots are unbound (only those: other binders own other slots). **Latch:** an alias
//!   whose rule slot is the one playing (`ActionCharacter::output.slot`) is left as it is, rebind or
//!   unbind, until the slot ends (the stand-up keeps the exit side it started with). The component
//!   is written only when a binding changes.

use std::collections::{BTreeMap, HashMap};

use bevy_ecs::prelude::*;
use sf_action::{SlotAliases, SlotKey};
use sf_action_bevy::{ActionAliases, ActionCharacter};
use sf_interaction::Side;
use sf_interaction::data::ClipFamilies;

use crate::SeatClips;

/// The seat rules' enter slot (`sf_action` `seat_rules.ron`).
pub const SIT_ENTER: &str = "interact.sit.enter";
/// The seat rules' approach walk (to the enter clip's start pose, when the enter cannot start).
pub const SIT_APPROACH: &str = "interact.sit.approach";
/// The seat rules' seated loop slot.
pub const SIT_LOOP: &str = "interact.sit.loop";
/// The seat rules' stand-up slot.
pub const SIT_EXIT: &str = "interact.sit.exit";

const SIDES: [Side; 6] = [Side::Front, Side::Left, Side::Right, Side::Back, Side::Bottom, Side::Top];

const fn side_index(side: Side) -> usize {
    match side {
        Side::Front => 0,
        Side::Left => 1,
        Side::Right => 2,
        Side::Back => 3,
        Side::Bottom => 4,
        Side::Top => 5,
    }
}

fn parse_side(s: &str) -> Option<Side> {
    SIDES.into_iter().find(|side| side_name(*side) == s)
}

const fn side_name(side: Side) -> &'static str {
    match side {
        Side::Front => "front",
        Side::Left => "left",
        Side::Right => "right",
        Side::Back => "back",
        Side::Bottom => "bottom",
        Side::Top => "top",
    }
}

/// One family's clips at one band: enter and exit clips by side, and the seated loop.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SeatSet {
    enter: [Option<SlotKey>; 6],
    exit: [Option<SlotKey>; 6],
    seated: Option<SlotKey>,
}

impl SeatSet {
    /// The enter clip from `side`, else from the front.
    #[must_use]
    pub fn enter(&self, side: Side) -> Option<SlotKey> {
        self.enter[side_index(side)].or(self.enter[side_index(Side::Front)])
    }

    /// The seated loop clip.
    #[must_use]
    pub fn seated(&self) -> Option<SlotKey> {
        self.seated
    }

    /// The exit clip toward `side`, else toward the front.
    #[must_use]
    pub fn exit(&self, side: Side) -> Option<SlotKey> {
        self.exit[side_index(side)].or(self.exit[side_index(Side::Front)])
    }

    /// Whether the set is a whole chain for any side: a front enter, the loop and a front exit (the front clips
    /// answer every side's lookup).
    #[must_use]
    pub fn whole(&self) -> bool {
        self.seated.is_some() && self.enter[side_index(Side::Front)].is_some() && self.exit[side_index(Side::Front)].is_some()
    }
}

/// What a name says under the naming contract.
enum Part {
    Enter(Side),
    Loop,
    Exit(Side),
}

/// `<family>[.b<cm>][.<style>].<part>` -> (family, cm, styled, part); `None` for any other name. `<part>` is `loop`,
/// `enter[.<side>]` or `exit[.<side>]` (no side: front). With no band segment the band is 0 and the family is
/// everything before the part; one segment between the band and the part is a style (a generated variant such as
/// `auto`): it only fills the parts its band's plain clips lack.
fn parse(name: &str) -> Option<(&str, u16, bool, Part)> {
    let segs: Vec<&str> = name.split('.').collect();
    let (part, at) = match segs.as_slice() {
        [.., kind @ ("enter" | "exit"), side] if parse_side(side).is_some() => {
            let side = parse_side(side)?;
            (if *kind == "enter" { Part::Enter(side) } else { Part::Exit(side) }, segs.len() - 2)
        }
        [.., "enter"] => (Part::Enter(Side::Front), segs.len() - 1),
        [.., "exit"] => (Part::Exit(Side::Front), segs.len() - 1),
        [.., "loop"] => (Part::Loop, segs.len() - 1),
        _ => return None,
    };
    let band_at = (1..at).find(|&i| segs[i].strip_prefix('b').is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())));
    let (family_len, band, styled) = match band_at {
        Some(j) if at - j <= 2 => (j, segs[j][1..].parse().ok()?, at - j == 2),
        Some(_) => return None,
        None => (at, 0, false),
    };
    if family_len == 0 {
        return None;
    }
    let bytes = segs[..family_len].iter().map(|s| s.len()).sum::<usize>() + family_len - 1;
    Some((&name[..bytes], band, styled, part))
}

/// The host's seat clip sets by family and band (module docs), built once from its slot names.
#[derive(Resource, Clone, Debug, Default)]
pub struct SeatClipSets {
    families: HashMap<String, BTreeMap<u16, SeatSet>>,
    /// Fallback families, each serving the families of its own kind ([`kind_of`]).
    fallbacks: Vec<String>,
}

/// A family's kind: its first segment (`seat.chair` -> `seat`, `counter.table` -> `counter`).
fn kind_of(family: &str) -> &str {
    sf_interaction::data::clip_kind(family)
}

/// The clip family a slot name belongs to under the naming contract (module docs), `None` for any other name
/// (`seat.chair.b48.loop.fidget` too). A host loads the pose clips of its game's families by it.
#[must_use]
pub fn pose_clip_family(name: &str) -> Option<&str> {
    parse(name).map(|(family, ..)| family)
}

/// The pose clips among `names` (the naming contract) split by whether `families` names their family: (load,
/// unknown). A host loads the first; the second are clips no verb can ever play (a family no loaded def names, or a
/// name the parser reads otherwise than meant: `lean.wall.auto.loop` is family `lean.wall.auto`), which the host
/// warns about once per load. Names that are no pose clip are in neither.
#[must_use]
pub fn sort_pose_clips<'a>(names: impl IntoIterator<Item = &'a str>, families: &ClipFamilies) -> (Vec<&'a str>, Vec<&'a str>) {
    let mut load = Vec::new();
    let mut unknown = Vec::new();
    for name in names {
        match pose_clip_family(name) {
            Some(f) if families.names(f) => load.push(name),
            Some(_) => unknown.push(name),
            None => {}
        }
    }
    (load, unknown)
}

impl SeatClipSets {
    /// Adds each kind's fallback of `families` ([`Self::with_fallback`]).
    #[must_use]
    pub fn with_fallbacks(self, families: &ClipFamilies) -> Self {
        families.fallbacks().fold(self, Self::with_fallback)
    }

    /// Indexes `names` by the naming contract; `fallback` is the family used when a family of its kind
    /// ([`kind_of`]) has no set (data: the host names it; empty: none). [`Self::with_fallback`] adds one per kind.
    pub fn from_names(names: impl IntoIterator<Item = impl AsRef<str>>, fallback: &str) -> Self {
        let mut families: HashMap<String, BTreeMap<u16, SeatSet>> = HashMap::new();
        let names: Vec<String> = names.into_iter().map(|n| n.as_ref().to_owned()).collect();
        // Plain clips first: a styled one only fills a part its band lacks.
        for pass_styled in [false, true] {
            for name in &names {
                let Some((family, band, styled, part)) = parse(name) else { continue };
                if styled != pass_styled {
                    continue;
                }
                let set = families.entry(family.to_owned()).or_default().entry(band).or_default();
                let key = Some(SlotKey::of(name));
                let slot = match part {
                    Part::Enter(side) => &mut set.enter[side_index(side)],
                    Part::Loop => &mut set.seated,
                    Part::Exit(side) => &mut set.exit[side_index(side)],
                };
                if slot.is_none() || !styled {
                    *slot = key;
                }
            }
        }
        Self { families, fallbacks: Vec::new() }.with_fallback(fallback)
    }

    /// Adds `family` as the fallback of its kind (the first one named per kind wins; empty: nothing).
    #[must_use]
    pub fn with_fallback(mut self, family: &str) -> Self {
        if !family.is_empty() && !self.fallbacks.iter().any(|f| kind_of(f) == kind_of(family)) {
            self.fallbacks.push(family.to_owned());
        }
        self
    }

    /// The fallback family of `family`'s kind, never `family` itself: a counter never falls back to a seat.
    fn fallback_of(&self, family: &str) -> Option<&str> {
        self.fallbacks.iter().map(String::as_str).find(|f| kind_of(f) == kind_of(family) && *f != family)
    }

    /// Whether a user of the seat rules can run a slot of `family` at `band_cm` here: [`Self::resolve_chain`]
    /// finds a set with a loop (a missing enter or exit runs procedurally). A verb that cannot run is not offered.
    #[must_use]
    pub fn playable(&self, family: &str, band_cm: u16) -> bool {
        self.resolve_chain(family, band_cm).is_some_and(|s| s.seated.is_some())
    }

    /// `family`'s set nearest `band_cm` (tie: the lower band), else its kind's fallback family's, else
    /// `None`.
    #[must_use]
    pub fn resolve(&self, family: &str, band_cm: u16) -> Option<&SeatSet> {
        self.families
            .get(family)
            .and_then(|bands| nearest(bands, band_cm))
            .or_else(|| self.fallback_of(family).and_then(|f| self.families.get(f)).and_then(|bands| nearest(bands, band_cm)))
    }
}

impl SeatClipSets {
    /// The set a user of the seat rules plays (`interact.sit.enter` -> `.loop` -> `.exit`): `family`'s nearest
    /// **whole** set ([`SeatSet::whole`]: baked clips win), else `family`'s nearest set with a loop (its missing enter
    /// or exit is unbound: the action layer runs the procedural one, `sf_action::PoseBlendPath`), else its kind's
    /// fallback family's nearest whole one, else [`Self::resolve`]'s. A host's clip set can be partial: a bake drops a clip its
    /// cook refuses (BG-220); the slot's own loop is the right pose, so it beats another family's whole chain.
    #[must_use]
    pub fn resolve_chain(&self, family: &str, band_cm: u16) -> Option<&SeatSet> {
        let own = self.families.get(family);
        let whole = |family: &str| self.families.get(family).and_then(|bands| nearest_of(bands, band_cm, SeatSet::whole));
        whole(family)
            .or_else(|| own.and_then(|bands| nearest_of(bands, band_cm, |s| s.seated.is_some())))
            .or_else(|| self.fallback_of(family).and_then(whole))
            .or_else(|| self.resolve(family, band_cm))
    }
}

/// The set nearest `band_cm`; ascending bands and a strict `<`: the lower band wins a tie.
fn nearest(bands: &BTreeMap<u16, SeatSet>, band_cm: u16) -> Option<&SeatSet> {
    nearest_of(bands, band_cm, |_| true)
}

/// [`nearest`] among the sets `keep` accepts.
fn nearest_of(bands: &BTreeMap<u16, SeatSet>, band_cm: u16, keep: impl Fn(&SeatSet) -> bool) -> Option<&SeatSet> {
    let mut best: Option<(u16, &SeatSet)> = None;
    for (&band, set) in bands.iter().filter(|(_, set)| keep(set)) {
        let d = band.abs_diff(band_cm);
        if best.is_none_or(|(b, _)| d < b) {
            best = Some((d, set));
        }
    }
    best.map(|(_, set)| set)
}

/// Where [`bind_seat_clips`] runs (module docs).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SeatClipSystems;

/// Binds or unbinds `rule` toward `want`, unless `rule` is playing and already aliased (the latch);
/// whether the map changed.
fn apply(aliases: &mut SlotAliases, playing: Option<SlotKey>, rule: SlotKey, want: Option<SlotKey>) -> bool {
    if playing == Some(rule) && aliases.get(rule).is_some() {
        return false;
    }
    match want {
        Some(clip) => aliases.bind(rule, clip),
        None => aliases.unbind(rule),
    }
}

/// Writes every slot user's seat aliases from its [`SeatClips`] (module docs).
pub fn bind_seat_clips(
    sets: Option<Res<SeatClipSets>>,
    mut users: Query<(&ActionCharacter, &mut ActionAliases, Option<&SeatClips>)>,
) {
    let (enter, seated, exit) = (SlotKey::of(SIT_ENTER), SlotKey::of(SIT_LOOP), SlotKey::of(SIT_EXIT));
    for (character, mut aliases, clips) in &mut users {
        let set = clips.and_then(|c| sets.as_deref()?.resolve_chain(&c.family.0, c.band_cm).map(|s| (c, s)));
        let (want_enter, want_loop, want_exit) =
            set.map_or((None, None, None), |(c, s)| (s.enter(c.enter), s.seated(), s.exit(c.exit)));
        let playing = character.output.slot;
        let map = &mut aliases.bypass_change_detection().0;
        let mut changed = apply(map, playing, enter, want_enter);
        changed |= apply(map, playing, seated, want_loop);
        changed |= apply(map, playing, exit, want_exit);
        if changed {
            aliases.set_changed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<&'static str> {
        vec![
            "seat.chair.b48.enter.front",
            "seat.chair.b48.enter.left",
            "seat.chair.b48.loop",
            "seat.chair.b48.loop.fidget",
            "seat.chair.b48.exit.front",
            "seat.chair.b48.exit.right",
            "seat.chair.b54.enter.front",
            "seat.chair.b54.loop",
            "seat.chair.b54.exit.front",
            "seat.stool.b64.enter.front",
            "seat.stool.b64.loop",
            "seat.stool.b64.exit.front",
            "seat.stool.b70.loop",
            "seat.chair.old.b48.loop",
            "seat.chair.enter.front.seat48.00",
            "traverse.mantle.waist",
            "seat.bench.b40.enter.sideways",
            "seat.bench.b40.wave",
        ]
    }

    #[test]
    fn the_nearest_band_wins() {
        let sets = SeatClipSets::from_names(names(), "seat.chair");
        let loop_of = |family: &str, band| sets.resolve(family, band).and_then(SeatSet::seated);
        assert_eq!(loop_of("seat.chair", 45), Some(SlotKey::of("seat.chair.b48.loop")));
        assert_eq!(loop_of("seat.chair", 53), Some(SlotKey::of("seat.chair.b54.loop")));
        assert_eq!(loop_of("seat.chair", 90), Some(SlotKey::of("seat.chair.b54.loop")));
        assert_eq!(loop_of("seat.stool", 68), Some(SlotKey::of("seat.stool.b70.loop")));
    }

    #[test]
    fn a_tie_takes_the_lower_band() {
        let sets = SeatClipSets::from_names(names(), "seat.chair");
        assert_eq!(sets.resolve("seat.chair", 51).and_then(SeatSet::seated), Some(SlotKey::of("seat.chair.b48.loop")));
        assert_eq!(sets.resolve("seat.stool", 67).and_then(SeatSet::seated), Some(SlotKey::of("seat.stool.b64.loop")));
    }

    #[test]
    fn a_family_with_no_set_takes_the_fallback_family() {
        let sets = SeatClipSets::from_names(names(), "seat.chair");
        let set = sets.resolve("seat.throne", 60).expect("fallback");
        assert_eq!(set.seated(), Some(SlotKey::of("seat.chair.b54.loop")));
        // A style family is its own family.
        let old = sets.resolve("seat.chair.old", 48).expect("style family");
        assert_eq!(old.seated(), Some(SlotKey::of("seat.chair.old.b48.loop")));
        assert_eq!(old.enter(Side::Front), None);
    }

    /// Interaction.md "Using a slot" 6: a fallback family serves its own kind only (first segment); one per kind;
    /// `playable` is whether a seat-rules user finds a loop.
    #[test]
    fn a_fallback_serves_its_own_kind_only() {
        let sets = SeatClipSets::from_names(["seat.chair.b48.loop", "counter.bar.enter", "counter.bar.loop"], "seat.chair")
            .with_fallback("counter.bar")
            .with_fallback("seat.stool");
        let bar = Some(SlotKey::of("counter.bar.loop"));
        assert_eq!(sets.resolve_chain("counter.table", 84).and_then(SeatSet::seated), bar, "a table station leans as a bar");
        assert_eq!(sets.resolve("counter.table", 98).and_then(SeatSet::seated), bar);
        assert_eq!(sets.resolve_chain("seat.throne", 60).and_then(SeatSet::seated), Some(SlotKey::of("seat.chair.b48.loop")), "the first seat fallback stays");
        assert!(sets.resolve_chain("bed.lie", 52).is_none() && sets.resolve("lean.wall", 0).is_none(), "never another kind's pose");
        assert!(sets.playable("counter.table", 84) && sets.playable("seat.bench", 48));
        assert!(!sets.playable("bed.lie", 52) && !sets.playable("lean.wall", 0));
        assert!(!SeatClipSets::from_names(["seat.chair.b48.loop"], "").playable("seat.stool", 64), "no fallback: own family only");
    }

    #[test]
    fn an_unknown_family_without_a_fallback_set_resolves_nothing() {
        let sets = SeatClipSets::from_names(names(), "seat.missing");
        assert!(sets.resolve("seat.throne", 48).is_none());
        assert!(SeatClipSets::from_names(Vec::<String>::new(), "seat.chair").resolve("seat.chair", 48).is_none());
    }

    /// BG-220: a bake whose cook refused clips leaves partial sets (a band with only its loop). The seat rules'
    /// user takes its family's nearest whole chain, else its family's nearest loop (procedural enter and exit), else
    /// the fallback family's whole chain; `resolve` (a pose user, which needs the loop alone) answers by distance.
    #[test]
    fn a_seat_rules_user_takes_the_nearest_whole_chain() {
        let partial = ["seat.chair.b48.enter.front", "seat.chair.b48.loop", "seat.chair.b48.exit.front", "seat.chair.b54.loop", "seat.stool.b64.loop"];
        let sets = SeatClipSets::from_names(partial, "seat.chair");
        let (b48, b54, stool) = (SlotKey::of("seat.chair.b48.loop"), SlotKey::of("seat.chair.b54.loop"), SlotKey::of("seat.stool.b64.loop"));
        // A 0.54 m chair: its own band has no enter.
        assert_eq!(sets.resolve("seat.chair", 54).and_then(SeatSet::seated), Some(b54));
        assert_eq!(sets.resolve("seat.chair", 54).and_then(|s| s.enter(Side::Front)), None, "the nearest band alone can't be entered");
        let chain = sets.resolve_chain("seat.chair", 54).expect("a chain");
        assert!(chain.whole());
        assert_eq!((chain.enter(Side::Left), chain.seated()), (Some(SlotKey::of("seat.chair.b48.enter.front")), Some(b48)));
        // A stool whose family has only a loop: its own loop, enter and exit unbound (the procedural ones), never
        // another family's pose.
        let stool_set = sets.resolve_chain("seat.stool", 64).expect("its loop");
        assert_eq!((stool_set.enter(Side::Front), stool_set.seated(), stool_set.exit(Side::Front)), (None, Some(stool), None));
        // A family with no clip at all: the fallback family's whole chain.
        assert_eq!(sets.resolve_chain("seat.throne", 64).and_then(SeatSet::seated), Some(b48));
        // No whole chain anywhere: what there is.
        let loops = SeatClipSets::from_names(["seat.stool.b64.loop"], "seat.chair");
        assert_eq!(loops.resolve_chain("seat.stool", 64).and_then(SeatSet::seated), Some(stool));
        // A whole set at the seat's own band still wins over a nearer-to-nothing fallback.
        let full = SeatClipSets::from_names(names(), "seat.chair");
        assert_eq!(full.resolve_chain("seat.chair", 54).and_then(SeatSet::seated), full.resolve("seat.chair", 54).and_then(SeatSet::seated));
    }

    /// The generated pose clips' names (2026-12-07 bake): a style segment after the band fills only what the plain
    /// clips lack; a family with no band (a wall lean) is band 0; a part with no side is the front one.
    #[test]
    fn styled_and_unbanded_names_index_as_pose_sets() {
        let names = [
            "bed.lie.b52.enter.left",
            "bed.lie.b52.loop",
            "bed.lie.b52.auto.loop",
            "bed.lie.b52.auto.exit.left",
            "bed.sit_edge.b52.auto.enter.left",
            "bed.sit_edge.b52.auto.loop",
            "lean.wall.auto.enter",
            "lean.wall.auto.loop",
            "lean.wall.auto.exit",
            "seat.chair.b48.loop.fidget",
        ];
        let sets = SeatClipSets::from_names(names, "seat.chair");
        let lie = sets.resolve("bed.lie", 52).expect("bed.lie");
        assert_eq!(lie.seated(), Some(SlotKey::of("bed.lie.b52.loop")), "the plain loop wins over the styled one");
        assert_eq!(lie.exit(Side::Left), Some(SlotKey::of("bed.lie.b52.auto.exit.left")), "the styled exit fills the gap");
        assert_eq!(lie.enter(Side::Left), Some(SlotKey::of("bed.lie.b52.enter.left")));
        let edge = sets.resolve("bed.sit_edge", 52).expect("bed.sit_edge");
        assert_eq!((edge.seated(), edge.exit(Side::Front)), (Some(SlotKey::of("bed.sit_edge.b52.auto.loop")), None));
        let wall = sets.resolve("lean.wall.auto", 110).expect("an unbanded family answers any band");
        assert!(wall.whole());
        assert_eq!(wall.enter(Side::Back), Some(SlotKey::of("lean.wall.auto.enter")));
        assert!(sets.resolve("seat.chair", 48).is_none(), "loop.fidget alone is no set");
    }

    #[test]
    fn a_side_falls_back_to_front() {
        let sets = SeatClipSets::from_names(names(), "seat.chair");
        let set = sets.resolve("seat.chair", 48).unwrap();
        assert_eq!(set.enter(Side::Left), Some(SlotKey::of("seat.chair.b48.enter.left")));
        assert_eq!(set.enter(Side::Right), Some(SlotKey::of("seat.chair.b48.enter.front")));
        assert_eq!(set.exit(Side::Right), Some(SlotKey::of("seat.chair.b48.exit.right")));
        assert_eq!(set.exit(Side::Back), Some(SlotKey::of("seat.chair.b48.exit.front")));
        let stool70 = sets.resolve("seat.stool", 70).unwrap();
        assert_eq!(stool70.enter(Side::Left), None, "no front either");
    }

    #[test]
    fn names_off_the_contract_are_ignored() {
        let sets = SeatClipSets::from_names(names(), "seat.chair");
        // `seat.bench.b40.*` has only off-contract parts: no set at all, so the fallback answers.
        let bench = sets.resolve("seat.bench", 40).unwrap();
        assert_eq!(bench.seated(), Some(SlotKey::of("seat.chair.b48.loop")));
        // `loop.fidget` does not replace the loop; the old pattern makes no `seat.chair.enter` family.
        assert_eq!(sets.resolve("seat.chair", 48).unwrap().seated(), Some(SlotKey::of("seat.chair.b48.loop")));
        assert!(!sets.families.contains_key("seat.chair.enter.front"));
        assert!(!sets.families.contains_key("traverse.mantle"));
        assert_eq!(sets.families.len(), 3, "{:?}", sets.families.keys().collect::<Vec<_>>());
    }
}
