//! The first and the last step of a gait as states (foot-steps.md "Design of 3"), proven on a made-up clip `trot` whose way in
//! and way out lie around its loop.

use super::*;
use crate::asset::GraphAsset;
use sf_anim::{ClipRules, DistanceCurve, DistanceRules, Looping};

const DT: f32 = 1.0 / 60.0;
const FLAT: [Option<GroundSample>; 2] = [Some(GroundSample { point: Vec3::ZERO, normal: Vec3::Y }); 2];
const LEG: f32 = 0.9;
/// How far a foot is ahead of the hips as it lands, meters: half a step, and the way of each part.
const REACH: f32 = 0.25;
/// Seconds of the way in, and of the way out; the loop between them has one.
const PART: f32 = 0.5;
const SPEED: f32 = 4.0 * REACH;
/// What the host says of the way left while nothing brakes.
const FAR: f32 = 1000.0;

/// The root's way at a time, and per leg where its foot is ahead of the hips, its shin's bend and whether it carries.
type Gait = fn(f32) -> (f32, [(f32, f32, bool); 2]);

/// `trot` at `t`: the root's way, and per leg where its foot is ahead of the hips, its shin's bend and whether it carries.
fn trot(t: f32) -> (f32, [(f32, f32, bool); 2]) {
    let swing = |from: f32, to: f32, u: f32| (from + (to - from) * u * u * (3.0 - 2.0 * u), 0.5 * (std::f32::consts::PI * u).sin(), false);
    if t < PART {
        let u = t / PART;
        let x = REACH * u * u;
        // Both stand at the first frame; then the left foot goes.
        (x, [if u > 0.0 { swing(0.0, REACH, u) } else { (0.0, 0.0, true) }, (-x, 0.0, true)])
    } else if t < PART + 1.0 {
        let u = t - PART;
        let leg = |u: f32| if u < 0.5 { (REACH - SPEED * u, 0.0, true) } else { swing(-REACH, REACH, 2.0 * u - 1.0) };
        (REACH + SPEED * u, [leg(u), leg((u + 0.5) % 1.0)])
    } else {
        let u = (t - PART - 1.0) / PART;
        let x = REACH * (1.0 - (1.0 - u) * (1.0 - u));
        (REACH + SPEED + x, [(REACH - x, 0.0, true), if u < 1.0 { swing(-REACH, 0.0, u) } else { (0.0, 0.0, true) }])
    }
}

/// `trot`, but its way out goes backwards, as some data has it: the root ends behind where the loop left it.
fn trot_back(t: f32) -> (f32, [(f32, f32, bool); 2]) {
    let (way, legs) = trot(t);
    let end = REACH + SPEED;
    (if way > end && t > PART + 1.0 { 2.0 * end - way } else { way }, legs)
}

/// `trot` on the spot: a root that never leaves.
fn trot_in_place(t: f32) -> (f32, [(f32, f32, bool); 2]) {
    (0.0, trot(t).1)
}

/// `f` as a clip called `name`, cooked by `rules`.
fn clip(s: &Skeleton, name: &str, duration: f32, f: Gait, rules: ClipRules) -> Clip {
    let pitch = move |i: usize, t: f32| (f(t).1[i].0 / LEG).asin();
    let mut tracks = vec![
        trans(duration, "root", move |t| Vec3::new(0.0, 0.0, f(t).0)),
        trans(duration, "hips", move |t| Vec3::new(0.0, 1.0 - LEG * (1.0 - pitch(usize::from(!f(t).1[0].2), t).cos()), 0.0)),
    ];
    for (i, side) in ["l", "r"].into_iter().enumerate() {
        tracks.push(rot(duration, &format!("thigh_{side}"), move |t| Quat::from_rotation_x(-pitch(i, t))));
        tracks.push(rot(duration, &format!("shin_{side}"), move |t| Quat::from_rotation_x(f(t).1[i].1)));
        tracks.push(rot(duration, &format!("foot_{side}"), move |t| Quat::from_rotation_x(pitch(i, t) - f(t).1[i].1)));
    }
    let contact = |i: usize| SourceCurve { name: ["contact.foot_l", "contact.foot_r"][i].into(), curve: sampled(duration, move |t| f32::from(f(t).1[i].2)) };
    let src = SourceClip { name: name.into(), duration, tracks, curves: [0, 1].map(contact).into(), ..SourceClip::default() };
    cook_clip(s, &src, &rules, &CookSettings::default()).unwrap()
}

