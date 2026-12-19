//! D1 tests: the shore window's CPU state machine, shift quantum and tunables (`shore-sim.md` "The window").

use glam::{IVec2, Vec2};
use sf_tunables::{Def, SetBy, Tunables};

use crate::tunables::{
    WINDOW_ENGAGE_M, WINDOW_FADE_S, WINDOW_MIN_DEPTH, WINDOW_RECENTRE_M, WINDOW_RELEASE_M, WINDOW_SIZE, WINDOW_WARMUP_PER_FRAME,
};
use crate::window::{CoastProbe, TerrainCoast, WindowFrame, WindowState, front_block, raft_block, shift_quantum, shift_quantum_for};
use crate::{ShoreSettings, ShoreWindow};

/// A synthetic straight coast at x = 0: open water (2 m deep) west, dry land (1 m high) east, swell toward +x.
struct StepCoast {
    sea_level: f32,
    toward: Vec2,
    sea_ground: f32,
    land_ground: f32,
}

impl StepCoast {
    fn new() -> Self {
        Self { sea_level: 0.0, toward: Vec2::X, sea_ground: -2.0, land_ground: 1.0 }
    }
}

impl CoastProbe for StepCoast {
    fn sea_level(&self) -> f32 {
        self.sea_level
    }

    fn toward(&self) -> Vec2 {
        self.toward
    }

    fn ground(&self, world: Vec2) -> f32 {
        if world.x < 0.0 { self.sea_ground } else { self.land_ground }
    }
}

fn settings() -> ShoreSettings {
    let mut store = Tunables::default();
    ShoreSettings::read(&mut store).expect("registers")
}

fn with_override(def: &Def<f32>, value: f32) -> ShoreSettings {
    let mut store = Tunables::default();
    let _ = ShoreSettings::read(&mut store).expect("registers");
    let id = store.id_of(def).expect("registered");
    store.write(id, value, SetBy::User).expect("in range");
    ShoreSettings::read(&mut store).expect("reads")
}

/// Warms a window already in `WarmingUp` through the warm-up frames to `Fading` (fade-to 1), then fades in to `Live`.
fn warm_to_live(w: &mut ShoreWindow, eye: Vec2, probe: &dyn CoastProbe, s: &ShoreSettings) {
    let frames = (s.warmup / s.window.warmup_per_frame).ceil() as u32;
    for _ in 0..frames {
        w.update(eye, 0.0, probe);
    }
    assert_eq!(w.state(), WindowState::Fading, "warm-up finished");
    w.update(eye, s.window.fade_s, probe);
    assert_eq!(w.state(), WindowState::Live, "faded in");
}

