//! The reveal gate (pipeline-warmup.md §5.4, W1): exact, GPU-free. The render world's terms
//! are fed as [`PendingSample`]s, as `sf_diag_bevy::PendingDrawsPlugin` would store them.

#![allow(clippy::float_cmp)] // exact: sums of DT (1/8 s) are exact in binary

use bevy::prelude::*;
use sf_diag_bevy::{PendingDraws, PendingSample, Reveal, RevealProbe};

use super::*;

/// Exact in binary: sums of it are exact, so the asserted seconds are too.
const DT: f32 = 0.125;

fn ready() -> RevealInputs {
    RevealInputs { cells: true, textures: true, ..RevealInputs::default() }
}

/// Steps `gate` with `inputs` until it opens (at most `frames`); the frame count and the reveal.
fn run(gate: &mut RevealGate, inputs: &RevealInputs, frames: u32) -> Option<(u32, Reveal, Option<String>)> {
    (1..=frames).find_map(|n| match gate.step("door", "Census", DT, inputs) {
        RevealStep::Holding => None,
        RevealStep::Open { reveal, warning } => Some((n, reveal, warning)),
    })
}

fn terms(r: &Reveal) -> Vec<(&'static str, f32)> {
    r.terms.iter().map(|t| (t.name, t.secs.unwrap_or(f32::NAN))).collect()
}

/// Each pending term on its own keeps the gate closed: a near mesh whose material (or its
/// textures) is unprepared, a visible mesh with no pipeline yet, a main-pass draw whose pipeline
/// is queued, a pipeline compiling, and a shadow-view-only pending pipeline.
#[test]
fn each_pending_term_keeps_the_gate_closed() {
    let cases = [
        ("near material unprepared", PendingSample { near_unprepared: 1, ..PendingSample::default() }),
        ("visible, no pipeline yet", PendingSample { unprepared: 1, ..PendingSample::default() }),
        ("main-pass pipeline queued", PendingSample { skipped: 1, waiting: 1, ..PendingSample::default() }),
        ("pipeline compiling", PendingSample { waiting: 1, ..PendingSample::default() }),
        ("shadow view only", PendingSample { skipped_shadow: 1, ..PendingSample::default() }),
    ];
    for (what, sample) in cases {
        let mut gate = RevealGate::default();
        let pending = RevealInputs { sample, ..ready() };
        assert!(run(&mut gate, &pending, 50).is_none(), "{what}: the gate stays closed");
        assert!(gate.is_holding(), "{what}");
        assert!(gate.cpu_ready(), "{what}: cells and textures are in");
    }
}

/// Opens once every term has stayed clear for `SETTLE_FRAMES`; the hold's time goes to the first
/// term still pending each frame (cells, textures, assets, pipelines, then gates/settling).
#[test]
fn opens_when_all_terms_clear_and_attributes_the_hold() {
    let mut gate = RevealGate::default();
    let not_yet = RevealInputs::default();
    assert!(run(&mut gate, &not_yet, 2).is_none()); // cells 0.25 s
    let cells = RevealInputs { cells: true, ..RevealInputs::default() };
    assert!(run(&mut gate, &cells, 1).is_none()); // textures 0.125 s
    let assets = RevealInputs { sample: PendingSample { near_unprepared: 2, waiting: 1, ..PendingSample::default() }, ..ready() };
    assert!(run(&mut gate, &assets, 3).is_none()); // assets 0.375 s
    let pipelines = RevealInputs { sample: PendingSample { skipped_shadow: 1, ..PendingSample::default() }, ..ready() };
    assert!(run(&mut gate, &pipelines, 4).is_none()); // pipelines 0.5 s
    let (n, reveal, warning) = run(&mut gate, &ready(), 10).expect("opens");
    assert_eq!(n, SETTLE_FRAMES, "clear for SETTLE_FRAMES frames");
    assert_eq!((reveal.kind, reveal.place.as_str(), reveal.capped, warning), ("door", "Census", None, None));
    assert_eq!(reveal.held_secs, 1.625);
    assert_eq!(terms(&reveal), [("cells", 0.25), ("textures", 0.125), ("assets", 0.375), ("pipelines", 0.5), ("gates", 0.375)]);
    assert!(!gate.is_holding());
    assert_eq!(gate.last_reveal(), Some(&reveal));
}