/// The test clips, where some may be missing.
struct Partial(Source);

impl CompileSource for Partial {
    fn clip(&mut self, reference: &str) -> Result<(ProductKey, Clip), String> {
        self.0.clip(reference)
    }
    fn subgraph(&mut self, path: &str) -> Result<GraphAsset, String> {
        self.0.subgraph(path)
    }
    fn available(&mut self, reference: &str) -> Result<bool, String> {
        Ok(self.0.clips.contains_key(reference))
    }
}

fn part(range: (f32, f32), curve: DistanceCurve) -> ClipRules {
    ClipRules { range: Some(range), looping: Looping::Once, distance: Some(DistanceRules::new(curve)), ..rules(false, RootMotionMode::Match) }
}

/// States `rest`, `go`, and with the clips for them `set_off` and `pull_up`. The loop lies two switches deep, under `gear`.
fn rig(parts: bool) -> Rig {
    rig_of(trot, parts)
}

/// The same with parts cut from the gait `f`.
fn rig_of(f: Gait, parts: bool) -> Rig {
    let skeleton = biped();
    let mut src = source(&skeleton);
    src.clips.insert("rest".into(), clip(&skeleton, "rest", 1.0, |_| (0.0, [(0.0, 0.0, true); 2]), rules(true, RootMotionMode::Ignore)));
    let whole = ClipRules { looping: Looping::Range(PART, PART + 1.0), ..rules(true, RootMotionMode::Match) };
    src.clips.insert("trot".into(), clip(&skeleton, "trot", 1.0 + 2.0 * PART, trot, whole));
    if parts {
        for (name, range, curve) in [("trot.in", (0.0, PART), DistanceCurve::Start), ("trot.out", (PART + 1.0, 1.0 + 2.0 * PART), DistanceCurve::Stop)] {
            src.clips.insert(name.into(), clip(&skeleton, name, 1.0 + 2.0 * PART, f, part(range, curve)));
        }
    }
    let ron = r#"(
    params: [(name: "going", kind: Bool(false)), (name: "gone", kind: Float(0.0)), (name: "left", kind: Float(-1000.0)),
        (name: "parts", kind: Bool(false), switch: Some("x.parts")), (name: "gear", kind: Names(["one", "two"]))],
    optional_clips: { "trot.in": None, "trot.out": None },
    legs: [
        (name: "l", joints: [Joint("thigh_l"), Joint("shin_l"), Joint("foot_l")], contact: "contact.foot_l"),
        (name: "r", joints: [Joint("thigh_r"), Joint("shin_r"), Joint("foot_r")], contact: "contact.foot_r"),
    ],
    nodes: {
        "sm": StateMachine(initial: "rest",
            states: [
                (name: "rest", node: "rest", enter: [IsFalse("going")]), (name: "go", node: "go", enter: [IsTrue("going")]),
                (name: "set_off", node: "set_off", enter: [IsTrue("parts"), IsTrue("going"), WayFits(0.6)]),
                (name: "pull_up", node: "pull_up", enter: [IsTrue("parts"), PhaseNear(0.0, 0.08), WayFits(0.3)]),
            ],
            transitions: [
                (from: "rest", to: "set_off", blend: Inertialize(0.15)),
                (from: "go", to: "pull_up", blend: Inertialize(0.15)),
                (from: "set_off", to: "go", when: [Finished], at: Some(0.0), blend: Inertialize(0.15)),
                (from: "set_off", to: "rest", blend: Inertialize(0.15)),
                (from: "pull_up", to: "rest", blend: Inertialize(0.15)),
                (from: "pull_up", to: "go", when: [Less("left", -500.0)], blend: Inertialize(0.15)),
                (from: "rest", to: "go", blend: Inertialize(0.15)),
                (from: "go", to: "rest", blend: Inertialize(0.15)),
            ]),
        "rest": Clip(clip: "rest"),
        "go": Switch(on: "gear", blend: Inertialize(0.2), cases: {"one": "one", "two": "two"}),
        "one": Clip(clip: "trot"), "two": Clip(clip: "trot"),
        "set_off": Clip(clip: "trot.in", looping: false, distance: (value: "gone", rate_clamp: (0.05, 3.0))),
        "pull_up": Clip(clip: "trot.out", looping: false, distance: (value: "left", rate_clamp: (0.05, 3.0))),
    },
    layers: [(node: "sm")],
    procedural: [SpeedMatch(min: 0.2, max: 2.0), FootPlacement(pelvis: Joint("hips"), legs: ["l", "r"])],
)"#;
    let (graph, src) = {
        let mut src = Partial(src);
        let graph = compile_str("test", ron, &skeleton, &mut src).unwrap();
        (graph, src.0)
    };
    let clips = graph.clips.iter().map(|c| Arc::new(src.clips[&c.reference].clone())).collect();
    Rig { skeleton, graph, clips }
}

