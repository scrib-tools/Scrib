//! The shore window: where a live simulated square lies near the camera (`shore-sim.md` "The window", D1).
//!
//! Swash keeps its simulated square fixed on the origin (`src/app/contracts.ts:3-7` at `339d120`, MIT). Here the square
//! is a window that exists only near a coast: [`ShoreWindow`] engages when a [`CoastProbe`] finds dry land and water
//! deeper than `shore.window.min_depth` close to the eye, warms up with weight 0, fades in over `shore.window.fade_s`,
//! follows the eye by whole shift quanta ([`shift_quantum`]), and fades out and frees itself away from the coast.
//! A level's `shore` line pins the window: no follow, no release.

use glam::{IVec2, Vec2};
use sf_level::{Land, Level};

use crate::frame::{ShoreFrame, ShorePlacement};
use crate::level::ShoreSetup;
use crate::sand::sand_cells_for;
use crate::solids::bed_world;
use crate::strip::{StripFill, strip_fill};
use crate::tunables::WindowSettings;
use crate::{ShoreSettings, solver_cells};

/// Rays around the eye sampled by the coast probe. // tunables: const (sampling grid of the probe, not a trade-off)
const PROBE_RAYS: u32 = 32;
/// Distance between sampled rings, m. // tunables: const (sampling grid of the probe, not a trade-off)
const PROBE_STEP: f32 = 1.0;
/// Side of the default window, m: Swash's `DOMAIN` (`contracts.ts:7`), the value `shore.window.size` defaults to.
/// // tunables: const (Swash's domain; the live value is the tunable `shore.window.size`)
const DEFAULT_WINDOW_SIZE: f32 = 72.0;

/// What the window asks about the coast around the eye: the sea's rest level and direction, and the terrain height.
pub trait CoastProbe {
    /// Height of the sea's rest surface, world Y, m.
    fn sea_level(&self) -> f32;
    /// The way the sea's wind and swell run, world (x, z); any length but 0.
    fn toward(&self) -> Vec2;
    /// Ground height at world (x, z), world Y, m (rocks included; a level's land shapes go on beyond its plain; 0
    /// where a level has no land).
    fn ground(&self, world: Vec2) -> f32;
}

/// The generic coast probe: a level's terrain heights (`sf_level::Land`) and its sea's rest level and direction.
pub struct TerrainCoast<'a> {
    pub land: Option<&'a Land>,
    pub sea_level: f32,
    pub toward: Vec2,
}

impl<'a> TerrainCoast<'a> {
    /// The probe for a level that has a sea; `None` for a level without one.
    pub fn from_level(level: &'a Level) -> Option<Self> {
        let sea = level.sea?;
        Some(Self { land: level.land.as_ref(), sea_level: sea.level as f32, toward: sea.toward })
    }

    /// A probe over `land` at `sea_level`, with the wind and swell running along `toward`.
    pub fn new(land: Option<&'a Land>, sea_level: f32, toward: Vec2) -> Self {
        Self { land, sea_level, toward }
    }
}

impl CoastProbe for TerrainCoast<'_> {
    fn sea_level(&self) -> f32 {
        self.sea_level
    }

    fn toward(&self) -> Vec2 {
        self.toward
    }

    fn ground(&self, world: Vec2) -> f32 {
        bed_world(self.land, world.as_dvec2())
    }
}

/// The states a [`ShoreWindow`] passes through (`shore-sim.md` "The window").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowState {
    /// No window: weight 0, nothing simulated.
    Off,
    /// Engaged: warm-up advances at `warmup_per_frame` sim seconds per frame, weight 0.
    WarmingUp,
    /// Shown at full weight.
    Live,
    /// Weight easing to 0 (released) or 1 (faded in after warm-up).
    Fading,
}

/// The window's fixed frame on the world and where its grid sits in it (`shore-sim.md` "The window").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowFrame {
    /// World (x, z) the local frame is anchored at: the eye at engage snapped to the cell lattice; fixed for the
    /// engagement.
    pub anchor: Vec2,
    /// Rotation of the local frame in world (x, z), radians: local +X points along `(cos, sin)` of it and local +Z
    /// (toward the beach, the swell's way in) along `(-sin, cos)`, as `ShoreFrame` (`frame.rs`).
    pub rotation: f32,
    /// Cell offset of the grid's centre from `anchor` along the local axes: the centre lies at `grid_origin * dx` m
    /// and moves in whole shift quanta as the eye walks.
    pub grid_origin: IVec2,
}