/// A term that comes back resets the settle count: the reveal waits for a clear run.
#[test]
fn a_late_pending_term_restarts_the_settle() {
    let mut gate = RevealGate::default();
    assert!(run(&mut gate, &ready(), SETTLE_FRAMES - 1).is_none());
    let late = RevealInputs { sample: PendingSample { near_unprepared: 1, ..PendingSample::default() }, ..ready() };
    assert!(run(&mut gate, &late, 1).is_none());
    let (n, _, _) = run(&mut gate, &ready(), 10).expect("opens");
    assert_eq!(n, SETTLE_FRAMES);
}

/// The cap (10 s after cells and textures) opens a gate that never clears, with a warning that
/// names the pending terms and counts.
#[test]
fn the_cap_opens_with_a_warning_naming_what_is_pending() {
    let mut gate = RevealGate::default();
    assert!((gate.max_secs - 10.0).abs() < f32::EPSILON, "owner 2026-11-11: 10 s");
    // Cells take 0.25 s: the cap counts from the CPU terms, not from the start of the hold.
    assert!(run(&mut gate, &RevealInputs::default(), 2).is_none());
    let stuck = PendingSample { near_unprepared: 2, unprepared: 1, skipped: 1, skipped_shadow: 3, waiting: 4, ..PendingSample::default() };
    let (n, reveal, warning) = run(&mut gate, &RevealInputs { sample: stuck, ..ready() }, 200).expect("capped");
    assert_eq!(n, 81, "0 s at the first CPU-ready frame, 10 s eighty frames later");
    assert_eq!((reveal.capped, reveal.held_secs), (Some("reveal_cap"), 10.375));
    assert_eq!(
        warning.as_deref(),
        Some("not ready after 10.4 s (reveal_cap): pending assets 3 (near 2, visible 1), pipelines 8 (draws 1, shadow/prepass 3, compiling 4)")
    );
}

/// The client's own cap (the fade's `max_hold_secs`) opens at once, naming the CPU terms too.
#[test]
fn giving_up_opens_with_max_hold() {
    let mut gate = RevealGate::default();
    assert!(run(&mut gate, &RevealInputs::default(), 6).is_none());
    let give_up = RevealInputs { give_up: true, ..RevealInputs::default() };
    let (_, reveal, warning) = run(&mut gate, &give_up, 1).expect("gave up");
    assert_eq!((reveal.capped, reveal.held_secs), (Some("max_hold"), 0.875));
    assert_eq!(warning.as_deref(), Some("not ready after 0.9 s (max_hold): pending cells, textures"));
}

/// External gates (shadow captures, ...) hold for at most `gates_max_secs` after cells and
/// textures, as the fade's gates did before W1.
#[test]
fn external_gates_hold_up_to_their_cap() {
    let mut gate = RevealGate::default();
    let gated = RevealInputs { gated: true, ..ready() };
    let (n, reveal, warning) = run(&mut gate, &gated, 100).expect("gate capped");
    assert_eq!(n, 13, "the gate is honoured until 1.5 s after the CPU terms (frame 1 is 0 s)");
    assert_eq!(reveal.capped, Some("gate"));
    assert!(warning.is_some_and(|w| w.contains("held past 1.5 s")));
}

/// Progress: a quarter for cells, a quarter for textures, then the share of the peak assets and
/// pipelines done; never backwards.
#[test]
fn progress_counts_terms_and_never_goes_back() {
    let mut gate = RevealGate::default();
    assert_eq!(gate.progress(), None);
    let _ = gate.step("loading", "x", DT, &RevealInputs::default());
    assert_eq!(gate.progress(), Some(0.0));
    let _ = gate.step("loading", "x", DT, &RevealInputs { cells: true, ..RevealInputs::default() });
    assert_eq!(gate.progress(), Some(0.25));
    let busy = |assets, waiting| RevealInputs {
        sample: PendingSample { near_unprepared: assets, waiting, ..PendingSample::default() },
        ..ready()
    };
    let _ = gate.step("loading", "x", DT, &busy(4, 4));
    assert_eq!(gate.progress(), Some(0.5));
    let _ = gate.step("loading", "x", DT, &busy(2, 0));
    assert_eq!(gate.progress(), Some(0.875));
    let _ = gate.step("loading", "x", DT, &busy(4, 4));
    assert_eq!(gate.progress(), Some(0.875), "never backwards");
}

