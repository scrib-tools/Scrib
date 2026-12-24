//! The main weather of a world and the patches it sends (weather/patches.md "Design" 1-3): the
//! records of [`crate::moving`] resolved for one world's raster.
//!
//! Everything is a pure function of the seed, the records and the clock. Every climate changes on
//! the world's clock; slot `k` has one [`Regime`], and the climates draw with their own chances
//! times the regime's factors. A preset a patch kind carries is not drawn: patches bring it.
//!
//! **How often.** A regime comes with chance `weight x sum(mean chance x factor)`, the mean over
//! the land. Where the regimes' weighted factors for each preset add up to one, the draws of a
//! climate with the mean chances then have those chances exactly over a long time. A patch kind's
//! rate is what covers the land for the preset's mean share of the time, shared out over the
//! regimes by the same factor.

use std::sync::Arc;

use glam::DVec2;
use sf_records::{RecordDb, RecordId};
use smallvec::SmallVec;

use crate::book::{BookClimate, ClimateIx, Clock, PresetIx, WeatherBook};
use crate::hash::{self, salt};
use crate::map::ClimateRaster;
use crate::moving::{MainWeather, PatchKind, Regime};
use crate::patch::{LivePatch, PatchEvent, Windows, lerp};
use crate::records::Climate;
use crate::state::{CHANNELS, CLOUDS, CUES, FOG, PRECIP, SKY, WIND, WeatherState, Weights, pick};

/// Scripted weights may raise a kind's rate up to this factor over what its records give.
const RATE_HEADROOM: f64 = 2.0; // tunables: const (how far candidates are thinned; changes no rate)
/// A share of the time nearer to 1 than this can't be reached with patches that overlap.
const MOST_SHARE: f64 = 0.9;

/// The records as loaded, sorted by id so that load order changes nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MovingRecords {
    /// The first by id counts.
    pub main: Option<(RecordId, MainWeather)>,
    pub regimes: Vec<(RecordId, Regime)>,
    pub patches: Vec<(RecordId, PatchKind)>,
}

impl MovingRecords {
    pub fn new(
        main: impl IntoIterator<Item = (RecordId, MainWeather)>,
        regimes: impl IntoIterator<Item = (RecordId, Regime)>,
        patches: impl IntoIterator<Item = (RecordId, PatchKind)>,
    ) -> Self {
        let mut regimes: Vec<_> = regimes.into_iter().collect();
        let mut patches: Vec<_> = patches.into_iter().collect();
        regimes.sort_by(|a, b| a.0.cmp(&b.0));
        patches.sort_by(|a, b| a.0.cmp(&b.0));
        Self { main: main.into_iter().min_by(|a, b| a.0.cmp(&b.0)), regimes, patches }
    }

    pub fn from_db(db: &RecordDb) -> Self {
        Self::new(
            db.iter::<MainWeather>().map(|(id, r)| (id.clone(), r.clone())),
            db.iter::<Regime>().map(|(id, r)| (id.clone(), r.clone())),
            db.iter::<PatchKind>().map(|(id, r)| (id.clone(), r.clone())),
        )
    }
}

struct BookRegime {
    id: RecordId,
    chance: f32,
    /// Factor per preset.
    factors: Vec<f32>,
}

struct BookKind {
    key: u64,
    record: PatchKind,
    preset: PresetIx,
    under: Option<PresetIx>,
    windows: Windows,
    /// Candidates come one per this many game hours; each happens with [`Moving::accept`].
    every_hours: f64,
    /// Chance of a candidate by regime, before scripted weights.
    accept: Vec<f64>,
    /// Land-weighted chance of the preset in the records.
    mean_chance: f64,
}

/// One world's main weather and patch kinds.
pub(crate) struct Moving {
    main: MainWeather,
    clock: Clock,
    regimes: Vec<BookRegime>,
    kinds: Vec<BookKind>,
    /// The kinds' rows: climates from this index on.
    first_row: u32,
    /// Presets by cloud cover: with one draw for all, a climate with a little more rain than its
    /// neighbour has the same weather or the next one up.
    rank: Vec<u32>,
    /// Climates with their squares of land.
    land: Vec<(ClimateIx, Vec<u32>)>,
    raster: ClimateRaster,
}

