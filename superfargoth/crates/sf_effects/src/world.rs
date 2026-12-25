//! What magic does to the world (magic.md "The world reacts"): states that last on things, on patches of ground and on
//! characters, and which state meets which, both as records: `sf.effects.state` and `sf.effects.reaction`.
//!
//! - **Carrier** ([`WorldStates`]): its own tags (`material.wood`) and the states that run on it. An own tag that is the tag of a
//!   state is its *rest state*: it runs while nothing else does (a puddle), and is what it gets when a wider state is given.
//! - **Meeting** ([`WorldRules::meet`]): every reaction whose `on` has a tag that arrives is judged against what the carrier
//!   had before; then all they take ends, then all they give starts. So the order of the records does not matter.
//! - **Spreading** is no rule: a state gives off tags ([`GivesOff`]), and those meet whoever stands near.
//! - **Harm** is the effect layer's: a state releases a source on the character that carries it ([`Pulse`]).
//! - **Made of** ([`ThingData`], `sf.effects.thing`): which tags a usable object has that nobody gave any, by its material and
//!   by being a lamp ([`WorldRules::made_of`]).
//! - **Things** (fire-and-things.md): a state wears its thing down ([`Harms`]), is a lamp's light ([`StateData::lamp`]) and
//!   gets out when the thing breaks ([`Spills`]). What that does to an object is the host's.
//!
//! No positions here: who is reached is the host's.

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordId};

use crate::data::{MagicIssue, issue};
use crate::def::Tag;
use crate::op::EffectOp;
use crate::rules::seed;
use crate::ActorRef;

/// The record kind of [`StateData`].
pub const STATE_RECORD: &str = "sf.effects.state";
/// The record kind of [`ReactionData`].
pub const REACTION_RECORD: &str = "sf.effects.reaction";
/// The record kind of [`ThingData`].
pub const THING_RECORD: &str = "sf.effects.thing";
/// The tag with a meaning in code: the ground where something strikes is a carrier of this one tag.
pub const GROUND: &str = "place.ground";
/// The salt of a pulse's rolls.
// tunables: const (a salt)
const PULSE_SALT: u64 = 0x5053_454c;

fn firm() -> f32 {
    1.0 // tunables: const (a record field's default: a state that says nothing does not make slippery or slow)
}

/// A state something can be in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateData {
    /// What its carrier has while it runs; each state its own.
    pub tag: Tag,
    /// Seconds; 0: for good, until a reaction takes it.
    #[serde(default)]
    pub lasts_s: f32,
    /// The state that starts when this one has lasted its time.
    #[serde(default)]
    pub leaves: Option<String>,
    #[serde(default)]
    pub gives_off: Option<GivesOff>,
    #[serde(default)]
    pub pulse: Option<Pulse>,
    /// How well feet hold on it, over 0 and up to 1: 1 as ever, less is slippery.
    #[serde(default = "firm")]
    pub grip: f32,
    /// How fast a character that carries it moves, over 0 and up to 1: 1 as ever, less is slower.
    #[serde(default = "firm")]
    pub pace: f32,
    /// The particle effect that plays on the carrier.
    #[serde(default)]
    pub fx: Option<String>,
    /// How wide `fx` is as written, meters: it is scaled to the carrier's width; 0: as it is.
    #[serde(default)]
    pub fx_m: f32,
    /// Where on the carrier it plays: 0 at its foot, 1 at its top.
    #[serde(default)]
    pub fx_up: f32,
    /// The radius of the patch it makes on bare ground, meters; 0: none.
    #[serde(default)]
    pub patch_m: f32,
    #[serde(default)]
    pub harms: Option<Harms>,
    /// What is one of these, or a narrower one, has this state for as long as its lamp is lit, whoever lit it; none: no lamp's state.
    #[serde(default)]
    pub lamp: Vec<Tag>,
    #[serde(default)]
    pub spills: Option<Spills>,
}

/// What a state takes from the thing that carries it, again and again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Harms {
    /// Points of the thing's health, before what its material makes of that kind.
    pub amount: f32,
    /// Seconds, also from the state's start to the first time.
    pub every_s: f32,
    /// The kind of damage (`fire`).
    pub kind: String,
}