#[derive(Resource, Default)]
struct Statuses(Vec<RevealStatus>);

#[derive(Resource)]
struct Ask(bool);

fn client(mut reveal: RevealCheck, ask: Res<Ask>, mut seen: ResMut<Statuses>) {
    if ask.0 {
        let status = reveal.step(RevealAsk { kind: "loading", place: "Seyda Neen", focus: None, cells: true, gated: false, give_up: false, precompile: false });
        seen.0.push(status);
    }
}

fn gate_app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<RevealGate>()
        .init_resource::<PendingDraws>()
        .init_resource::<Statuses>()
        .insert_resource(Ask(true))
        .add_message::<Reveal>()
        .add_systems(Update, client)
        .add_systems(Last, end_reveal_frame);
    app.world_mut().spawn((Camera3d::default(), Transform::from_xyz(1.0, 2.0, 3.0), GlobalTransform::from_xyz(1.0, 2.0, 3.0)));
    app
}

/// A client (the app's `Loading` → `InGame`, as `mw_exterior_bevy` `phase.rs` drives it) waits
/// while the render world reports a near material unprepared, with the probe set on its focus
/// (the active 3D camera); once it clears, the gate opens, writes the `Reveal` and clears the probe.
#[test]
fn a_client_waits_on_the_render_world_and_the_probe_follows_the_hold() {
    let mut app = gate_app();
    let pending = app.world().resource::<PendingDraws>().clone();
    pending.store(PendingSample { near_unprepared: 1, ..PendingSample::default() });
    for _ in 0..10 {
        app.update();
    }
    assert!(app.world().resource::<Statuses>().0.iter().all(|s| !s.open && s.cpu_ready));
    assert_eq!(pending.probe(), Some(RevealProbe { center: [1.0, 2.0, 3.0], radius: 48.0 }));
    assert!(app.world().resource::<RevealGate>().is_holding());

    pending.store(PendingSample::default());
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
    let opened = app.world().resource::<Statuses>().0.iter().filter(|s| s.open).count();
    assert_eq!(opened, 1, "opens once, after SETTLE_FRAMES clear frames");
    assert_eq!(pending.probe(), None);
    let reveals: Vec<Reveal> = app.world_mut().resource_mut::<Messages<Reveal>>().drain().collect();
    assert_eq!(reveals.len(), 1);
    assert_eq!((reveals[0].kind, reveals[0].place.as_str(), reveals[0].capped), ("loading", "Seyda Neen", None));
}

/// A hold no client steps any more (its cover ended another way) is dropped, and the probe cleared.
#[test]
fn an_abandoned_hold_is_dropped() {
    let mut app = gate_app();
    let pending = app.world().resource::<PendingDraws>().clone();
    pending.store(PendingSample { waiting: 1, ..PendingSample::default() });
    app.update();
    assert!(pending.probe().is_some());
    app.world_mut().resource_mut::<Ask>().0 = false;
    app.update();
    assert!(!app.world().resource::<RevealGate>().is_holding());
    assert_eq!(pending.probe(), None);
}

/// Textures that never load (neither in `Assets<Image>` nor failed) are capped too: the cap's
/// clock starts at the cells, so a `Loading` (no client cap) can never hang on them.
#[test]
fn textures_that_never_load_are_capped() {
    let mut gate = RevealGate::default();
    assert!(run(&mut gate, &RevealInputs::default(), 2).is_none());
    let no_textures = RevealInputs { cells: true, ..RevealInputs::default() };
    let (n, reveal, warning) = run(&mut gate, &no_textures, 200).expect("capped");
    assert_eq!((n, reveal.capped), (81, Some("reveal_cap")));
    assert_eq!(warning.as_deref(), Some("not ready after 10.4 s (reveal_cap): pending textures"));
}