impl WeatherBook {
    /// The records of weather that travels; it stays off until [`WeatherBook::set_moving`].
    pub fn set_moving_records(&mut self, records: MovingRecords) {
        self.moving_records = records;
    }

    pub fn moving_records(&self) -> &MovingRecords {
        &self.moving_records
    }

    /// Turns the travelling weather on for the world of `raster`, or off (`None`: every climate on
    /// its own clock, no patches). Returns whether it is on: a world without a main weather record
    /// or without land has none. The same seed gives the same weather each time it is turned on.
    pub fn set_moving(&mut self, raster: Option<&ClimateRaster>) -> bool {
        self.climates.truncate(self.climate_count());
        self.moving = None;
        for c in &mut self.climates {
            c.follow(Clock::new(c.key, c.record.change_interval_hours));
        }
        let records = std::mem::take(&mut self.moving_records);
        if let (Some((id, main)), Some(raster)) = (&records.main, raster) {
            self.resolve_moving(id, main, &records, raster);
        }
        self.moving_records = records;
        self.moving.is_some()
    }

    fn resolve_moving(&mut self, id: &RecordId, main: &MainWeather, records: &MovingRecords, raster: &ClimateRaster) {
        let land = raster.land();
        let squares: usize = land.iter().map(|(_, s)| s.len()).sum();
        if squares == 0 {
            return;
        }
        let mut warnings = Vec::new();
        #[allow(clippy::cast_precision_loss)]
        let mean_chance = |p: PresetIx| -> f64 { land.iter().map(|(c, s)| chance(&self.c(*c).weights, p) * s.len() as f64).sum::<f64>() / squares as f64 };
        let mut regimes: Vec<BookRegime> = records
            .regimes
            .iter()
            .map(|(id, r)| {
                let mut factors = vec![1.0; self.presets.len()];
                for (preset, f) in &r.presets {
                    match self.preset(preset) {
                        Some(p) => factors[p.0 as usize] = f.max(0.0),
                        None => warnings.push(format!("regime {id}: unknown preset {preset}")),
                    }
                }
                BookRegime { id: id.clone(), chance: r.weight.max(0.0), factors }
            })
            .collect();
        if regimes.is_empty() {
            regimes.push(BookRegime { id: id.clone(), chance: 1.0, factors: vec![1.0; self.presets.len()] });
        }
        let means: Vec<f64> = (0..self.presets.len()).map(|p| mean_chance(PresetIx(ix(p)))).collect();
        #[allow(clippy::cast_possible_truncation)]
        let fit = |r: &BookRegime| r.chance * r.factors.iter().zip(&means).map(|(f, m)| f64::from(*f) * m).sum::<f64>() as f32;
        let mut chances: Vec<f32> = regimes.iter().map(fit).collect();
        if chances.iter().sum::<f32>() <= 0.0 {
            chances.fill(1.0);
        }
        let total: f32 = chances.iter().sum();
        for (r, c) in regimes.iter_mut().zip(chances) {
            r.chance = c / total;
        }

        #[allow(clippy::cast_precision_loss)]
        let land_m2 = squares as f64 * raster.cell_m() * raster.cell_m();
        let mut kinds: Vec<BookKind> = Vec::new();
        let mut rows = Vec::new();
        for (id, k) in &records.patches {
            let Some(preset) = self.preset(&k.preset) else {
                warnings.push(format!("patch kind {id}: unknown preset {}", k.preset));
                continue;
            };
            if kinds.iter().any(|o| o.preset == preset) {
                warnings.push(format!("patch kind {id}: another kind carries {} already", k.preset));
                continue;
            }
            let under = k.under.as_ref().and_then(|u| {
                let p = self.preset(u);
                if p.is_none() {
                    warnings.push(format!("patch kind {id}: unknown preset {u}"));
                }
                p
            });
            let factors: Vec<f64> = regimes.iter().map(|r| f64::from(r.factors[preset.0 as usize])).collect();
            let mean_factor: f64 = regimes.iter().zip(&factors).map(|(r, f)| f64::from(r.chance) * f).sum();
            let most = factors.iter().copied().fold(0.0, f64::max);
            let share = means[preset.0 as usize];
            let rate = if mean_factor > 0.0 { rate_for(k, share, land_m2) * most / mean_factor * RATE_HEADROOM } else { 0.0 };
            let every_hours = if rate > 0.0 { 1.0 / rate } else { f64::INFINITY };
            let accept = factors.iter().map(|f| if most > 0.0 { f / most / RATE_HEADROOM } else { 0.0 }).collect();
            let t = &self.p(preset).record.transition;
            let mut windows: Windows = [None; CHANNELS];
            for (ch, window) in [(CLOUDS, t.clouds), (SKY, t.sky), (WIND, t.wind), (FOG, t.fog), (PRECIP, t.precipitation), (CUES, t.cues)] {
                windows[ch] = k.brings(ch).then_some(window);
            }
            kinds.push(BookKind { windows, key: hash::key(id.as_str()), record: k.clone(), preset, under, every_hours, accept, mean_chance: share });
            rows.push(BookClimate::new(id.clone(), Climate { weights: vec![(k.preset.clone(), 1.0)], ..Climate::default() }, vec![(preset, 1.0)]));
        }

        let mut order: Vec<usize> = (0..self.presets.len()).collect();
        order.sort_by(|&a, &b| {
            let (a, b) = (&self.presets[a], &self.presets[b]);
            a.record.clouds.coverage.total_cmp(&b.record.clouds.coverage).then_with(|| a.id.cmp(&b.id))
        });
        let mut rank = vec![0; order.len()];
        for (r, p) in order.into_iter().enumerate() {
            rank[p] = ix(r);
        }

        let clock = Clock::new(hash::key(id.as_str()), main.change_interval_hours);
        for c in &mut self.climates {
            c.follow(clock);
        }
        let first_row = ix(self.climates.len());
        self.climates.extend(rows);
        for w in warnings {
            if !self.warnings.contains(&w) {
                self.warnings.push(w);
            }
        }
        self.moving = Some(Arc::new(Moving { main: main.clone(), clock, regimes, kinds, first_row, rank, land, raster: raster.clone() }));
    }

