//! The first and the last step of the walk's own clip (`superfargoth/docs/specs/foot-steps.md` "Design of 3") in the shipped humanoid
//! graph, on a made-up body whose walk has a way in and a way out around its loop. The files' own clips: `real_install.rs`.

use std::sync::Arc;

use glam::Vec3;
use sf_anim::fixtures::{biped, sampled};
use sf_anim::{Clip, ClipRules, CookSettings, DistanceCurve, DistanceRules, Looping, Skeleton, SourceClip, SourceTrack, cook_clip};
use sf_anim_graph::asset::{GraphAsset, JointRef, NodeSpec, ProfileLimbs};
use sf_anim_graph::{CompileSource, compile};
use sf_bake::ProductKey;

use crate::names::{self, LOCOMOTION, Stance, Template, params as p};
use crate::sim::Sim;

const DT: f32 = 1.0 / 60.0;
/// Seconds and metres of the way in, and of the way out; the loop between them has a second.
const PART: (f32, f32) = (0.4, 0.3);
const SPEED: f32 = 1.5;
/// How fast the body slows down, m/s2.
const BRAKE: f32 = 2.2;

/// Clips by name: every one the graph must have stands still.
struct Clips(Skeleton, Vec<Clip>);

impl Clips {
    fn cook(skeleton: &Skeleton, name: &str, rules: &ClipRules, way: impl Fn(f32) -> f32) -> Clip {
        let duration = 1.0 + 2.0 * PART.0;
        let track = SourceTrack { joint: "root".into(), translation: Some(sampled(duration, |t| Vec3::Z * way(t))), ..SourceTrack::default() };
        let src = SourceClip { name: name.into(), duration, tracks: vec![track], ..SourceClip::default() };
        let mut clip = cook_clip(skeleton, &src, rules, &CookSettings::default()).unwrap();
        name.clone_into(&mut clip.name);
        clip
    }
}

impl CompileSource for Clips {
    fn clip(&mut self, reference: &str) -> Result<(ProductKey, Clip), String> {
        let clip = self.1.iter().find(|c| c.name == reference).cloned();
        let clip = clip.unwrap_or_else(|| Self::cook(&self.0, reference, &ClipRules { looping: Looping::Whole, ..ClipRules::default() }, |_| 0.0));
        Ok((ProductKey::new("anim.cook", reference), clip))
    }
    fn subgraph(&mut self, path: &str) -> Result<GraphAsset, String> {
        Err(format!("no graph {path}"))
    }
    fn available(&mut self, reference: &str) -> Result<bool, String> {
        Ok(self.1.iter().any(|c| c.name == reference))
    }
}

/// The shipped movement on the made-up body: `parts` of its walk, whose way out goes `out` metres.
fn body(parts: bool, out: f32) -> Sim {
    let skeleton = biped();
    let way = move |t: f32| {
        let (seconds, metres) = PART;
        if t < seconds {
            metres * (t / seconds).powi(2)
        } else if t < seconds + 1.0 {
            metres + SPEED * (t - seconds)
        } else {
            let u = ((t - seconds - 1.0) / seconds).min(1.0);
            metres + SPEED + out * (1.0 - (1.0 - u) * (1.0 - u))
        }
    };
    let still = ClipRules { looping: Looping::Whole, ..ClipRules::default() };
    let mut clips = ["Jump", "Jump@head", "SneakForward"].map(|name| Clips::cook(&skeleton, name, &still, |_| 0.0)).to_vec();
    for walk in ["WalkForward", "WalkForward1h", "WalkForward2w"] {
        clips.push(Clips::cook(&skeleton, walk, &ClipRules { looping: Looping::Range(PART.0, PART.0 + 1.0), ..ClipRules::default() }, way));
        for (part, range, curve) in [("head", (0.0, PART.0), DistanceCurve::Start), ("tail", (PART.0 + 1.0, 1.0 + 2.0 * PART.0), DistanceCurve::Stop)] {
            // The rules the bake and the tools cook such a part by.
            let rules = crate::ClipPart { range, base: None }.rules(walk, part);
            assert_eq!(rules.distance, Some(DistanceRules::new(curve)));
            if parts {
                clips.push(Clips::cook(&skeleton, &format!("{walk}@{part}"), &rules, way));
            }
        }
    }
    // The movement alone: the arms' layers and the feet need a whole person.
    let mut asset = sf_anim_graph::expand::expand(&names::asset(Template::Humanoid)).unwrap();
    asset.layers.truncate(1);
    LOCOMOTION.clone_into(&mut asset.layers[0].node);
    asset.procedural.clear();
    asset.legs.clear();
    asset.profile_limbs = ProfileLimbs::default();
    for rule in asset.masks.values_mut().flat_map(|m| &mut m.rules) {
        rule.joint = JointRef::Joint("chest".into());
    }
    let mut source = Clips(skeleton.clone(), clips);
    let graph = compile("movement", &asset, &skeleton, &mut source).unwrap();
    let clips = graph.clips.iter().map(|c| Arc::new(source.clip(&c.reference).unwrap().1)).collect();
    let mut sim = Sim::new(graph, skeleton, clips).unwrap();
    sim.set(p::ON_GROUND, 1.0);
    sim
}