/// W4b1-fix: a readiness hold (the GI volume before its first trace) keeps the gate closed, in the
/// pipelines term, until its source reports ready; no source (GI off, no volume) never holds; a
/// hold that never clears hits the 10 s cap, counted in the warning.
#[test]
fn readiness_holds_keep_the_gate_closed_until_ready() {
    let mut holds = RevealHolds::default();
    assert_eq!(holds.count(), 0);
    let mut gate = RevealGate::default();
    let (n, _, warning) = run(&mut gate, &RevealInputs { holds: holds.count(), ..ready() }, 20).expect("no source: opens");
    assert_eq!((n, warning), (SETTLE_FRAMES, None), "GI off or no volume: no hold");

    holds.set("gi", true);
    holds.set("other", false);
    assert_eq!((holds.count(), holds.pending().collect::<Vec<_>>()), (1, vec!["gi"]));
    assert!(holds.is_pending("gi") && !holds.is_pending("other"));
    let mut gate = RevealGate::default();
    assert!(run(&mut gate, &RevealInputs { holds: holds.count(), ..ready() }, 40).is_none(), "5 s pending: still covered");
    holds.set("gi", false);
    assert_eq!(holds.count(), 0);
    let (n, reveal, warning) = run(&mut gate, &RevealInputs { holds: holds.count(), ..ready() }, 20).expect("ready: opens");
    assert_eq!((n, reveal.capped, warning), (SETTLE_FRAMES, None, None));
    assert_eq!(terms(&reveal)[3], ("pipelines", 5.0), "the hold's time is the pipelines term");

    let mut gate = RevealGate::default();
    let (n, reveal, warning) = run(&mut gate, &RevealInputs { holds: 1, ..ready() }, 200).expect("capped");
    assert_eq!((n, reveal.capped), (81, Some("reveal_cap")));
    assert_eq!(
        warning.as_deref(),
        Some("not ready after 10.1 s (reveal_cap): pending pipelines 1 (draws 0, shadow/prepass 0, compiling 0, holds 1)")
    );
}

/// W4b3: the catalog never holds a reveal (it compiles in the background; the cap warning names it
/// as information), the shown set does (pipelines term, named `resident` in the warning), and the
/// background drains only once compiles are all that is left.
#[test]
fn the_shown_set_holds_and_the_catalog_does_not() {
    let mut gate = RevealGate::default();
    let (n, reveal, warning) = run(&mut gate, &RevealInputs { catalog: 250, ..ready() }, 20).expect("catalog pending: opens");
    assert_eq!((n, reveal.capped, warning), (SETTLE_FRAMES, None, None), "the catalog alone never holds");

    let mut gate = RevealGate::default();
    assert!(run(&mut gate, &RevealInputs { resident: 3, catalog: 250, ..ready() }, 40).is_none(), "shown set pending: covered");
    let (n, reveal, warning) = run(&mut gate, &RevealInputs { catalog: 250, ..ready() }, 20).expect("shown set ready: opens");
    assert_eq!((n, reveal.capped, warning), (SETTLE_FRAMES, None, None));
    assert_eq!(terms(&reveal)[3], ("pipelines", 5.0), "the shown set's wait is the pipelines term");

    let mut gate = RevealGate::default();
    let (n, reveal, warning) = run(&mut gate, &RevealInputs { resident: 2, catalog: 9, ..ready() }, 200).expect("capped");
    assert_eq!((n, reveal.capped), (81, Some("reveal_cap")));
    assert_eq!(
        warning.as_deref(),
        Some(
            "not ready after 10.1 s (reveal_cap): pending pipelines 2 (draws 0, shadow/prepass 0, compiling 0, resident 2); \
             catalog 9 (background)"
        )
    );

    // Drain: only compiles left (the catalog's in flight among them) pauses the background.
    let compiling = PendingSample { waiting: 4, ..PendingSample::default() };
    assert!(RevealInputs { sample: compiling, catalog: 9, ..ready() }.drains_background());
    assert!(!RevealInputs { sample: compiling, cells: false, ..ready() }.drains_background(), "cells first");
    assert!(!RevealInputs { sample: compiling, resident: 1, ..ready() }.drains_background(), "the shown set still compiling");
    assert!(!RevealInputs { sample: PendingSample { skipped: 1, ..compiling }, ..ready() }.drains_background(), "a visible draw waits");
    assert!(!RevealInputs { sample: PendingSample { skipped_shadow: 1, ..compiling }, ..ready() }.drains_background());
    assert!(!RevealInputs { sample: PendingSample { near_unprepared: 1, ..compiling }, ..ready() }.drains_background());
    assert!(!RevealInputs { sample: compiling, holds: 1, ..ready() }.drains_background(), "a readiness hold");
}