#[test]
fn the_window_engages_warms_up_fades_in_and_measures_the_coast() {
    let s = settings();
    let probe = StepCoast::new();
    let eye = Vec2::new(20.0, 5.0);
    let mut w = ShoreWindow::new(&s, 1536);
    assert_eq!(w.state(), WindowState::Off);
    assert_eq!(w.cells(), 1536);
    assert_eq!(w.sand_cells(), 2048);
    assert!((w.dx() - 72.0 / 1536.0).abs() < 1e-6);

    w.update(eye, 1.0 / 60.0, &probe);
    assert_eq!(w.state(), WindowState::WarmingUp, "the coast within 60 m engages");
    let frame = w.frame().expect("engaged has a frame");
    assert_eq!(frame.grid_origin, IVec2::ZERO);
    // Local +Z is the swell's way in (+X world), seaward is local -Z.
    let sf = frame.shore_frame(w.size(), w.dx());
    assert!((sf.ez - Vec2::X).length() < 1e-5, "local +Z faces the swell: {:?}", sf.ez);
    assert!((sf.ex - Vec2::new(0.0, -1.0)).length() < 1e-5, "a rotation, never a mirror: {:?}", sf.ex);
    // The anchor is the eye snapped to the cell lattice: within half a cell.
    let off = frame.to_local(eye);
    assert!(off.x.abs() <= 0.5 * w.dx() + 1e-4 && off.y.abs() <= 0.5 * w.dx() + 1e-4, "snapped anchor: {off:?}");
    // Round trip local <-> world.
    let p = Vec2::new(3.0, -7.0);
    assert!((frame.to_world(frame.to_local(p)) - p).length() < 1e-4);
    // Depths measured at engage: the seaward rim and 150 m beyond lie in the 2 m deep sea.
    let placed = w.placement().expect("measured");
    assert!((placed.shelf - 2.0).abs() < 1e-3, "{placed:?}");
    assert!((placed.far - 2.0).abs() < 1e-3, "{placed:?}");
    assert_eq!(w.sea_level(), 0.0);
    assert_eq!(w.weight(), 0.0, "weight stays 0 during warm-up");

    // 24 s of warm-up at 2 s per frame: 12 frames; weight stays 0 throughout.
    for _ in 0..11 {
        w.update(eye, 1.0 / 60.0, &probe);
        assert_eq!(w.state(), WindowState::WarmingUp);
        assert_eq!(w.weight(), 0.0);
    }
    w.update(eye, 1.0 / 60.0, &probe);
    assert_eq!(w.state(), WindowState::Fading, "warm-up done: fades in");
    assert_eq!(w.weight(), 0.0);
    assert!((w.warmup_done() - 24.0).abs() < 1e-5);
    // Fades to 1 over shore.window.fade_s = 2 s.
    w.update(eye, 1.0, &probe);
    assert_eq!(w.state(), WindowState::Fading);
    assert!((w.weight() - 0.5).abs() < 1e-5, "{}", w.weight());
    w.update(eye, 1.0, &probe);
    assert_eq!(w.state(), WindowState::Live);
    assert_eq!(w.weight(), 1.0);
}

#[test]
fn the_window_releases_past_the_hysteresis_band_at_open_sea_and_inland() {
    let s = settings();
    let probe = StepCoast::new();

    // Fresh windows far from any coast never engage: open sea (no dry land within 60 m) and inland (no deep water).
    let mut w = ShoreWindow::new(&s, 512);
    w.update(Vec2::new(-100.0, 0.0), 1.0, &probe);
    assert_eq!(w.state(), WindowState::Off, "open sea stays off");
    w.update(Vec2::new(100.0, 0.0), 1.0, &probe);
    assert_eq!(w.state(), WindowState::Off, "inland stays off");
    // Shallow water (0.2 m, under min_depth 0.5) beside dry land is not a coast.
    let mut shallow = StepCoast::new();
    shallow.sea_ground = -0.2;
    w.update(Vec2::new(0.5, 0.0), 1.0, &shallow);
    assert_eq!(w.state(), WindowState::Off, "water shallower than min_depth does not engage");
    // At 71 m from the coast a fresh window does not engage (past engage_m 60).
    w.update(Vec2::new(70.0, 0.0), 1.0, &probe);
    assert_eq!(w.state(), WindowState::Off, "past engage_m a fresh window stays off");

    // Engage at 31 m from the coast and go live.
    let mut w = ShoreWindow::new(&s, 512);
    w.update(Vec2::new(30.0, 0.0), 1.0, &probe);
    assert_eq!(w.state(), WindowState::WarmingUp);
    warm_to_live(&mut w, Vec2::new(30.0, 0.0), &probe, &s);
    // Hysteresis: 71 m from the coast stays live (within engage_m + release_m = 80).
    w.update(Vec2::new(70.0, 0.0), 1.0, &probe);
    assert_eq!(w.state(), WindowState::Live, "inside the hysteresis band on land");
    // 71 m out to sea stays live too.
    w.update(Vec2::new(-70.0, 0.0), 1.0, &probe);
    assert_eq!(w.state(), WindowState::Live, "inside the hysteresis band at sea");
    // Inland past 80 m: fades out over fade_s and frees itself.
    w.update(Vec2::new(90.0, 0.0), 1.0, &probe);
    assert_eq!(w.state(), WindowState::Fading);
    assert_eq!(w.weight(), 1.0);
    w.update(Vec2::new(90.0, 0.0), 1.0, &probe);
    assert_eq!(w.state(), WindowState::Fading);
    assert!((w.weight() - 0.5).abs() < 1e-5);
    w.update(Vec2::new(90.0, 0.0), 1.0, &probe);
    assert_eq!(w.state(), WindowState::Off, "released: back to off");
    assert_eq!(w.frame(), None);
    assert_eq!(w.placement(), None);
    assert_eq!(w.weight(), 0.0);

    // Out at open sea past 80 m releases as well.
    w.update(Vec2::new(-20.0, 0.0), 1.0, &probe);
    assert_eq!(w.state(), WindowState::WarmingUp, "re-engages near the coast");
    warm_to_live(&mut w, Vec2::new(-20.0, 0.0), &probe, &s);
    w.update(Vec2::new(-90.0, 0.0), 1.0, &probe);
    assert_eq!(w.state(), WindowState::Fading, "open sea past the band releases");
    w.update(Vec2::new(-90.0, 0.0), 2.0, &probe);
    assert_eq!(w.state(), WindowState::Off);
}