/// The body goes for `updates[0]`, stands for the next and so on, up to speed in a moment and down over half a metre, as the
/// controller feeds it. The states it went through.
fn walk(sim: &mut Sim, updates: &[usize]) -> Vec<String> {
    let (mut speed, mut gone, mut states) = (0.0f32, 0.0f32, Vec::<String>::new());
    for (k, &n) in updates.iter().enumerate() {
        let go = k % 2 == 0;
        for _ in 0..n {
            speed = if go { (speed + 6.0 * DT).min(SPEED) } else { (speed - BRAKE * DT).max(0.0) };
            let moving = speed > 0.15;
            gone = if go || moving { gone + speed * DT } else { 0.0 };
            sim.set(p::MOVING, f32::from(moving));
            sim.set(p::WAY_GONE, gone);
            sim.set(p::WAY_LEFT, if go { -1000.0 } else { -0.5 * speed * speed / BRAKE });
            sim.velocity = Vec3::Z * speed;
            sim.run(DT, DT);
            let state = sim.state(LOCOMOTION).unwrap();
            if states.last().is_none_or(|s| s != state) {
                states.push(state.to_owned());
            }
        }
    }
    states
}

/// A body with the switch on, in `stance`.
fn stepping(parts: bool, out: f32, stance: Stance) -> Sim {
    let mut sim = body(parts, out);
    sim.set("clip_parts", 1.0);
    sim.set(p::STANCE, stance.value());
    sim
}

/// The moments of a cycle at which a stop begins: a last step is taken at some of them, where the feet are right for it.
const ONSETS: std::ops::Range<usize> = 90..150;

#[test]
fn a_walk_begins_and_ends_with_its_own_steps() {
    for (stance, name) in [(Stance::None, "none"), (Stance::OneHand, "1h"), (Stance::TwoWide, "2w")] {
        let (off, out) = (format!("walk_off.{name}"), format!("walk_out.{name}"));
        let mut taken = 0;
        for onset in ONSETS {
            let states = walk(&mut stepping(true, PART.1, stance), &[onset, 90]);
            if states.contains(&out) {
                taken += 1;
                assert_eq!(states, ["idle", &off, "walk", &out, "idle"].map(String::from));
            } else {
                assert_eq!(states, ["idle", &off, "walk", "idle"].map(String::from));
            }
        }
        println!("{name}: the last step is taken in {taken} of {}", ONSETS.len());
        assert!((5..ONSETS.len()).contains(&taken), "{name}: {taken}");
    }
}

/// Off, without the parts, or with a way out that goes backwards (the women's), a stop is what it was.
#[test]
fn a_walk_without_steps_of_its_own_goes_as_before() {
    let param = names::asset(Template::Humanoid).params.into_iter().find(|q| q.name == "clip_parts").unwrap();
    assert_eq!(param.switch.as_deref(), Some("anim.steps.clip_parts"), "the switch the game gives it");
    let plain = ["idle", "walk", "idle"].map(String::from);
    for onset in ONSETS {
        assert_eq!(walk(&mut body(true, PART.1), &[onset, 90]), plain, "off");
        assert_eq!(walk(&mut stepping(false, PART.1, Stance::None), &[onset, 90]), plain, "no parts");
        assert!(!walk(&mut stepping(true, -PART.1, Stance::None), &[onset, 90]).contains(&"walk_out.none".into()), "backwards");
    }
    for other in [p::STRAFING, p::SNEAKING, p::SWIMMING, "new_loops"] {
        let mut sim = stepping(true, PART.1, Stance::None);
        sim.set(other, 1.0);
        let states = walk(&mut sim, &[100, 90]);
        assert!(states.iter().all(|s| !s.starts_with("walk_o")), "{other}: {states:?}");
    }
}

/// Whatever else the body does ends a step at once.
#[test]
fn a_step_gives_way() {
    let step = |sim: &mut Sim| assert_eq!(walk(sim, &[8]).last().unwrap(), "walk_off.none");
    for (param, value, state) in [
        (p::ON_GROUND, 0.0, "fall"),
        (p::SNEAKING, 1.0, "sneak"),
        (p::SWIMMING, 1.0, "swim_walk"),
        (p::STRAFING, 1.0, "walk"),
        ("clip_parts", 0.0, "walk"),
        (p::MOVING, 0.0, "idle"),
    ] {
        let mut sim = stepping(true, PART.1, Stance::None);
        step(&mut sim);
        sim.set(param, value);
        sim.run(DT, DT);
        assert_eq!(sim.state(LOCOMOTION), Some(state), "{param}");
    }
    // On again in the middle of the last step.
    let again = ONSETS.filter(|&onset| {
        let mut sim = stepping(true, PART.1, Stance::None);
        walk(&mut sim, &[onset]);
        sim.set(p::WAY_LEFT, -0.9 * PART.1);
        sim.run(DT, DT);
        if sim.state(LOCOMOTION) != Some("walk_out.none") {
            return false;
        }
        sim.set(p::WAY_LEFT, -1000.0);
        sim.run(DT, DT);
        assert_eq!(sim.state(LOCOMOTION), Some("walk"));
        true
    });
    assert!(again.count() > 0);
}

/// One more stance needs rows in the file: each part is one optional clip played by the way, and goes with its clip.
#[test]
fn every_step_is_an_optional_clip_played_by_the_way() {
    let a = names::asset(Template::Humanoid);
    let NodeSpec::StateMachine { groups, .. } = &a.nodes[LOCOMOTION] else { panic!("a state machine") };
    let written = sf_anim_graph::expand::expand(&a).unwrap();
    for (group, way) in [("first_steps", p::WAY_GONE), ("last_steps", p::WAY_LEFT)] {
        for state in &groups[group] {
            let NodeSpec::Clip { clip, distance: Some(d), .. } = &a.nodes[state] else { panic!("{state}: a clip played by its distance") };
            assert_eq!(d.value, sf_anim_graph::asset::ValueSpec::Param(way.into()), "{state}");
            assert!(written.clips[clip].optional, "{state}: {clip}");
        }
    }
}