/// What meets the neighbours when the thing breaks while the state runs: a lit lamp that is thrown.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spills {
    pub tags: Vec<Tag>,
    /// Meters from where it broke.
    #[serde(default)]
    pub reach_m: f32,
}

/// What a state does to its neighbours: they are met by `tags`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GivesOff {
    pub tags: Vec<Tag>,
    /// From outline to outline, meters; 0: who touches it or stands in it.
    #[serde(default)]
    pub reach_m: f32,
    /// Seconds from the state's start to the first time.
    #[serde(default)]
    pub after_s: f32,
    pub every_s: f32,
}

/// A source released on the character that carries the state: at its start, then again and again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pulse {
    pub spell: String,
    pub every_s: f32,
}

/// What happens when tags arrive at a carrier.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReactionData {
    /// One of these arrives, or a narrower one.
    pub on: Vec<Tag>,
    /// The carrier has all of these...
    #[serde(default)]
    pub has: Vec<Tag>,
    /// ... and none of these.
    #[serde(default)]
    pub lacks: Vec<Tag>,
    /// The states with these tags end.
    #[serde(default)]
    pub takes: Vec<Tag>,
    /// This state starts; one that runs already lasts its whole time again.
    #[serde(default)]
    pub gives: Option<String>,
}

/// What a usable object is to the reactions, by what its own def says. Every record that fits gives its tags.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThingData {
    /// The material of its def (`wood`); none: any, and also none.
    #[serde(default)]
    pub material: Option<String>,
    /// Only what is a lamp.
    #[serde(default)]
    pub lamp: bool,
    pub tags: Vec<Tag>,
}

#[derive(Clone, Debug, PartialEq)]
struct State {
    id: RecordId,
    data: StateData,
    leaves: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
struct Reaction {
    data: ReactionData,
    gives: Option<usize>,
}

/// The states and reactions of a load.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorldRules {
    /// By id.
    states: Vec<State>,
    reactions: Vec<Reaction>,
    things: Vec<ThingData>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Running {
    /// In [`WorldRules::states`].
    state: usize,
    /// `None`: for good.
    left_s: Option<f32>,
    /// Until it gives off, until it pulses.
    off_in_s: f32,
    pulse_in_s: f32,
    harm_in_s: f32,
}

/// One carrier: what it is and what runs on it. Only for the [`WorldRules`] it was made by.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorldStates {
    /// Without the rest state's.
    own: Vec<Tag>,
    rest: Option<usize>,
    /// By state, each once.
    running: Vec<Running>,
}

/// What one tick of a carrier asks of the host; states are named by their place in the rules.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ticked {
    /// The states that give off now ([`WorldRules::state`]).
    pub gives_off: Vec<usize>,
    /// The states whose source is released now.
    pub pulses: Vec<usize>,
    /// The states that wear their thing down now.
    pub harms: Vec<usize>,
    /// Another set of states runs than before.
    pub changed: bool,
}

impl WorldStates {
    /// The states that run, by their place in the rules.
    pub fn running(&self) -> impl Iterator<Item = usize> + '_ {
        self.running.iter().map(|r| r.state)
    }

    /// Nothing runs on it and nothing will by itself.
    #[must_use]
    pub fn is_bare(&self) -> bool {
        self.running.is_empty()
    }

    /// Ends all that runs but the rest state.
    pub fn reset(&mut self) {
        self.running.clear();
    }
}

