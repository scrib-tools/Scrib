//! The gate of a scatter layer: which of its placements are there at all.

use std::sync::Arc;
use std::time::Duration;

use bevy_asset::{AssetServer, UntypedHandle};
use bevy_ecs::prelude::*;
use bevy_log::info;
use bevy_time::{Real, Time};
use sf_tunables::{Def, Type};
use sf_tunables_bevy::Tunables;
use sf_world::{IndexedPlacement, PlacementClass, PlacementId};
use sf_world_bevy::{ActivateCx, LoadedModel, PlacementSpawner, PlacementSpawners, SpawnCx, StaticGpuCulling, Streaming};

use crate::tunables;

/// A layer of the scatter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScatterLayer {
    Rocks,
    Canopy,
    Understorey,
    Ground,
}

/// The values the resident cells were spawned with. It only changes together with a reload of them, so a cell never
/// holds what another view let in.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct ScatterView {
    /// By [`ScatterLayer`].
    show: [bool; 4],
    density: f32,
    understorey_m: f32,
    ground_m: f32,
    fade: f32,
    batched: bool,
    /// The app draws instance batches.
    pub(crate) can_batch: bool,
}

impl Default for ScatterView {
    fn default() -> Self {
        Self::of(&sf_tunables::Tunables::default())
    }
}

/// A def's value in `store`, or its default when nobody registered it.
fn read<T: Type + Sync + Copy>(store: &sf_tunables::Tunables, def: &Def<T>) -> T
where
    for<'a> T::Read<'a>: Into<T>,
{
    store.id_of(def).map_or_else(|_| def.default_value(), |id| store.read(id).into())
}

impl ScatterView {
    /// The values `store` holds.
    #[must_use]
    pub fn of(store: &sf_tunables::Tunables) -> Self {
        Self {
            show: [&tunables::SHOW_ROCKS, &tunables::SHOW_CANOPY, &tunables::SHOW_UNDERSTOREY, &tunables::SHOW_GROUND].map(|d| read(store, d)),
            density: read(store, &tunables::DENSITY),
            understorey_m: read(store, &tunables::DRAW_UNDERSTOREY),
            ground_m: read(store, &tunables::DRAW_GROUND),
            fade: read(store, &tunables::DRAW_FADE),
            batched: read(store, &tunables::BATCHED),
            can_batch: false,
        }
    }

    /// Whether placement `id` of `layer` is there. The high bits of the id decide on the density, so a lower one
    /// keeps a subset of what a higher one keeps.
    #[must_use]
    pub fn lets_in(&self, layer: ScatterLayer, id: PlacementId) -> bool {
        // tunables: const (maths: the values of 32 bits)
        const SPAN: f64 = 4_294_967_296.0;
        let high = u32::try_from(id.0 >> 96).unwrap_or(u32::MAX);
        self.show[layer as usize] && f64::from(high) < f64::from(self.density) * SPAN
    }

    /// Whether plants are slots of an instance batch instead of an entity each. Batches draw only where every view culls on the
    /// graphics card, which [`StaticGpuCulling`] says.
    #[must_use]
    pub fn batches(&self, world: &World) -> bool {
        self.batched && self.can_batch && StaticGpuCulling::on(world)
    }

    /// The draw distance of `layer` and the fade band past it, m; `None`: only streaming and size culling end it.
    #[must_use]
    pub fn draw_m(&self, layer: ScatterLayer) -> Option<[f32; 2]> {
        let end = match layer {
            ScatterLayer::Rocks | ScatterLayer::Canopy => return None,
            ScatterLayer::Understorey => self.understorey_m,
            ScatterLayer::Ground => self.ground_m,
        };
        Some([end, end * self.fade])
    }
}

/// A class's spawner behind its layer's switch and the density ([`ScatterView`]).
pub struct GateSpawner {
    inner: Arc<dyn PlacementSpawner>,
    layer: ScatterLayer,
}

impl GateSpawner {
    fn open(&self, world: &World, p: &IndexedPlacement) -> bool {
        world.get_resource::<ScatterView>().is_none_or(|v| v.lets_in(self.layer, p.placement.id))
    }
}

impl PlacementSpawner for GateSpawner {
    fn spawn(&self, world: &mut World, cx: &SpawnCx<'_>, placement: &IndexedPlacement) -> u32 {
        if self.open(world, placement) { self.inner.spawn(world, cx, placement) } else { 0 }
    }
    fn needs_model(&self, placement: &IndexedPlacement) -> bool {
        self.inner.needs_model(placement)
    }
    fn prepare(&self, assets: &AssetServer, placement: &IndexedPlacement, model: Option<&LoadedModel>) -> Option<UntypedHandle> {
        self.inner.prepare(assets, placement, model)
    }
    fn activate(&self, world: &mut World, cx: &ActivateCx<'_>, placement: &IndexedPlacement) {
        if self.open(world, placement) {
            self.inner.activate(world, cx, placement);
        }
    }
    // Always: what an earlier view let in has to be cleaned up.
    fn deactivate(&self, world: &mut World, cx: &ActivateCx<'_>, placement: &IndexedPlacement) {
        self.inner.deactivate(world, cx, placement);
    }
}

/// Puts `class` behind `layer`'s gate. Call it after every hook that makes something of the class (physics): what the
/// gate keeps out never reaches them.
pub fn gate(spawners: &mut PlacementSpawners, class: PlacementClass, layer: ScatterLayer) {
    spawners.wrap(class, |inner| Arc::new(GateSpawner { inner, layer }));
}

/// The view a run starts with, before anything streams.
pub(crate) fn start(tunables: Res<Tunables>, mut view: ResMut<ScatterView>) {
    *view = ScatterView { can_batch: view.can_batch, ..ScatterView::of(&tunables.0) };
}

/// A live change: once the wanted values stood still for `scatter.settle_s`, the view takes them and every resident
/// cell reloads through it.
pub(crate) fn follow(
    tunables: Res<Tunables>,
    time: Res<Time<Real>>,
    mut view: ResMut<ScatterView>,
    streaming: Option<ResMut<Streaming>>,
    mut wanted: Local<Option<(ScatterView, Duration)>>,
) {
    let now = time.elapsed();
    if tunables.is_changed() {
        let want = ScatterView { can_batch: view.can_batch, ..ScatterView::of(&tunables.0) };
        if want == *view {
            *wanted = None;
        } else if wanted.as_ref().is_none_or(|(w, _)| *w != want) {
            *wanted = Some((want, now));
        }
    }
    let settle = Duration::from_secs_f32(read(&tunables.0, &tunables::SETTLE_S));
    let Some((want, _)) = wanted.take_if(|(_, since)| now.saturating_sub(*since) >= settle) else { return };
    info!("scatter: {want:?}, the resident cells reload");
    *view = want;
    if let Some(mut s) = streaming {
        s.reload_resident();
    }
}