/// A client's hold pauses the background tags once only compiles are left, and unpauses them at
/// the reveal; the hold's focus is the client's (none once it opens).
#[test]
fn a_client_pauses_the_background_only_to_drain() {
    let mut app = gate_app();
    app.init_resource::<Precache>();
    let pending = app.world().resource::<PendingDraws>().clone();
    let precache = app.world().resource::<Precache>().clone();
    pending.store(PendingSample { skipped: 1, waiting: 2, ..PendingSample::default() });
    for _ in 0..5 {
        app.update();
    }
    assert!(!precache.is_background_paused(), "a visible draw waits: the background keeps going");
    assert_eq!(app.world().resource::<RevealGate>().focus(), Some([1.0, 2.0, 3.0]));
    pending.store(PendingSample { waiting: 2, ..PendingSample::default() });
    app.update();
    assert!(precache.is_background_paused(), "only compiles left: drain");
    pending.store(PendingSample::default());
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
    assert_eq!(app.world().resource::<Statuses>().0.iter().filter(|s| s.open).count(), 1);
    assert!(!precache.is_background_paused(), "unpaused at the reveal");
    assert_eq!(app.world().resource::<RevealGate>().focus(), None);
}

/// W7 (BG-230): a hold that asks for the precompile also waits for the catalog; one that does not
/// (a door) shows it as background work only; the switch off ignores the ask.
#[test]
fn a_precompiling_hold_waits_for_the_catalog() {
    let compiling = RevealInputs { catalog: 5, precompile: true, ..ready() };
    let mut gate = RevealGate::default();
    assert_eq!(run(&mut gate, &compiling, 40), None, "the catalog holds it");
    assert_eq!(gate.precompiling(), Some(5));
    let (_, reveal, _) = run(&mut gate, &RevealInputs { catalog: 0, precompile: true, ..ready() }, 10).expect("opens");
    assert_eq!(reveal.capped, None);
    assert_eq!(gate.precompiling(), None, "no hold");
    let door = RevealInputs { catalog: 5, ..ready() };
    assert_eq!(run(&mut RevealGate::default(), &door, 10).map(|r| r.0), Some(SETTLE_FRAMES), "a door does not wait");
    assert!(!compiling.drains_background(), "never paused while it is the work");
}

/// The catalog has its own cap; its seconds don't count against the other terms' cap.
#[test]
fn the_precompile_has_its_own_cap() {
    let compiling = RevealInputs { catalog: 5, precompile: true, ..ready() };
    let mut gate = RevealGate { max_secs: 1.0, precompile_max_secs: 3.0, ..RevealGate::default() };
    let (frames, reveal, _) = run(&mut gate, &compiling, 100).expect("capped");
    assert_eq!(reveal.capped, Some("reveal_cap"));
    assert_eq!(frames, 24, "3 s of precompile, past the 1 s cap of the other terms");
}