    pub fn is_moving(&self) -> bool {
        self.moving.is_some()
    }

    /// The patch kinds as climates that always have their preset: rows of the weather map's table,
    /// blended over the climates' (`patch::over`). Empty while nothing moves.
    pub fn patch_rows(&self) -> impl ExactSizeIterator<Item = ClimateIx> + use<> {
        let (first, n) = self.moving.as_ref().map_or((0, 0), |m| (m.first_row, ix(m.kinds.len())));
        (first..first + n).map(ClimateIx)
    }

    fn patch_kind(&self, row: ClimateIx) -> Option<&BookKind> {
        let m = self.moving.as_deref()?;
        m.kinds.get(row.0.checked_sub(m.first_row)? as usize)
    }

    /// The preset of a patch kind's row (`None`: a climate).
    pub fn patch_preset(&self, row: ClimateIx) -> Option<PresetIx> {
        self.patch_kind(row).map(|k| k.preset)
    }

    /// When a patch row's weight counts in each blend channel: its preset's own lead and lag, so that
    /// its clouds reach farther than its rain (`None`: a climate).
    pub(crate) fn patch_windows(&self, row: ClimateIx) -> Option<&Windows> {
        self.patch_kind(row).map(|k| &k.windows)
    }

    /// The regimes and how often each comes (they add up to 1).
    pub fn regimes(&self) -> Vec<(RecordId, f32)> {
        self.moving.iter().flat_map(|m| m.regimes.iter().map(|r| (r.id.clone(), r.chance))).collect()
    }

    /// Patches per game day of a patch row's kind, over a long time.
    pub fn patches_per_day(&self, row: ClimateIx) -> f64 {
        let (Some(m), Some(k)) = (self.moving.as_deref(), self.patch_kind(row)) else { return 0.0 };
        let accept: f64 = m.regimes.iter().zip(&k.accept).map(|(r, a)| f64::from(r.chance) * a).sum();
        24.0 * accept / k.every_hours
    }
}