#[test]
fn shift_quantum_is_swashs_block_lcm() {
    assert_eq!(front_block(1536), 8, "high and ultra (Water.ts:196)");
    assert_eq!(front_block(1024), 4);
    assert_eq!(raft_block(72.0, 1536), 8, "about 37.5 cm blocks (Water.ts:204)");
    assert_eq!(raft_block(72.0, 2048), 11);
    // 24 cells at High: lcm(front 8, raft 8, water/sand 1536/2048 = 3).
    assert_eq!(shift_quantum(1536, 2048), 24);
    assert_eq!(shift_quantum(768, 1024), 12);
    assert_eq!(shift_quantum(1024, 2048), 20);
    assert_eq!(shift_quantum(2048, 2048), 88);
    // A window size that rounds the raft block to 10 widens the quantum.
    assert_eq!(raft_block(56.0, 1536), 10);
    assert_eq!(shift_quantum_for(56.0, 1536, 2048), 120);
}

#[test]
fn the_grid_moves_in_whole_quanta_after_the_recentre_distance() {
    let s = settings();
    let probe = StepCoast::new();
    let mut w = ShoreWindow::new(&s, 1536);
    let eye = Vec2::new(20.0, 0.0);
    w.update(eye, 1.0, &probe);
    warm_to_live(&mut w, eye, &probe, &s);
    let anchor = w.frame().expect("engaged").anchor;
    assert_eq!(w.plan_move(eye), None, "the eye is within recentre_m");

    // 5 m from the centre: still no move.
    assert_eq!(w.plan_move(eye + Vec2::new(5.0, 0.0)), None);
    // 9.48 m past the centre (local +Z is world +X): a move of whole quanta.
    let far_eye = Vec2::new(anchor.x + 9.48, anchor.y);
    let m = w.plan_move(far_eye).expect("past recentre_m 9");
    assert_eq!(m.x % 24, 0);
    assert_eq!(m.y % 24, 0);
    assert_eq!(m, IVec2::new(0, 192), "9.48 m = 202 cells -> 8 x 24 cells = 9 m");
    w.shift(m);
    assert_eq!(w.frame().expect("engaged").grid_origin, IVec2::new(0, 192));
    assert_eq!(w.plan_move(far_eye), None, "after the move the eye is within recentre_m again");

    // Off the other axis: 10 m along world +Z is local -X -> a negative multiple of the quantum.
    let side_eye = Vec2::new(far_eye.x, anchor.y + 10.0);
    let m2 = w.plan_move(side_eye).expect("past recentre_m on the other axis");
    assert_eq!(m2.x % 24, 0);
    assert_eq!(m2.y % 24, 0);
    assert!(m2.x < 0, "{m2:?}");
    assert_eq!(m2.x, -216);
}