impl WindowFrame {
    /// A frame at `anchor` whose local +Z (toward the beach) faces `toward` (the sea's swell direction, world; any
    /// length but 0), so the swell enters through local -Z as in Swash.
    pub fn facing(anchor: Vec2, toward: Vec2) -> Self {
        let t = toward.try_normalize().unwrap_or(Vec2::Y);
        Self { anchor, rotation: (-t.x).atan2(t.y), grid_origin: IVec2::ZERO }
    }

    /// A frame at `anchor` whose open sea lies towards `seaward` (local -Z), as `ShoreFrame::new`.
    pub fn from_seaward(anchor: Vec2, seaward: Vec2) -> Self {
        Self::facing(anchor, -seaward)
    }

    /// Local +X and +Z in world (x, z).
    pub fn axes(&self) -> (Vec2, Vec2) {
        let (s, c) = self.rotation.sin_cos();
        (Vec2::new(c, s), Vec2::new(-s, c))
    }

    /// World (x, z) to local.
    pub fn to_local(&self, world: Vec2) -> Vec2 {
        let d = world - self.anchor;
        let (ex, ez) = self.axes();
        Vec2::new(d.dot(ex), d.dot(ez))
    }

    /// Local to world (x, z).
    pub fn to_world(&self, local: Vec2) -> Vec2 {
        let (ex, ez) = self.axes();
        self.anchor + ex * local.x + ez * local.y
    }

    /// A world direction in the local frame.
    pub fn dir_to_local(&self, dir: Vec2) -> Vec2 {
        let (ex, ez) = self.axes();
        Vec2::new(dir.dot(ex), dir.dot(ez))
    }

    /// World (x, z) of the grid's centre when cells are `dx` m.
    pub fn grid_centre(&self, dx: f32) -> Vec2 {
        self.to_world(Vec2::new(self.grid_origin.x as f32 * dx, self.grid_origin.y as f32 * dx))
    }

    /// The solver frame this grid stands at (`frame.rs`), for `ShorePlacement` and the readback (B1).
    pub fn shore_frame(&self, size: f32, dx: f32) -> ShoreFrame {
        let (ex, ez) = self.axes();
        ShoreFrame { at: self.grid_centre(dx), size, ex, ez }
    }
}

/// A grid move in water cells (`sf_shore::window::plan_move`): the grid's centre moves this many cells along its
/// local x and z axes (D2; shared by the CPU side and the GPU copy-shift).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shift {
    pub x: i32,
    pub y: i32,
}

impl Shift {
    /// A move of `(x, y)` water cells.
    #[must_use]
    pub fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// True when the move changes nothing.
    #[must_use]
    pub fn is_zero(self) -> bool {
        self.x == 0 && self.y == 0
    }

    /// The same world move in `side` cells of a map covering the same domain as `cells` water cells: the grid
    /// quantum keeps it a whole number of cells ([`shift_quantum`]).
    #[must_use]
    pub fn scaled(self, cells: u32, side: u32) -> Self {
        Self { x: cell_shift(self.x, cells, side), y: cell_shift(self.y, cells, side) }
    }

    /// The same move in blocks of `block` water cells.
    #[must_use]
    pub fn blocks(self, block: u32) -> Self {
        assert!(self.x % block as i32 == 0 && self.y % block as i32 == 0, "move {self:?} is not whole {block}-cell blocks");
        Self { x: self.x / block as i32, y: self.y / block as i32 }
    }
}

/// A move `m` water cells in a map of `side` cells over the same domain as `cells` water cells.
fn cell_shift(m: i32, cells: u32, side: u32) -> i32 {
    let num = i64::from(m) * i64::from(side);
    assert!(num % i64::from(cells) == 0, "a move of {m} water cells is not a whole number of {side}-cell texels");
    (num / i64::from(cells)) as i32
}