impl WorldRules {
    /// Reads the records of `db`; `spell`: there is a source of this name to release.
    #[must_use]
    pub fn build(db: &RecordDb, spell: impl Fn(&RecordId) -> bool) -> (Self, Vec<MagicIssue>) {
        let mut issues = Vec::new();
        let mut good: Vec<(&RecordId, &StateData)> = db.iter::<StateData>().collect();
        good.sort_by_key(|(id, _)| *id);
        let mut taken: Vec<(&Tag, &RecordId)> = Vec::new();
        good.retain(|(id, data)| {
            let mut bad = check_state(data, &spell).err();
            if let Some((_, other)) = taken.iter().find(|(tag, _)| **tag == data.tag) {
                bad = bad.or(Some(format!("tag: state `{other}` has `{}` already; give each state its own", data.tag)));
            }
            let Some(message) = bad else {
                taken.push((&data.tag, id));
                return true;
            };
            issues.push(issue::<StateData>(db, STATE_RECORD, id, message));
            false
        });
        // One left out can be what another leaves.
        loop {
            let ids: Vec<&RecordId> = good.iter().map(|(id, _)| *id).collect();
            let before = good.len();
            good.retain(|(id, data)| {
                let Some(gone) = data.leaves.as_ref().filter(|l| !ids.contains(&&RecordId::new(l.as_str()))) else { return true };
                issues.push(issue::<StateData>(db, STATE_RECORD, id, format!("leaves: there is no state `{gone}`")));
                false
            });
            if good.len() == before {
                break;
            }
        }
        let place = |id: &str| good.iter().position(|(other, _)| **other == RecordId::new(id));
        let states: Vec<State> =
            good.iter().map(|(id, data)| State { id: (*id).clone(), data: (*data).clone(), leaves: data.leaves.as_deref().and_then(place) }).collect();
        let mut reactions = Vec::new();
        for (id, data) in db.iter::<ReactionData>() {
            match check_reaction(data, &states) {
                Ok(()) => reactions.push(Reaction { data: data.clone(), gives: data.gives.as_deref().and_then(place) }),
                Err(message) => issues.push(issue::<ReactionData>(db, REACTION_RECORD, id, message)),
            }
        }
        let mut things = Vec::new();
        for (id, data) in db.iter::<ThingData>() {
            let wrong = if data.tags.is_empty() {
                "tags: names none, so it does nothing"
            } else if data.material.is_none() && !data.lamp {
                "fits every object: name a material, or lamp: true"
            } else {
                things.push(data.clone());
                continue;
            };
            issues.push(issue::<ThingData>(db, THING_RECORD, id, wrong.to_owned()));
        }
        (Self { states, reactions, things }, issues)
    }

    /// The state at `place`.
    ///
    /// # Panics
    /// When `place` is of other rules.
    #[must_use]
    pub fn state(&self, place: usize) -> &StateData {
        &self.states[place].data
    }

    /// The name of the state at `place`.
    ///
    /// # Panics
    /// When `place` is of other rules.
    #[must_use]
    pub fn state_id(&self, place: usize) -> &RecordId {
        &self.states[place].id
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.reactions.is_empty()
    }

    /// The tags of an object nobody gave any: `material` says whether its def has the material of that name. None: it does
    /// not react.
    pub fn made_of(&self, material: impl Fn(&str) -> bool, lamp: bool) -> Vec<Tag> {
        let fits = |t: &&ThingData| (lamp || !t.lamp) && t.material.as_deref().is_none_or(&material);
        let mut own: Vec<Tag> = self.things.iter().filter(fits).flat_map(|t| t.tags.iter().cloned()).collect();
        own.sort_unstable();
        own.dedup();
        own
    }

    /// Something that is `own`, at rest.
    #[must_use]
    pub fn carrier(&self, own: &[Tag]) -> WorldStates {
        let rest = own.iter().find_map(|tag| self.states.iter().position(|s| s.data.tag == *tag));
        let own = own.iter().filter(|tag| rest.is_none_or(|r| self.states[r].data.tag != **tag)).cloned().collect();
        let mut carrier = WorldStates { own, rest, running: Vec::new() };
        self.settle(&mut carrier);
        carrier
    }

    /// `carrier` is `tag` or a narrower one, or is in such a state.
    #[must_use]
    pub fn has(&self, carrier: &WorldStates, tag: &Tag) -> bool {
        carrier.own.iter().any(|t| tag.covers(t)) || carrier.running().any(|s| tag.covers(&self.states[s].data.tag))
    }

    /// `tags` arrive at `carrier`. True: another set of states runs than before.
    pub fn meet(&self, carrier: &mut WorldStates, tags: &[Tag]) -> bool {
        let met: Vec<&Reaction> = self.reactions.iter().filter(|r| self.answers(r, carrier, tags)).collect();
        if met.is_empty() {
            return false;
        }
        let before: Vec<usize> = carrier.running().collect();
        carrier.running.retain(|run| !met.iter().flat_map(|r| &r.data.takes).any(|tag| tag.covers(&self.states[run.state].data.tag)));
        for state in met.iter().filter_map(|r| r.gives) {
            self.start(carrier, state);
        }
        self.settle(carrier);
        !carrier.running().eq(before)
    }