/// One update as drawn: both feet in the world, the state, the loop's time.
struct Shot {
    feet: [Vec3; 2],
    state: String,
    time: f32,
}

/// A body told to go for `script`'s updates at a time, to stand between them (go first): 8 m/s2 up to speed, `brake` down.
fn play(rig: &Rig, parts: bool, brake: f32, script: &[usize]) -> Vec<Shot> {
    play_to(rig, parts, brake, script, None)
}

/// The same, by a body that knows where its first way ends, whose strides change by at most `fit`.
fn play_to(rig: &Rig, parts: bool, brake: f32, script: &[usize], fit: Option<f32>) -> Vec<Shot> {
    let (mut inst, mut out) = (GraphInstance::new(&rig.binding()), GraphOutput::new(&rig.graph));
    inst.params.set_bool(rig.param("parts"), parts);
    inst.params.set_float(rig.param("gear"), 1.0);
    let (mut at, mut speed, mut gone) = (0.0f32, 0.0f32, 0.0f32);
    let mut shots = Vec::new();
    let sm = rig.graph.node("sm").unwrap();
    // Up to speed, on, and down: the way of the first stop.
    let coast = 0.5 * SPEED * SPEED / brake;
    let stands = SPEED * (script[0] as f32 * DT) - 0.5 * SPEED * SPEED / 8.0 + coast;
    let steps = crate::foot_steps::StepTuning { fit_pace: fit.unwrap_or_default(), ..crate::foot_steps::StepTuning::default() };
    for (k, &updates) in std::iter::once(&20).chain(script).enumerate() {
        let go = k % 2 == 1;
        for _ in 0..updates {
            let before = speed;
            speed = if go { (speed + 8.0 * DT).min(SPEED) } else { (speed - brake * DT).max(0.0) };
            let step = speed * DT;
            (at, gone) = (at + step, if speed > 0.0 { gone + step } else { 0.0 });
            inst.params.set_bool(rig.param("going"), speed > 0.1);
            inst.params.set_float(rig.param("gone"), gone);
            // What the steps of this mover still come to.
            let left = if go { FAR } else { 0.5 * speed * (speed / brake - DT) };
            inst.params.set_float(rig.param("left"), -left.max(0.0));
            let inputs = UpdateInputs {
                ground: &FLAT,
                steps,
                stop: fit.map(|_| (stands - at, coast)),
                moved: RootDelta::new(Vec3::new(0.0, 0.0, step), 0.0),
                velocity: Vec3::new(0.0, 0.0, speed),
                acceleration: Vec3::new(0.0, 0.0, (speed - before) / DT),
                ..UpdateInputs::default()
            };
            inst.update(&rig.binding(), DT, 0, &inputs, &mut out);
            let state = rig.graph.state_names(sm)[inst.current_state(sm).unwrap()].to_owned();
            let two = (0..u32::try_from(rig.graph.nodes.len()).unwrap()).filter_map(|n| inst.player(n)).rfind(|(l, w)| l.len() == 1 && *w > 0.5);
            shots.push(Shot { feet: ["foot_l", "foot_r"].map(|f| Vec3::Z * at + out.model.translation(rig.joint(f))), state, time: two.map_or(0.0, |(l, _)| l[0].0) });
        }
    }
    shots
}

/// Meters the foot that carries the body slid over the updates `from..to`: of each update, the foot that went less.
fn slid(shots: &[Shot], from: usize, to: usize) -> f32 {
    let way = |w: &[Shot], i: usize| w[1].feet[i].with_y(0.0).distance(w[0].feet[i].with_y(0.0));
    shots[from - 1..to].windows(2).map(|w| way(w, 0).min(way(w, 1))).sum()
}

/// The fastest a foot's way changes from one update to the next, m/s.
fn jolt(shots: &[Shot]) -> f32 {
    let v = |w: &[Shot], i: usize| (w[1].feet[i] - w[0].feet[i]) / DT;
    let of = |i: usize| shots.windows(3).map(move |w| v(&w[1..], i).distance(v(&w[..2], i))).fold(0.0, f32::max);
    of(0).max(of(1))
}