/// The entering strip of a map of `side` cells along one axis for a move `m`: the indices the copy-shift left
/// empty (`(start, end)`, exclusive end), `None` when the axis did not move.
pub fn entering_axis(side: u32, m: i32) -> Option<(u32, u32)> {
    match m.cmp(&0) {
        std::cmp::Ordering::Greater => {
            let k = u32::try_from(m).unwrap_or(side).min(side);
            (k > 0).then_some((side - k, side))
        }
        std::cmp::Ordering::Less => {
            let k = u32::try_from(-m).unwrap_or(side).min(side);
            (k > 0).then_some((0, k))
        }
        std::cmp::Ordering::Equal => None,
    }
}

/// The rectangles `[x0, y0, x1, y1]` (exclusive end) of a map of `side` cells that a copy-shift of `shift` fills:
/// one strip per moved axis (their corner overlaps; the fills are deterministic).
#[must_use]
pub fn entering_rects(side: u32, shift: Shift) -> Vec<[u32; 4]> {
    let mut rects = Vec::with_capacity(2);
    if let Some((x0, x1)) = entering_axis(side, shift.x) {
        rects.push([x0, 0, x1, side]);
    }
    if let Some((y0, y1)) = entering_axis(side, shift.y) {
        rects.push([0, y0, side, y1]);
    }
    rects
}

/// What a moving shore window asks its host for (`shore-sim.md` "The window", D3): the coast probe, the shore
/// setup at engage and the entering-strip fill of each move.
pub trait ShoreHost: Send + Sync {
    /// The coast around the eye: sea level, swell direction and ground height.
    fn coast(&self) -> &dyn CoastProbe;
    /// The shore setup for the window's grid at `frame` (the level's land, sea and objects; the CPU twin of the
    /// bed and solids, replaced by `fill_bed` when a terrain is active).
    fn setup(&self, frame: &ShoreFrame, cells: u32) -> Option<ShoreSetup>;
    /// The entering-strip fill of a move by `shift` water cells, the grid at `frame`.
    fn strips(&self, frame: &ShoreFrame, cells: u32, shift: Shift) -> Option<StripFill>;
}

/// The generic [`ShoreHost`]: a level's land, objects and sea. Holds an owned copy of the level, so a host resource
/// needs no borrow.
#[derive(Clone, Debug)]
pub struct LevelCoast {
    pub level: Level,
    pub sea_level: f32,
    pub toward: Vec2,
}

impl LevelCoast {
    /// The host for a level with a sea; `None` without one.
    #[must_use]
    pub fn from_level(level: &Level) -> Option<Self> {
        let sea = level.sea?;
        Some(Self { level: level.clone(), sea_level: sea.level as f32, toward: sea.toward })
    }
}

impl CoastProbe for LevelCoast {
    fn sea_level(&self) -> f32 {
        self.sea_level
    }

    fn toward(&self) -> Vec2 {
        self.toward
    }

    fn ground(&self, world: Vec2) -> f32 {
        bed_world(self.level.land.as_ref(), world.as_dvec2())
    }
}

impl ShoreHost for LevelCoast {
    fn coast(&self) -> &dyn CoastProbe {
        self
    }

    fn setup(&self, frame: &ShoreFrame, cells: u32) -> Option<ShoreSetup> {
        Some(ShoreSetup::for_frame(&self.level, *frame, self.sea_level, self.toward, cells))
    }

    fn strips(&self, frame: &ShoreFrame, cells: u32, shift: Shift) -> Option<StripFill> {
        // A level drawn through the terrain fills the bed and scene map on the GPU (`fill_bed` on the strips); the
        // CPU work here is the objects' raster and the strip's bed from the land (the host's CPU copy: rim targets and
        // audio map). Greybox levels also get the scene map from the CPU.
        if matches!(self.level.land_draw, sf_level::LandDraw::Terrain) {
            Some(crate::strip_fill_objects(&self.level, frame, cells, self.sea_level, shift))
        } else {
            Some(strip_fill(&self.level, frame, cells, self.sea_level, shift))
        }
    }
}

/// Cells per block of the front map: 8 at high and ultra, 4 below (Swash `src/sim/Water.ts:196`).
#[must_use]
pub fn front_block(cells: u32) -> u32 {
    if cells >= 1536 { 8 } else { 4 }
}