/// W7 tunables: the streaming plugin registers `stream.warmup.*` and an override reaches the gate
/// and the background compiles' limit in play.
#[test]
fn warmup_tunable_overrides_reach_the_gate_and_the_play_limit() {
    use sf_tunables_bevy::Tunables;
    use sf_tunables_bevy::sf_tunables::Type as _;
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), bevy::mesh::MeshPlugin))
        .init_asset::<StandardMaterial>()
        .add_plugins(crate::WorldStreamingPlugin {
            config: crate::StreamingConfig { pipeline_compile_threads: Some(0), ..crate::StreamingConfig::default() },
        });
    app.init_resource::<Precache>();
    app.finish();
    app.cleanup();
    app.update();
    let limit = |app: &App| app.world().resource::<Precache>().limit().map(|l| l.idle);
    {
        let gate = app.world().resource::<RevealGate>();
        assert!(gate.precompile);
        assert_eq!(gate.precompile_max_secs, 120.0);
        assert_eq!(gate.words_after_secs, 1.0);
    }
    assert_eq!(limit(&app), Some(1), "one background compile in play by default");
    {
        let mut tunables = app.world_mut().resource_mut::<Tunables>();
        for (def, value) in [
            (tunables.id_of(&sf_world::warmup::PRECOMPILE).expect("registered").untyped(), false.to_value()),
            (tunables.id_of(&sf_world::warmup::PRECOMPILE_MAX_S).expect("registered").untyped(), 30.0_f32.to_value()),
            (tunables.id_of(&sf_world::warmup::WORDS_AFTER_S).expect("registered").untyped(), 4.0_f32.to_value()),
            (tunables.id_of(&sf_world::warmup::PLAY_IN_FLIGHT).expect("registered").untyped(), 2_u32.to_value()),
        ] {
            tunables.set(def, value).expect("in range");
        }
    }
    app.update();
    app.update();
    let gate = app.world().resource::<RevealGate>();
    assert!(!gate.precompile);
    assert_eq!(gate.precompile_max_secs, 30.0);
    assert_eq!(gate.words_after_secs, 4.0);
    assert_eq!(app.world().resource::<crate::PipelineCompileThreads>().play_in_flight, 2);
    // Never more than the async compute threads there are: a 4-core CI runner has one.
    let threads = bevy::tasks::AsyncComputeTaskPool::get().thread_num();
    assert_eq!(limit(&app), Some(crate::precache_limit(threads, false, 2).idle), "the override reaches the precache");

    // The catalog ahead of any play (a main menu): its share of the threads, and play's limit once that ends.
    app.init_asset::<Image>().init_asset::<sf_model_bevy::CookedModelAsset>();
    crate::catalog_warm_tests::set_pending_catalog(&mut app);
    app.world_mut().resource_mut::<CatalogWarmup>().start_ahead();
    app.update();
    assert!(app.world().resource::<CatalogWarmup>().runs_ahead());
    assert_eq!(limit(&app), Some(crate::ahead_limit(threads, 0.5).idle), "half of the threads by default");
    let share = app.world().resource::<Tunables>().id_of(&sf_world::warmup::AHEAD_SHARE).expect("registered").untyped();
    app.world_mut().resource_mut::<Tunables>().set(share, 1.0_f32.to_value()).expect("in range");
    app.update();
    app.update();
    assert_eq!(limit(&app), Some(threads), "the override reaches the precache");
    app.world_mut().resource_mut::<CatalogWarmup>().end_ahead();
    app.update();
    assert_eq!(limit(&app), Some(crate::precache_limit(threads, false, 2).idle), "play's own limit again");
}

/// A 0 precompile cap means "do not wait for the catalog" and nothing else: a hold that does not
/// precompile still waits for its own terms up to their normal cap.
#[test]
fn a_zero_precompile_cap_leaves_other_holds_alone() {
    let mut gate = RevealGate { precompile_max_secs: 0.0, ..RevealGate::default() };
    let door = RevealInputs { resident: 2, ..ready() };
    assert_eq!(run(&mut gate, &door, 40), None, "a door hold waits for its own terms");
    let (frames, reveal, _) = run(&mut gate, &door, 100).expect("their own cap");
    assert_eq!((frames, reveal.capped), (41, Some("reveal_cap")), "the normal 10 s cap, not an immediate one");
}