fn first(shots: &[Shot], state: &str) -> Option<usize> {
    shots.iter().position(|s| s.state == state)
}

#[test]
fn the_first_step_is_the_clips_own_and_goes_over_into_the_loop() {
    let rig = rig(true);
    let [on, off] = [true, false].map(|p| play(&rig, p, 2.0, &[90]));
    let (begins, loops) = (first(&on, "set_off").unwrap(), first(&on, "go").unwrap());
    assert!(first(&off, "set_off").is_none());
    // The way in ends where the loop begins: its first update is one frame into the loop, though the loop lies under a switch.
    assert!((on[loops].time - PART).abs() < 2.0 * DT, "the loop is taken up at {:.3} s", on[loops].time);
    let (with, without) = (slid(&on, begins, loops + 12), slid(&off, begins, loops + 12));
    println!("start: {:.1} cm with the part, {:.1} cm without; {} updates", with * 100.0, without * 100.0, loops - begins);
    assert!(with < 0.5 * without, "{with} m, {without} m");
}

#[test]
fn the_last_step_is_taken_when_the_way_left_fits_it() {
    let rig = rig(true);
    let (mut taken, mut sums) = (0, (0.0, 0.0));
    for onset in 60..120 {
        let [on, off] = [true, false].map(|p| play(&rig, p, 1.6, &[onset, 80]));
        let Some(k) = on.iter().position(|s| s.state == "pull_up") else {
            continue;
        };
        taken += 1;
        let end = on.iter().skip(k).position(|s| s.state == "rest").expect("it comes to stand") + k;
        assert!(on[end..].iter().all(|s| s.state == "rest"));
        sums = (sums.0 + slid(&on, k, on.len()), sums.1 + slid(&off, k, off.len()));
        // No jerk greater than the walk's own, as a foot leaves the ground.
        let (stop, walk) = (jolt(&on[k - 2..]), jolt(&off[..k]));
        assert!(stop <= walk, "stop after {onset}: a pop of {stop} m/s, the walk's own {walk}");
    }
    println!("stop: the part plays in {taken} of 60, {:.1} cm with it, {:.1} cm without", sums.0 * 100.0 / taken as f32, sums.1 * 100.0 / taken as f32);
    assert!(taken >= 5 && sums.0 < 0.6 * sums.1, "{taken}, {sums:?}");
    // A stop shorter than the part never plays it.
    for onset in 60..120 {
        assert!(first(&play(&rig, true, 8.0, &[onset, 40]), "pull_up").is_none(), "6 cm are no step");
    }
}

/// A body that knows where it will stand comes there on the right foot, by strides that change a little.
#[test]
fn a_known_stop_is_reached_on_the_right_foot() {
    let rig = rig(true);
    let taken = |fit: Option<f32>, long: usize| (long..long + 60).filter(|&onset| first(&play_to(&rig, true, 1.6, &[onset, 80], fit), "pull_up").is_some()).count();
    let (blind, short, long) = (taken(None, 300), taken(Some(0.12), 90), taken(Some(0.12), 300));
    println!("the last step plays in {blind} of 60 without the stop known, {short} after 1.5 m, {long} after 5 m");
    assert!(long >= 55 && short > blind, "{blind}, {short}, {long}");
    // No stride changes with 0, nor without the step to fit them to.
    let feet = |s: &[Shot]| s.iter().flat_map(|s| s.feet.map(|f| f.to_array().map(f32::to_bits))).collect::<Vec<_>>();
    assert_eq!(feet(&play_to(&rig, true, 1.6, &[317, 80], Some(0.0))), feet(&play(&rig, true, 1.6, &[317, 80])));
    assert_eq!(feet(&play_to(&rig, false, 1.6, &[317, 80], Some(0.12))), feet(&play(&rig, false, 1.6, &[317, 80])));
    // The feet on the ground slide little under it.
    let [on, off] = [Some(0.12), None].map(|fit| play_to(&rig, true, 1.6, &[317, 80], fit));
    let (fitted, plain) = (slid(&on, 60, 317), slid(&off, 60, 317));
    println!("slide on the way: {:.1} cm fitted, {:.1} cm plain", fitted * 100.0, plain * 100.0);
}