    /// Whether `tags` would change what runs on `carrier`.
    #[must_use]
    pub fn would_change(&self, carrier: &WorldStates, tags: &[Tag]) -> bool {
        self.meet(&mut carrier.clone(), tags)
    }

    /// The state at `place` runs on `carrier` from now, or ends, whatever the reactions say. True: another set runs than before.
    pub fn set(&self, carrier: &mut WorldStates, place: usize, on: bool) -> bool {
        let before: Vec<usize> = carrier.running().collect();
        if on {
            self.start(carrier, place);
        } else {
            carrier.running.retain(|run| run.state != place);
        }
        self.settle(carrier);
        !carrier.running().eq(before)
    }

    /// The state that is the light of a lamp which is `own`: the first by name.
    #[must_use]
    pub fn lamp_of(&self, own: &[Tag]) -> Option<usize> {
        self.states.iter().position(|s| s.data.lamp.iter().any(|lamp| own.iter().any(|t| lamp.covers(t))))
    }

    /// Time passes: what is due, what ended, what came after it.
    pub fn tick(&self, carrier: &mut WorldStates, dt: f32) -> Ticked {
        let mut out = Ticked::default();
        let mut next = Vec::new();
        carrier.running.retain_mut(|run| {
            let state = &self.states[run.state];
            if let Some(left) = &mut run.left_s {
                *left -= dt;
                if *left <= 0.0 {
                    next.extend(state.leaves);
                    out.changed = true;
                    return false;
                }
            }
            if let Some(off) = &state.data.gives_off {
                run.off_in_s -= dt;
                if run.off_in_s <= 0.0 {
                    run.off_in_s += off.every_s;
                    out.gives_off.push(run.state);
                }
            }
            if let Some(pulse) = &state.data.pulse {
                if run.pulse_in_s <= 0.0 {
                    run.pulse_in_s += pulse.every_s;
                    out.pulses.push(run.state);
                }
                run.pulse_in_s -= dt;
            }
            if let Some(harms) = &state.data.harms {
                run.harm_in_s -= dt;
                if run.harm_in_s <= 0.0 {
                    run.harm_in_s += harms.every_s;
                    out.harms.push(run.state);
                }
            }
            true
        });
        for state in next {
            self.start(carrier, state);
        }
        self.settle(carrier);
        out
    }

    /// Time does something to it: a state that ends, gives off, pulses or harms.
    #[must_use]
    pub fn is_busy(&self, carrier: &WorldStates) -> bool {
        carrier.running.iter().any(|run| {
            let state = &self.states[run.state].data;
            run.left_s.is_some() || state.gives_off.is_some() || state.pulse.is_some() || state.harms.is_some()
        })
    }

    /// How well feet hold on it: the least of its states.
    #[must_use]
    pub fn grip(&self, carrier: &WorldStates) -> f32 {
        carrier.running().map(|s| self.states[s].data.grip).fold(firm(), f32::min)
    }

    /// How fast a character moves that carries it: the least of its states.
    #[must_use]
    pub fn pace(&self, carrier: &WorldStates) -> f32 {
        carrier.running().map(|s| self.states[s].data.pace).fold(firm(), f32::min)
    }

    fn answers(&self, reaction: &Reaction, carrier: &WorldStates, tags: &[Tag]) -> bool {
        let r = &reaction.data;
        r.on.iter().any(|on| tags.iter().any(|t| on.covers(t))) && r.has.iter().all(|t| self.has(carrier, t)) && !r.lacks.iter().any(|t| self.has(carrier, t))
    }