fn ix(i: usize) -> u32 {
    u32::try_from(i).expect("fewer than 2^32 weather records")
}

/// `preset`'s share of `weights`.
fn chance(weights: &[(PresetIx, f32)], preset: PresetIx) -> f64 {
    let total: f32 = weights.iter().map(|e| e.1).sum();
    let own: f32 = weights.iter().filter(|e| e.0 == preset).map(|e| e.1).sum();
    if total > 0.0 { f64::from(own / total) } else { 0.0 }
}

/// Patches per game hour that cover `land_m2` for `share` of the time. Patches fall where they
/// like, so a place is free of them with chance `exp(-rate x area x life)`.
fn rate_for(k: &PatchKind, share: f64, land_m2: f64) -> f64 {
    let [a, b] = k.radius_m.map(f64::from);
    let area = std::f64::consts::PI * (a * a + a * b + b * b) / 3.0;
    let life = f64::midpoint(f64::from(k.life_hours[0]), f64::from(k.life_hours[1])) * (1.0 - f64::from(k.fade.clamp(0.0, 0.5)));
    let covers = area * life;
    if covers <= 0.0 { 0.0 } else { -(1.0 - share.clamp(0.0, MOST_SHARE)).ln() * land_m2 / covers * f64::from(k.amount.max(0.0)) }
}

impl Moving {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn regime(&self, state: &WeatherState, slot: i64) -> usize {
        let u = hash::unit(hash::hash(state.seed, self.clock.key, salt::REGIME, slot as u64)) as f32;
        pick((0..self.regimes.len()).map(|i| (PresetIx(ix(i)), self.regimes[i].chance)), u).map_or(0, |i| i.0 as usize)
    }

    /// What `climate` draws for the world's slot `k`, which starts at `t`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn climate_draw(&self, book: &WeatherBook, state: &WeatherState, climate: ClimateIx, k: i64, t: f64) -> Option<PresetIx> {
        let regime = &self.regimes[self.regime(state, k)];
        let own = state.weights_at(book, climate, t);
        let mut drawn = Weights::new();
        for &(p, w) in &own {
            let to = match self.kinds.iter().find(|kind| kind.preset == p) {
                Some(kind) => kind.under,
                None => Some(p),
            };
            let (Some(to), w) = (to, w * regime.factors[p.0 as usize]) else { continue };
            if w <= 0.0 {
                continue;
            }
            match drawn.iter_mut().find(|e| e.0 == to) {
                Some(e) => e.1 += w,
                None => drawn.push((to, w)),
            }
        }
        if drawn.is_empty() {
            // Nothing the regime allows, or only weather that travels: the climate's own.
            drawn = own;
        }
        drawn.sort_by_key(|e| self.rank[e.0.0 as usize]);
        let key = book.c(climate).key;
        let alone = hash::unit(hash::hash(state.seed, key, salt::OWN_DRAW, k as u64)) < f64::from(self.main.own_draw);
        let key = if alone { key } else { self.clock.key };
        pick(drawn.into_iter(), hash::unit(hash::hash(state.seed, key, salt::PICK, k as u64)) as f32)
    }

    /// Where the main wind blows to at `t`, radians from +X toward +Z.
    fn drift(&self, state: &WeatherState, t: f64) -> f32 {
        let n = hash::value_noise(state.seed, self.clock.key, salt::DRIFT, t, f64::from(self.main.drift_hours.max(0.1)));
        (self.main.drift_deg + self.main.drift_jitter_deg * (2.0 * n - 1.0)).to_radians()
    }

    /// Candidate `n` of kind `i`, if it happens.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, clippy::many_single_char_names)]
    fn event(&self, book: &WeatherBook, state: &WeatherState, i: usize, n: i64) -> Option<PatchEvent> {
        let kind = &self.kinds[i];
        let k = &kind.record;
        let h = hash::hash(state.seed, kind.key, salt::PATCH, n as u64);
        let u = |j: u64| hash::unit(hash::mix(h ^ j));
        let mid = (n as f64 + u(1)) * kind.every_hours;
        let life = lerp(k.life_hours, u(2)).max(0.01);
        let birth = mid - 0.5 * life;
        // Scripted chances count for patches born after the change, so none that is under way moves.
        let pull: SmallVec<[f64; 16]> = self.land.iter().map(|(c, s)| chance(&state.weights_at(book, *c, birth), kind.preset) * s.len() as f64).collect();
        let total: f64 = pull.iter().sum();
        let squares: usize = self.land.iter().map(|(_, s)| s.len()).sum();
        let scripted = if kind.mean_chance > 0.0 { total / (kind.mean_chance * squares as f64) } else { 0.0 };
        let regime = self.regime(state, state.slot_in(&self.clock, mid));
        if total <= 0.0 || u(3) >= kind.accept[regime] * scripted {
            return None;
        }
        // The climate it is meant for, by that climate's own chance, and a place there.
        let mut x = u(4) * total;
        let at = pull.iter().position(|w| {
            x -= w;
            x < 0.0
        });
        let (climate, land) = &self.land[at.unwrap_or_else(|| pull.iter().rposition(|w| *w > 0.0).unwrap_or(0))];
        let square = land[((u(5) * land.len() as f64) as usize).min(land.len() - 1)];
        let target = self.raster.square_min(square) + DVec2::new(u(6), u(7)) * self.raster.cell_m();
        let angle = f64::from(self.drift(state, mid) + k.spread_deg.to_radians() * (2.0 * u(8) - 1.0) as f32);
        let radius = lerp(k.radius_m, u(9)).max(1.0);
        Some(PatchEvent {
            row: ClimateIx(self.first_row + ix(i)),
            index: n,
            target_climate: *climate,
            target,
            mid,
            life,
            fade: f64::from(k.fade.clamp(0.0, 0.5)),
            velocity: DVec2::new(angle.cos(), angle.sin()) * lerp(k.speed_m_per_hour, u(10)),
            radius,
            edge: radius * f64::from(k.edge.max(0.01)),
            ragged: radius * f64::from(k.ragged.max(0.0)),
            strength: lerp(k.strength, u(11)).clamp(0.0, 1.0),
            seed: hash::mix(h ^ 0xC) as u32,
        })
    }
}