/// Cells per block of the raft map: about 37.5 cm (Swash `src/sim/Water.ts:204`).
#[must_use]
pub fn raft_block(size: f32, cells: u32) -> u32 {
    let dx = size / cells.max(1) as f32;
    ((0.375 / dx).round() as u32).max(2)
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

fn lcm(a: u32, b: u32) -> u32 {
    if a == 0 || b == 0 {
        0
    } else {
        a / gcd(a, b) * b
    }
}

/// Water cells a grid move is a multiple of: the lcm of the front block, the raft block and the water cells per sand
/// cell (`cells / gcd(cells, sand_cells)`), so every block map and the sand grid stay aligned across a move
/// (`shore-sim.md` "Follow"). At the default 72 m window: 24 cells at 1536 water / 2048 sand, 12 at 768 / 1024,
/// 20 at 1024 / 2048, 88 at 2048 / 2048.
#[must_use]
pub fn shift_quantum(cells: u32, sand_cells: u32) -> u32 {
    shift_quantum_for(DEFAULT_WINDOW_SIZE, cells, sand_cells)
}

/// [`shift_quantum`] for a window `size` metres wide (the raft block follows the cell size, `Water.ts:204`).
#[must_use]
pub fn shift_quantum_for(size: f32, cells: u32, sand_cells: u32) -> u32 {
    let sand = sand_cells.max(1);
    let front = front_block(cells);
    let raft = raft_block(size, cells);
    let ratio = cells.max(1) / gcd(cells.max(1), sand);
    lcm(lcm(front, raft), ratio).max(1)
}

fn classify(g: f32, sea: f32, min_depth: f32, dry: &mut bool, deep: &mut bool) {
    if g > sea {
        *dry = true;
    }
    if g < sea - min_depth {
        *deep = true;
    }
}

/// Ring distance from `eye` to a place where dry land and water deeper than `min_depth` are both within that
/// radius, m; `None` when they are not both found within `reach`. This is the engagement distance: a coast lies
/// between the dry and deep samples, inside the disc.
fn coast_distance(probe: &dyn CoastProbe, eye: Vec2, reach: f32, min_depth: f32) -> Option<f32> {
    let sea = probe.sea_level();
    let mut dry = false;
    let mut deep = false;
    let mut r = 0.0f32;
    loop {
        if r == 0.0 {
            classify(probe.ground(eye), sea, min_depth, &mut dry, &mut deep);
        } else {
            for k in 0..PROBE_RAYS {
                let a = std::f32::consts::TAU * k as f32 / PROBE_RAYS as f32;
                let p = eye + Vec2::new(a.cos(), a.sin()) * r;
                classify(probe.ground(p), sea, min_depth, &mut dry, &mut deep);
            }
        }
        if dry && deep {
            return Some(r);
        }
        if r >= reach {
            return None;
        }
        r = (r + PROBE_STEP).min(reach);
    }
}

/// Snap `eye` to the cell lattice of a frame rotated by `rotation` with cell size `dx`, in world (x, z).
fn snap_anchor(eye: Vec2, rotation: f32, dx: f32) -> Vec2 {
    let (s, c) = rotation.sin_cos();
    let ex = Vec2::new(c, s);
    let ez = Vec2::new(-s, c);
    let lx = (eye.dot(ex) / dx).round() * dx;
    let lz = (eye.dot(ez) / dx).round() * dx;
    ex * lx + ez * lz
}

/// The shore window: its state machine, frame, weight and measured placement (`shore-sim.md` "The window", D1).
#[derive(Clone, Debug, PartialEq)]
pub struct ShoreWindow {
    settings: WindowSettings,
    warmup_total: f32,
    cells: u32,
    sand_cells: u32,
    dx: f32,
    state: WindowState,
    frame: Option<WindowFrame>,
    weight: f32,
    fade_to: f32,
    warmup_done: f32,
    pinned: bool,
    /// The host holds the warm-up while its solver is not stepping yet (pipelines compiling): no chunk is planned
    /// that the render world would run all at once later (S3).
    warmup_hold: bool,
    placement: Option<ShorePlacement>,
    sea_level: f32,
}

impl ShoreWindow {
    /// A window that is off until a coast is near the eye, at `cells` cells per side (`solver_cells`).
    #[must_use]
    pub fn new(settings: &ShoreSettings, cells: u32) -> Self {
        let cells = solver_cells(cells);
        let sand_cells = sand_cells_for(cells);
        let w = settings.window;
        Self {
            settings: w,
            warmup_total: settings.warmup,
            cells,
            sand_cells,
            dx: w.size / cells as f32,
            state: WindowState::Off,
            frame: None,
            weight: 0.0,
            fade_to: 0.0,
            warmup_done: 0.0,
            pinned: false,
            warmup_hold: false,
            placement: None,
            sea_level: 0.0,
        }
    }

    /// Holds (true) or releases the warm-up: while held, a warming window plans no warm-up seconds (its solver has
    /// not stepped yet); release and engagement checks run as usual.
    pub fn hold_warmup(&mut self, hold: bool) {
        self.warmup_hold = hold;
    }

    /// A pinned window on a level's `shore` line: live at once, never moves or releases.
    #[must_use]
    pub fn pinned(settings: &ShoreSettings, cells: u32, frame: WindowFrame) -> Self {
        let mut w = Self::new(settings, cells);
        w.frame = Some(frame);
        w.state = WindowState::Live;
        w.weight = 1.0;
        w.pinned = true;
        w
    }

    /// Advances the window one frame: engages, warms up, fades or releases; a pinned window only measures itself.
    /// `dt` is the frame's seconds (the fade rate); the warm-up advances `shore.window.warmup_per_frame` per call.
    pub fn update(&mut self, eye: Vec2, dt: f32, probe: &dyn CoastProbe) {
        if self.pinned {
            if self.frame.is_some() && self.placement.is_none() {
                self.measure(probe);
            }
            return;
        }
        let s = self.settings;
        let release_reach = s.engage_m + s.release_m;
        match self.state {
            WindowState::Off => {
                if coast_distance(probe, eye, s.engage_m, s.min_depth).is_some() {
                    self.engage(eye, probe);
                }
            }
            WindowState::WarmingUp => {
                if coast_distance(probe, eye, release_reach, s.min_depth).is_none() {
                    self.begin_fade(0.0);
                } else if !self.warmup_hold {
                    self.warmup_done += s.warmup_per_frame;
                    if self.warmup_done >= self.warmup_total {
                        if s.fade_s > 0.0 {
                            self.state = WindowState::Fading;
                            self.fade_to = 1.0;
                        } else {
                            self.state = WindowState::Live;
                            self.weight = 1.0;
                        }
                    }
                }
            }
            WindowState::Live => {
                if coast_distance(probe, eye, release_reach, s.min_depth).is_none() {
                    self.begin_fade(0.0);
                }
            }
            WindowState::Fading => {
                if self.fade_to > 0.5 && coast_distance(probe, eye, release_reach, s.min_depth).is_none() {
                    self.fade_to = 0.0;
                }
                let step = if s.fade_s > 0.0 { dt.max(0.0) / s.fade_s } else { 1.0 };
                if self.fade_to > 0.5 {
                    self.weight = (self.weight + step).min(1.0);
                    if self.weight >= 1.0 {
                        self.state = WindowState::Live;
                    }
                } else {
                    self.weight = (self.weight - step).max(0.0);
                    if self.weight <= 0.0 {
                        self.turn_off();
                    }
                }
            }
        }
    }

    fn engage(&mut self, eye: Vec2, probe: &dyn CoastProbe) {
        let toward = probe.toward();
        let toward = if toward.is_finite() && toward.length_squared() > 0.0 { toward } else { Vec2::Y };
        let rotation = WindowFrame::facing(Vec2::ZERO, toward).rotation;
        let anchor = snap_anchor(eye, rotation, self.dx);
        self.frame = Some(WindowFrame { anchor, rotation, grid_origin: IVec2::ZERO });
        self.state = WindowState::WarmingUp;
        self.warmup_done = 0.0;
        self.weight = 0.0;
        self.fade_to = 0.0;
        self.measure(probe);
    }

    fn measure(&mut self, probe: &dyn CoastProbe) {
        let Some(frame) = self.frame else { return };
        let sea_level = probe.sea_level();
        let sf = frame.shore_frame(self.settings.size, self.dx);
        let placement = ShorePlacement::measure(&sf, |p| probe.ground(p) - sea_level);
        self.sea_level = sea_level;
        self.placement = Some(placement);
    }

    fn begin_fade(&mut self, to: f32) {
        self.fade_to = to;
        if to <= 0.0 && self.weight <= 0.0 {
            self.turn_off();
        } else {
            self.state = WindowState::Fading;
        }
    }

    fn turn_off(&mut self) {
        self.state = WindowState::Off;
        self.frame = None;
        self.placement = None;
        self.weight = 0.0;
        self.fade_to = 0.0;
        self.warmup_done = 0.0;
    }

    /// The cell move the grid should take for `eye`: when the eye's local offset from the grid centre passes
    /// `shore.window.recentre_m` on an axis, that offset rounded to the shift quantum; `None` when the window is
    /// pinned, not following, or the eye is within the recentre distance. Apply it with [`Self::shift`].
    #[must_use]
    pub fn plan_move(&self, eye: Vec2) -> Option<IVec2> {
        if self.pinned {
            return None;
        }
        let following = matches!(self.state, WindowState::WarmingUp | WindowState::Live)
            || (self.state == WindowState::Fading && self.fade_to > 0.5);
        if !following {
            return None;
        }
        let frame = self.frame?;
        let local = frame.to_local(eye);
        let centre = Vec2::new(frame.grid_origin.x as f32 * self.dx, frame.grid_origin.y as f32 * self.dx);
        let off = local - centre;
        let recentre = self.settings.recentre_m;
        let over_x = off.x.abs() > recentre;
        let over_z = off.y.abs() > recentre;
        if !over_x && !over_z {
            return None;
        }
        let q = shift_quantum_for(self.settings.size, self.cells, self.sand_cells);
        let qf = q as f32;
        let mut mx = (off.x / self.dx / qf).round() as i32 * q as i32;
        let mut my = (off.y / self.dx / qf).round() as i32 * q as i32;
        if mx == 0 && over_x {
            mx = if off.x >= 0.0 { q as i32 } else { -(q as i32) };
        }
        if my == 0 && over_z {
            my = if off.y >= 0.0 { q as i32 } else { -(q as i32) };
        }
        Some(IVec2::new(mx, my))
    }

    /// Moves the grid by `cells` (a move from [`Self::plan_move`]); a pinned window never moves.
    pub fn shift(&mut self, cells: IVec2) {
        if self.pinned {
            return;
        }
        if let Some(frame) = &mut self.frame {
            frame.grid_origin += cells;
        }
    }

    /// The window's state.
    #[must_use]
    pub fn state(&self) -> WindowState {
        self.state
    }

    /// The frame while engaged (`None` when off); a pinned window always has one.
    #[must_use]
    pub fn frame(&self) -> Option<WindowFrame> {
        self.frame
    }

    /// The weight the water level map gives the window's input: 0 while off or warming up, ramps over
    /// `shore.window.fade_s` to 1 when live.
    #[must_use]
    pub fn weight(&self) -> f32 {
        self.weight
    }

    /// Rim and far depths measured from the terrain at engage, kept across moves (`None` when off).
    #[must_use]
    pub fn placement(&self) -> Option<ShorePlacement> {
        self.placement
    }

    /// The sea's rest level measured at engage, world Y, m.
    #[must_use]
    pub fn sea_level(&self) -> f32 {
        self.sea_level
    }

    /// Cells per side of the water grid (rounded to a multiple of 8).
    #[must_use]
    pub fn cells(&self) -> u32 {
        self.cells
    }

    /// Cells per side of the sand grid at this quality (`sand::sand_cells_for`).
    #[must_use]
    pub fn sand_cells(&self) -> u32 {
        self.sand_cells
    }

    /// Cell size, m: `shore.window.size / cells`.
    #[must_use]
    pub fn dx(&self) -> f32 {
        self.dx
    }

    /// Side of the window, m.
    #[must_use]
    pub fn size(&self) -> f32 {
        self.settings.size
    }

    /// Simulated seconds of warm-up done so far.
    #[must_use]
    pub fn warmup_done(&self) -> f32 {
        self.warmup_done
    }

    /// Simulated seconds of warm-up the window runs before it fades in (`shore.warmup`).
    #[must_use]
    pub fn warmup_total(&self) -> f32 {
        self.warmup_total
    }

    /// Simulated seconds of warm-up per frame (`shore.window.warmup_per_frame`).
    #[must_use]
    pub fn warmup_per_frame(&self) -> f32 {
        self.settings.warmup_per_frame
    }

    /// Whether a level's `shore` line pinned this window.
    #[must_use]
    pub fn is_pinned(&self) -> bool {
        self.pinned
    }
}