    /// `state` runs from its start; a carrier whose rest state is of that kind is at rest instead.
    fn start(&self, carrier: &mut WorldStates, state: usize) {
        let state = carrier.rest.filter(|rest| self.states[state].data.tag.covers(&self.states[*rest].data.tag)).unwrap_or(state);
        let data = &self.states[state].data;
        let left_s = (data.lasts_s > 0.0 && carrier.rest != Some(state)).then_some(data.lasts_s);
        let mut run = Running {
            state,
            left_s,
            off_in_s: data.gives_off.as_ref().map_or(0.0, |g| g.after_s),
            pulse_in_s: 0.0,
            harm_in_s: data.harms.as_ref().map_or(0.0, |h| h.every_s),
        };
        match carrier.running.binary_search_by_key(&state, |r| r.state) {
            Ok(at) => {
                // Only its end moves: what is due stays due.
                let old = carrier.running[at];
                (run.off_in_s, run.pulse_in_s, run.harm_in_s) = (old.off_in_s, old.pulse_in_s, old.harm_in_s);
                carrier.running[at] = run;
            }
            Err(at) => carrier.running.insert(at, run),
        }
    }

    /// The rest state runs when nothing else does.
    fn settle(&self, carrier: &mut WorldStates) {
        if let (true, Some(rest)) = (carrier.running.is_empty(), carrier.rest) {
            self.start(carrier, rest);
        }
    }
}

/// The op of a pulse on `who`: it releases `spell` on itself.
#[must_use]
pub fn pulse_op(who: ActorRef, spell: &str, tick: u32) -> EffectOp {
    EffectOp::Release { source: RecordId::new(spell), item: None, target: Some(who), rolls: seed(tick, who, PULSE_SALT), depth: 0 }
}

fn number(field: &str, v: f32, ok: bool, must: &str) -> Result<(), String> {
    if v.is_finite() && ok { Ok(()) } else { Err(format!("{field}: must be {must}, not {v}")) }
}

fn check_state(data: &StateData, spell: &impl Fn(&RecordId) -> bool) -> Result<(), String> {
    for (field, v) in [("lasts_s", data.lasts_s), ("fx_m", data.fx_m), ("fx_up", data.fx_up), ("patch_m", data.patch_m)] {
        number(field, v, v >= 0.0, "0 or more")?;
    }
    for (field, v) in [("grip", data.grip), ("pace", data.pace)] {
        number(field, v, v > 0.0 && v <= 1.0, "over 0 and up to 1")?;
    }
    if data.leaves.is_some() && data.lasts_s <= 0.0 {
        return Err("leaves: never comes, as the state lasts for good; give it `lasts_s`".to_owned());
    }
    if let Some(off) = &data.gives_off {
        if off.tags.is_empty() {
            return Err("gives_off: names no `tags`".to_owned());
        }
        number("gives_off: reach_m", off.reach_m, off.reach_m >= 0.0, "0 or more")?;
        number("gives_off: after_s", off.after_s, off.after_s >= 0.0, "0 or more")?;
        number("gives_off: every_s", off.every_s, off.every_s > 0.0, "over 0")?;
    }
    if let Some(harms) = &data.harms {
        number("harms: amount", harms.amount, harms.amount > 0.0, "over 0")?;
        number("harms: every_s", harms.every_s, harms.every_s > 0.0, "over 0")?;
        if harms.kind.is_empty() {
            return Err("harms: names no `kind` of damage".to_owned());
        }
    }
    if let Some(spills) = &data.spills {
        if spills.tags.is_empty() {
            return Err("spills: names no `tags`".to_owned());
        }
        number("spills: reach_m", spills.reach_m, spills.reach_m >= 0.0, "0 or more")?;
    }
    if let Some(pulse) = &data.pulse {
        number("pulse: every_s", pulse.every_s, pulse.every_s > 0.0, "over 0")?;
        if !spell(&RecordId::new(&pulse.spell)) {
            return Err(format!("pulse: there is no spell `{}`", pulse.spell));
        }
    }
    Ok(())
}

fn check_reaction(data: &ReactionData, states: &[State]) -> Result<(), String> {
    if data.on.is_empty() {
        return Err("on: names no tag, so nothing sets it off".to_owned());
    }
    if data.takes.is_empty() && data.gives.is_none() {
        return Err("takes nothing and gives nothing".to_owned());
    }
    if let Some(tag) = data.takes.iter().find(|tag| !states.iter().any(|s| tag.covers(&s.data.tag))) {
        return Err(format!("takes: no state has the tag `{tag}`"));
    }
    match &data.gives {
        Some(gives) if !states.iter().any(|s| s.id == RecordId::new(gives)) => Err(format!("gives: there is no state `{gives}`")),
        _ => Ok(()),
    }
}