#[test]
fn a_pinned_window_never_moves_or_releases() {
    let s = settings();
    let probe = StepCoast::new();
    let frame = WindowFrame::facing(Vec2::new(-10.0, 110.0), Vec2::X);
    let mut w = ShoreWindow::pinned(&s, 1536, frame);
    assert!(w.is_pinned());
    assert_eq!(w.state(), WindowState::Live);
    assert_eq!(w.weight(), 1.0);
    // Away from the coast, teleported anywhere: it stays live with its frame untouched.
    for eye in [Vec2::new(1000.0, 1000.0), Vec2::new(-1000.0, -1000.0), Vec2::new(200.0, -500.0)] {
        w.update(eye, 10.0, &probe);
        assert_eq!(w.state(), WindowState::Live);
        assert_eq!(w.weight(), 1.0);
        assert_eq!(w.frame(), Some(frame));
        assert_eq!(w.plan_move(eye), None);
    }
    w.shift(IVec2::new(24, 24));
    assert_eq!(w.frame(), Some(frame), "a pin never moves");
    let placed = w.placement().expect("a pinned window measures itself");
    assert!((placed.shelf - 2.0).abs() < 1e-3, "{placed:?}");
}

#[test]
fn window_tunables_read_from_the_store_and_overrides_reach_the_window() {
    let mut store = Tunables::default();
    let base = ShoreSettings::read(&mut store).expect("registers");
    let w = base.window;
    assert_eq!((w.size, w.engage_m, w.release_m, w.min_depth, w.recentre_m, w.fade_s, w.warmup_per_frame), (72.0, 60.0, 20.0, 0.5, 9.0,2.0, 2.0));
    for name in [
        "shore.window.size",
        "shore.window.engage_m",
        "shore.window.release_m",
        "shore.window.min_depth",
        "shore.window.recentre_m",
        "shore.window.fade_s",
        "shore.window.warmup_per_frame",
    ] {
        assert!(crate::TUNABLES.iter().any(|d| d.name() == name), "catalogued: {name}");
    }
    let probe = StepCoast::new();
    let eye = Vec2::new(70.0, 0.0);

    // engage_m: at 71 m from the coast the default stays off; raised to 100 it engages.
    let mut w0 = ShoreWindow::new(&base, 512);
    w0.update(eye, 1.0, &probe);
    assert_eq!(w0.state(), WindowState::Off);
    let wide = with_override(&WINDOW_ENGAGE_M, 100.0);
    let mut w1 = ShoreWindow::new(&wide, 512);
    w1.update(eye, 1.0, &probe);
    assert_eq!(w1.state(), WindowState::WarmingUp, "engage_m override reaches the window");

    // min_depth: 3 m deep makes the 2 m sea not deep enough to call it a coast.
    let deep = with_override(&WINDOW_MIN_DEPTH, 3.0);
    let mut w2 = ShoreWindow::new(&deep, 512);
    w2.update(Vec2::new(1.0, 0.0), 1.0, &probe);
    assert_eq!(w2.state(), WindowState::Off, "min_depth override reaches the probe");

    // release_m: live at 31 m, moved to 76 m from the coast; default band (80 m) holds, a 5 m band (65 m) releases.
    let tight = with_override(&WINDOW_RELEASE_M, 5.0);
    let mut w3 = ShoreWindow::new(&tight, 512);
    w3.update(Vec2::new(30.0, 0.0), 1.0, &probe);
    warm_to_live(&mut w3, Vec2::new(30.0, 0.0), &probe, &tight);
    w3.update(Vec2::new(75.0, 0.0), 1.0, &probe);
    assert_eq!(w3.state(), WindowState::Fading, "release_m override narrows the band");
    let mut w4 = ShoreWindow::new(&base, 512);
    w4.update(Vec2::new(30.0, 0.0), 1.0, &probe);
    warm_to_live(&mut w4, Vec2::new(30.0, 0.0), &probe, &base);
    w4.update(Vec2::new(75.0, 0.0), 1.0, &probe);
    assert_eq!(w4.state(), WindowState::Live, "the default band holds at 76 m");

    // recentre_m: with 2 m the eye at 3 m past the centre plans a move.
    let eager = with_override(&WINDOW_RECENTRE_M, 2.0);
    let mut w5 = ShoreWindow::new(&eager, 1536);
    w5.update(Vec2::new(20.0, 0.0), 1.0, &probe);
    warm_to_live(&mut w5, Vec2::new(20.0, 0.0), &probe, &eager);
    let anchor = w5.frame().expect("engaged").anchor;
    let m = w5.plan_move(Vec2::new(anchor.x + 3.0, anchor.y)).expect("recentre_m override reaches plan_move");
    assert_eq!(m.y % 24, 0);
    assert_eq!(m.x % 24, 0);

    // warmup_per_frame: 6 s per frame finishes the 24 s warm-up in 4 frames.
    let fast = with_override(&WINDOW_WARMUP_PER_FRAME, 6.0);
    let mut w6 = ShoreWindow::new(&fast, 512);
    w6.update(Vec2::new(30.0, 0.0), 1.0, &probe);
    for _ in 0..3 {
        w6.update(Vec2::new(30.0, 0.0), 0.0, &probe);
        assert_eq!(w6.state(), WindowState::WarmingUp);
    }
    w6.update(Vec2::new(30.0, 0.0), 0.0, &probe);
    assert_eq!(w6.state(), WindowState::Fading, "warmup_per_frame override reaches the warm-up");

    // fade_s: 4 s instead of 2: after 2 s the weight is half.
    let slow = with_override(&WINDOW_FADE_S, 4.0);
    let mut w7 = ShoreWindow::new(&slow, 512);
    w7.update(Vec2::new(30.0, 0.0), 1.0, &probe);
    for _ in 0..12 {
        w7.update(Vec2::new(30.0, 0.0), 0.0, &probe);
    }
    w7.update(Vec2::new(30.0, 0.0), 2.0, &probe);
    assert!((w7.weight() - 0.5).abs() < 1e-5, "fade_s override reaches the fade: {}", w7.weight());

    // size: a 144 m window doubles the cell size and measures a wider frame.
    let big = with_override(&WINDOW_SIZE, 144.0);
    let w8 = ShoreWindow::new(&big, 1536);
    assert!((w8.size() - 144.0).abs() < 1e-5);
    assert!((w8.dx() - 144.0 / 1536.0).abs() < 1e-6, "size override reaches dx");
}