impl WeatherState {
    /// The main weather at `t` and when it began (`None`: nothing moves).
    pub fn regime(&self, book: &WeatherBook, t: f64) -> Option<(RecordId, f64)> {
        let m = book.moving.as_deref()?;
        let k = self.slot_in(&m.clock, t);
        Some((m.regimes[m.regime(self, k)].id.clone(), self.start_in(&m.clock, k)))
    }

    /// Where the main wind blows to at `t`, radians from +X toward +Z.
    pub fn drift(&self, book: &WeatherBook, t: f64) -> Option<f32> {
        book.moving.as_deref().map(|m| m.drift(self, t))
    }

    /// Every patch that lives at some moment of `[from, to]`.
    #[allow(clippy::cast_possible_truncation)]
    pub fn patches_between(&self, book: &WeatherBook, from: f64, to: f64) -> Vec<PatchEvent> {
        let mut out = Vec::new();
        let Some(m) = book.moving.as_deref() else { return out };
        for (i, kind) in m.kinds.iter().enumerate().filter(|(_, k)| k.every_hours.is_finite()) {
            let half = 0.5 * f64::from(kind.record.life_hours[0].max(kind.record.life_hours[1])).max(0.01);
            let first = ((from - half) / kind.every_hours).floor() as i64 - 1;
            let last = ((to + half) / kind.every_hours).floor() as i64;
            out.extend((first..=last).filter_map(|n| m.event(book, self, i, n)).filter(|e| e.birth() < to.max(from) + 1e-9 && e.death() > from));
        }
        out
    }

    /// The patches over the world at `t`.
    pub fn patches(&self, book: &WeatherBook, t: f64) -> Vec<LivePatch> {
        self.patches_between(book, t, t).iter().map(|e| e.at(t)).filter(|p| p.weight > 0.0).collect()
    }
}
