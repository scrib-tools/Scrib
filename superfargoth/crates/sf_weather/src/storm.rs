//! Lightning of patches that drift (weather/patches.md). A patch is far smaller than the disk the climates' strikes are
//! spread over ([`crate::world_strikes`]), so each has its own, all inside it: who stands in it is in a whole storm.
//! A pure function of the seed, the patch and the strike's time, as the climates' strikes are.

use glam::DVec2;

use crate::book::{ClimateIx, WeatherBook};
use crate::frame::{LIGHTNING_BUCKET_HOURS, LIGHTNING_CAP_PER_HOUR, LightningStrike, StrikeGround, WORLD_STRIKE_RADIUS_M, cloud_base, poisson, thunder};
use crate::hash::{self, salt};
use crate::map::{ClimateRaster, Site};
use crate::patch::{LivePatch, PatchEvent, add_patches, over};
use crate::state::{PRECIP, WeatherState};

/// Most strikes tried per bucket on average; a patch that needs more has shorter buckets.
const BUCKET_MEAN: f64 = 16.0; // tunables: const (far below what `poisson` counts to; changes no rate)

/// The patches of a span of time, and what they leave of the climates.
pub(crate) struct Storms<'a> {
    book: &'a WeatherBook,
    state: &'a WeatherState,
    raster: &'a ClimateRaster,
    patches: Vec<PatchEvent>,
}

impl<'a> Storms<'a> {
    pub fn new(book: &'a WeatherBook, state: &'a WeatherState, raster: &'a ClimateRaster, from: f64, to: f64) -> Self {
        Self { book, state, raster, patches: state.patches_between(book, from, to) }
    }

    fn live(&self, t: f64) -> Vec<LivePatch> {
        self.patches.iter().map(|e| e.at(t)).filter(|p| p.weight > 0.0).collect()
    }

    fn site(&self, live: &[LivePatch], p: DVec2, t: f64) -> Site {
        let mut site = self.raster.site_at(p);
        add_patches(&mut site, live, p, |c| self.state.forced_share(self.book, c, t));
        site
    }

    /// The share of the precipitation that `of` brings at a place.
    fn share(&self, site: &[(ClimateIx, f32)], of: impl Fn(ClimateIx) -> bool) -> f32 {
        over(site, |c| self.book.patch_windows(c)).iter().filter(|e| of(e.0)).map(|e| e.1[PRECIP]).sum()
    }

    /// How much of the climates' own strikes the patches at `p` leave, 0..1.
    pub fn room(&self, p: DVec2, t: f64) -> f32 {
        if self.patches.is_empty() {
            return 1.0;
        }
        self.share(&self.site(&self.live(t), p, t), |c| self.book.patch_preset(c).is_none())
    }

    /// The patches' strikes in `[from, to)` within [`WORLD_STRIKE_RADIUS_M`] of `camera`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
    pub fn strikes(&self, ground: &StrikeGround, camera: DVec2, from: f64, to: f64, out: &mut Vec<LightningStrike>) {
        for e in &self.patches {
            let Some(preset) = self.book.patch_preset(e.row) else { continue };
            let Some(l) = &self.book.preset_record(preset).lightning else { continue };
            let reach = e.radius + 0.5 * e.edge + e.ragged;
            // Tried all over its reach, as densely as the storm's own rate over its radius.
            let per_hour = f64::from(l.per_hour.clamp(0.0, LIGHTNING_CAP_PER_HOUR)) * (reach / e.radius).powi(2);
            let bucket = LIGHTNING_BUCKET_HOURS / (per_hour * LIGHTNING_BUCKET_HOURS / BUCKET_MEAN).ceil().max(1.0);
            let key = hash::mix(u64::from(e.seed));
            for b in (from / bucket).floor() as i64..=(to / bucket).floor() as i64 {
                let count = poisson(per_hour * bucket, hash::unit(hash::hash(self.state.seed, key, salt::STRIKE_COUNT, b as u64)));
                for i in 0..count {
                    let h = hash::hash(self.state.seed, key, salt::STRIKE, (b as u64).wrapping_mul(64).wrapping_add(i));
                    let time = (b as f64 + hash::unit(h)) * bucket;
                    if time < from || time >= to {
                        continue;
                    }
                    let patch = e.at(time);
                    let around = hash::unit(hash::mix(h ^ 5)) * std::f64::consts::TAU;
                    let pos = patch.centre + DVec2::from_angle(around) * reach * hash::unit(hash::mix(h ^ 6)).sqrt();
                    let own = patch.weight_at(pos);
                    if own <= 0.0 || pos.distance(camera) > WORLD_STRIKE_RADIUS_M {
                        continue;
                    }
                    let live = self.live(time);
                    let site = self.site(&live, pos, time);
                    // Where patches of one kind overlap, each strikes for its part of the storm.
                    let kind: f32 = live.iter().filter(|p| p.row == e.row).map(|p| p.weight_at(pos)).sum();
                    let share = self.share(&site, |c| c == e.row) * own / kind.max(own);
                    if hash::unit(hash::mix(h ^ 1)) >= f64::from(share) {
                        continue;
                    }
                    let Some(climate) = self.raster.site_at(pos).iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|e| e.0) else { continue };
                    let cloud_base_m = cloud_base(self.book, &self.state.blend_at(self.book, &site, time)) + ground.cloud_base_lift_m;
                    let foot = ground.land.and_then(|land| crate::strike::pick(&l.bolt.seek, land, h, pos, cloud_base_m));
                    let mut strike = LightningStrike {
                        time,
                        climate,
                        azimuth: 0.0,
                        distance_m: 0.0,
                        flash: l.flash,
                        fade_s: l.fade_s,
                        thunder: thunder(l, h),
                        seed: h,
                        pos: None,
                        foot,
                        cloud_base_m,
                        bolt: l.bolt,
                    };
                    strike.seen_from(foot.map_or(pos, |f| f.pos), camera);
                    out.push(strike);
                }
            }
        }
    }
}