#[test]
fn terrain_coast_reads_the_levels_land_and_sea() {
    use sf_level::Level;
    let source = r#"
(
    name: "probe",
    cameras: [(name: "c", eye: (0.0, 2.0, 5.0), target: (0.0, 0.0, 0.0))],
    sea: (level: 0.0, wind: 5.0, toward: (1, 0), cell: 1.0),
    land: (at: (0, 0), size: (200, 200), height: 2, cell: 1.0, shapes: [
        Course(bank: 0.01, points: [
            (at: (-60, 0), bed: -2.0, half: 120),
            (at: (0, 0), bed: 0.0, half: 120),
            (at: (60, 0), bed: 2.0, half: 120),
        ]),
    ]),
)
"#;
    let level = Level::parse(source).expect("level parses");
    let probe = TerrainCoast::from_level(&level).expect("has a sea");
    assert_eq!(probe.sea_level(), 0.0);
    assert_eq!(probe.toward(), Vec2::X);
    assert!((probe.ground(Vec2::new(0.0, 0.0)) - 0.0).abs() < 0.1, "{}", probe.ground(Vec2::new(0.0, 0.0)));
    assert!((probe.ground(Vec2::new(-30.0, 0.0)) + 1.0).abs() < 0.15, "{}", probe.ground(Vec2::new(-30.0, 0.0)));
    assert!((probe.ground(Vec2::new(30.0, 0.0)) - 1.0).abs() < 0.15, "{}", probe.ground(Vec2::new(30.0, 0.0)));

    let s = settings();
    let mut w = ShoreWindow::new(&s, 1536);
    w.update(Vec2::new(0.0, 0.0), 1.0, &probe);
    assert_eq!(w.state(), WindowState::WarmingUp, "the beach at the waterline engages");
    let frame = w.frame().expect("engaged");
    let sf = frame.shore_frame(w.size(), w.dx());
    assert!((sf.ez - Vec2::X).length() < 1e-5, "local +Z is the sea's toward (+X)");
    let placed = w.placement().expect("measured");
    assert!(placed.shelf > 0.3 && placed.far >= placed.shelf, "{placed:?}");

    let mut far = ShoreWindow::new(&s, 512);
    far.update(Vec2::new(80.0, 0.0), 1.0, &probe);
    assert_eq!(far.state(), WindowState::Off, "far up the beach: no deep water within engage_m");
}