#[test]
fn a_cut_part_has_no_pop() {
    let rig = rig(true);
    let calm = jolt(&play(&rig, false, 8.0, &[90, 60]));
    // The start, cut by a stop at any point of it.
    for go in 6..40 {
        let on = play(&rig, true, 8.0, &[go, 60]);
        assert!(first(&on, "set_off").is_some() && on.last().unwrap().state == "rest");
        assert!(jolt(&on) < 1.5 * calm, "cut after {go}: {} m/s, a plain start and stop {calm}", jolt(&on));
    }
    // The stop, cut by a new start.
    let onset = (60..120).find(|&o| first(&play(&rig, true, 1.6, &[o, 80]), "pull_up").is_some()).unwrap();
    let k = first(&play(&rig, true, 1.6, &[onset, 80]), "pull_up").unwrap() - 20 - onset;
    for wait in [1, 4, 8, 14] {
        let on = play(&rig, true, 1.6, &[onset, k + wait, 60]);
        assert_eq!(on.last().unwrap().state, "go");
        assert!(jolt(&on) < 1.5 * calm, "cut {wait} updates in: {} m/s, a plain start and stop {calm}", jolt(&on));
    }
}

#[test]
fn off_or_without_the_clips_it_plays_as_before() {
    let (with, without) = (rig(true), rig(false));
    assert!(without.graph.clips.iter().all(|c| !c.reference.starts_with("trot.")), "no part, no state");
    let script = [70, 60, 25, 30];
    let runs = [play(&with, false, 1.6, &script), play(&without, false, 1.6, &script), play(&without, true, 1.6, &script)];
    for run in &runs[1..] {
        for (a, b) in runs[0].iter().zip(run) {
            assert_eq!(a.feet.map(|f| f.to_array().map(f32::to_bits)), b.feet.map(|f| f.to_array().map(f32::to_bits)));
        }
    }
}

#[test]
fn a_last_step_that_goes_backwards_is_refused() {
    let (back, without) = (rig_of(trot_back, true), rig(false));
    assert!(back.graph.clips.iter().any(|c| c.reference == "trot.out"), "the part is there, only the way is wrong");
    for onset in 60..120 {
        let [on, plain] = [&back, &without].map(|r| play(r, true, 1.6, &[onset, 80]));
        assert!(first(&on, "pull_up").is_none(), "stop after {onset}");
        // The first step of the same gait goes the right way: it still plays.
        assert!(first(&on, "set_off").is_some() && on.last().unwrap().state == "rest");
        // It comes to stand where a body without the part does.
        let feet = |s: &[Shot]| s.last().unwrap().feet;
        assert!((0..2).all(|i| feet(&on)[i].distance(feet(&plain)[i]) < 0.02), "stop after {onset}");
    }
}

#[test]
fn an_optional_part_that_goes_nowhere_drops() {
    let skeleton = biped();
    let mut src = source(&skeleton);
    let still = ClipRules { root_motion: RootMotionRules { extract: false, ..Default::default() }, ..part((0.0, PART), DistanceCurve::Start) };
    src.clips.insert("still".into(), clip(&skeleton, "still", 1.0 + 2.0 * PART, trot_in_place, still));
    let ron = |optional: &str| {
        format!(
            r#"(params: [(name: "gone", kind: Float(0.0))], {optional}
            nodes: {{ "sm": StateMachine(states: [(name: "a", node: "a"), (name: "b", node: "b", enter: [WayFits(0.5)])], transitions: [(from: "a", to: "b")]),
            "a": Clip(clip: "idle"), "b": Clip(clip: "still", looping: false, distance: (value: "gone")) }}, layers: [(node: "sm")])"#
        )
    };
    let mut src = Partial(src);
    let graph = compile_str("test", &ron(r#"optional_clips: { "still": None },"#), &skeleton, &mut src).unwrap();
    assert_eq!(graph.state_names(graph.node("sm").unwrap()), ["a"]);
    let e = compile_str("test", &ron(""), &skeleton, &mut src).unwrap_err().to_string();
    assert!(e.contains("distance"), "a clip that has to be there says what it lacks: {e}");
}

#[test]
fn a_part_of_no_distance_is_refused() {
    let skeleton = biped();
    let ron = r#"(nodes: { "sm": StateMachine(states: [(name: "a", node: "a"), (name: "b", node: "b")], transitions: [(from: "a", to: "b", when: [WayFits(0.5)])]),
        "a": Clip(clip: "idle"), "b": Clip(clip: "walk") }, layers: [(node: "sm")])"#;
    let e = compile_str("test", ron, &skeleton, &mut source(&skeleton)).unwrap_err().to_string();
    assert!(e.contains("WayFits"), "{e}");
}