#[derive(Resource)]
struct Precompiling(bool);

fn precompile_client(mut reveal: RevealCheck, ask: Res<Precompiling>, mut seen: ResMut<Statuses>) {
    let status = reveal.step(RevealAsk { kind: "loading", place: "x", focus: None, cells: true, gated: false, give_up: false, precompile: ask.0 });
    seen.0.push(status);
}

/// The switch acts where it is read (`RevealCheck`): a real `CatalogWarmup` with specimens pending
/// holds a loading ask while `stream.warmup.precompile` is on, not once an override turns it off,
/// and never holds an ask that does not precompile (a door).
#[test]
fn the_precompile_switch_acts_through_the_reveal_check() {
    use sf_model_bevy::CookedModelAsset;
    use sf_tunables_bevy::Tunables;
    use sf_tunables_bevy::sf_tunables::Type as _;
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), bevy::mesh::MeshPlugin))
        .init_asset::<StandardMaterial>()
        .init_asset::<Image>()
        .init_asset::<CookedModelAsset>()
        .add_plugins(crate::WorldStreamingPlugin {
            config: crate::StreamingConfig { pipeline_compile_threads: Some(0), ..crate::StreamingConfig::default() },
        });
    app.init_resource::<Precache>().init_resource::<Statuses>().insert_resource(Precompiling(true));
    app.add_systems(Update, precompile_client);
    app.finish();
    app.cleanup();
    crate::catalog_warm_tests::set_pending_catalog(&mut app);
    let frames = |app: &mut App, n: usize| {
        let from = app.world().resource::<Statuses>().0.len();
        for _ in 0..n {
            app.update();
        }
        app.world().resource::<Statuses>().0[from..].iter().filter(|s| s.open).count()
    };
    assert_eq!(frames(&mut app, 30), 0, "the catalog holds a loading ask");
    assert_eq!(app.world().resource::<RevealGate>().precompiling(), Some(1));

    // The switch off: the same ask no longer waits for it.
    {
        let mut tunables = app.world_mut().resource_mut::<Tunables>();
        let def = tunables.id_of(&sf_world::warmup::PRECOMPILE).expect("registered").untyped();
        tunables.set(def, false.to_value()).expect("in range");
    }
    assert!(frames(&mut app, 30) > 0, "the override stops the wait");
}

fn door_client(mut reveal: RevealCheck, at: Query<Entity, With<Camera>>, mut seen: ResMut<Statuses>) {
    let status = reveal.step(RevealAsk { kind: "door", place: "x", focus: at.iter().next(), cells: true, gated: false, give_up: false, precompile: false });
    seen.0.push(status);
}

/// BG-539: an app without a renderer compiles nothing, so what it shows is not waited for: the reveal opens once settled, not at its
/// cap (10 s of game time, at every load and every door).
#[test]
fn without_a_renderer_a_reveal_does_not_wait_for_pipelines() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), bevy::mesh::MeshPlugin))
        .init_asset::<StandardMaterial>()
        .init_asset::<Image>()
        .add_plugins(crate::WorldStreamingPlugin {
            config: crate::StreamingConfig { pipeline_compile_threads: Some(0), ..crate::StreamingConfig::default() },
        })
        .init_resource::<Statuses>()
        .add_systems(Update, door_client);
    app.finish();
    app.cleanup();
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(Cuboid::default());
    let material = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
    app.world_mut().spawn((Camera::default(), GlobalTransform::default()));
    app.world_mut().spawn((Mesh3d(mesh), MeshMaterial3d(material), GlobalTransform::default(), InheritedVisibility::VISIBLE));
    for _ in 0..SETTLE_FRAMES + 2 {
        app.update();
    }
    assert!(app.world().resource::<ResidentWarmup>().requested() > 0, "the shown mesh was asked for");
    assert!(app.world().resource::<Statuses>().0.iter().any(|s| s.open), "and nothing waits for it");
    let last = app.world().resource::<RevealGate>().last_reveal().expect("a reveal").clone();
    assert_eq!(last.capped, None);
}
