//! `TravelBook`: every network indexed once at load (travel.md "Indices").

use std::collections::HashMap;

use sf_ids::GameInstant;
use sf_records::{RecordDb, RecordId};

use crate::model::{OperatorSlot, PathRef, Pose, Stop, StopKey, TravelCost, TravelNetwork, TravelRoute};
use crate::params::TravelParams;
use crate::rules::{GateCtx, PriceCtx, Refusal, RouteGate, TimeCtx, TravelRules, BuyerView, distances_m, estimate_length_m, route_game_ms};

/// A route as seen from one stop: `reverse` when the stop is the route's `to` (an undirected route used backwards).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RouteRef {
    pub net: usize,
    pub route: usize,
    pub reverse: bool,
}

/// Something the data got wrong; the rest of the network still loads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BuildIssue {
    /// A stop key already used (the first wins).
    DuplicateStop(StopKey),
    /// A route naming a stop that is not in its own network (dropped).
    RouteUnknownStop { network: RecordId, from: StopKey, to: StopKey },
}

/// What a quote is asked in.
pub struct QuoteCtx<'a> {
    pub now: GameInstant,
    /// The clock's saved `time_scale`.
    pub time_scale: f32,
    /// Followers that would travel with the buyer.
    pub followers: u32,
    pub params: &'a TravelParams,
    pub rules: &'a TravelRules,
    pub gate: &'a dyn RouteGate,
    pub buyer: &'a dyn BuyerView,
}

/// One offered destination.
#[derive(Clone, Debug, PartialEq)]
pub struct Quote {
    pub from: StopKey,
    pub to: StopKey,
    pub network: RecordId,
    pub route: RouteRef,
    pub cost: TravelCost,
    pub length_m: f32,
    pub refusal: Option<Refusal>,
}

pub struct TravelBook {
    networks: Vec<(RecordId, TravelNetwork)>,
    stops: HashMap<StopKey, (usize, usize)>,
    outgoing: HashMap<StopKey, Vec<RouteRef>>,
    /// Operator slots as loaded, what a save is the difference to.
    baseline: HashMap<StopKey, OperatorSlot>,
    /// Stops that have an operator slot (what the replacement tick walks).
    operator_stops: Vec<StopKey>,
}

impl TravelBook {
    /// Builds the indices from networks (record id and value).
    pub fn build(networks: impl IntoIterator<Item = (RecordId, TravelNetwork)>) -> (Self, Vec<BuildIssue>) {
        let mut issues = Vec::new();
        let networks: Vec<_> = networks.into_iter().collect();
        let mut stops = HashMap::new();
        let mut baseline = HashMap::new();
        for (ni, (_, net)) in networks.iter().enumerate() {
            for (si, stop) in net.stops.iter().enumerate() {
                if stops.contains_key(&stop.key) {
                    issues.push(BuildIssue::DuplicateStop(stop.key.clone()));
                    continue;
                }
                stops.insert(stop.key.clone(), (ni, si));
                if let Some(slot) = &stop.operator {
                    baseline.insert(stop.key.clone(), slot.clone());
                }
            }
        }
        let mut outgoing: HashMap<StopKey, Vec<RouteRef>> = HashMap::new();
        for (ni, (id, net)) in networks.iter().enumerate() {
            let own = |k: &StopKey| stops.get(k).is_some_and(|&(n, _)| n == ni);
            for (ri, r) in net.routes.iter().enumerate() {
                if !own(&r.from) || !own(&r.to) {
                    issues.push(BuildIssue::RouteUnknownStop { network: id.clone(), from: r.from.clone(), to: r.to.clone() });
                    continue;
                }
                let (net_i, route_i) = (ni, ri);
                outgoing.entry(r.from.clone()).or_default().push(RouteRef { net: net_i, route: route_i, reverse: false });
                if !r.directed {
                    outgoing.entry(r.to.clone()).or_default().push(RouteRef { net: net_i, route: route_i, reverse: true });
                }
            }
        }
        let mut seen = std::collections::HashSet::new();
        let operator_stops = networks
            .iter()
            .flat_map(|(_, n)| &n.stops)
            .filter(|s| s.operator.is_some() && seen.insert(s.key.clone()))
            .map(|s| s.key.clone())
            .collect();
        (Self { networks, stops, outgoing, baseline, operator_stops }, issues)
    }

    /// Every `sf.travel.network` record of `db`, in first-definition order.
    pub fn from_records(db: &RecordDb) -> (Self, Vec<BuildIssue>) {
        Self::build(db.iter::<TravelNetwork>().map(|(id, n)| (id.clone(), n.clone())))
    }

    pub fn networks(&self) -> impl Iterator<Item = (&RecordId, &TravelNetwork)> {
        self.networks.iter().map(|(id, n)| (id, n))
    }

    pub fn stop(&self, key: &StopKey) -> Option<&Stop> {
        let &(n, s) = self.stops.get(key)?;
        Some(&self.networks[n].1.stops[s])
    }

    pub fn network_of(&self, key: &StopKey) -> Option<&RecordId> {
        self.stops.get(key).map(|&(n, _)| &self.networks[n].0)
    }

    pub fn outgoing(&self, key: &StopKey) -> &[RouteRef] {
        self.outgoing.get(key).map_or(&[], Vec::as_slice)
    }

    pub fn route(&self, r: RouteRef) -> &TravelRoute {
        &self.networks[r.net].1.routes[r.route]
    }

    /// The route from `from` to `to`, if one leaves `from` for `to`.
    pub fn find_route(&self, from: &StopKey, to: &StopKey) -> Option<RouteRef> {
        self.outgoing(from).iter().copied().find(|&r| &self.far_end(r, from) == to)
    }

    fn far_end(&self, r: RouteRef, from: &StopKey) -> StopKey {
        let route = self.route(r);
        if r.reverse || &route.to == from { route.from.clone() } else { route.to.clone() }
    }

    /// The pose travellers land at: the route's own (forward only), else the destination stop's.
    pub fn landing(&self, r: RouteRef) -> Option<&Pose> {
        let route = self.route(r);
        if !r.reverse && let Some(p) = &route.arrive {
            return Some(p);
        }
        let to = if r.reverse { &route.from } else { &route.to };
        self.stop(to).map(|s| &s.arrive)
    }

    /// Sets an operator's state (the host, a replacement, a script); false when the stop has no slot.
    pub fn set_operator(&mut self, key: &StopKey, f: impl FnOnce(&mut OperatorSlot)) -> bool {
        let Some(&(n, s)) = self.stops.get(key) else { return false };
        match &mut self.networks[n].1.stops[s].operator {
            Some(slot) => {
                f(slot);
                true
            }
            None => false,
        }
    }

    /// Takes the slots as they now stand as the load-time state a save is the difference to (the host
    /// calls it once after binding the live operators to their stops).
    pub fn mark_loaded(&mut self) {
        self.baseline = self
            .networks
            .iter()
            .flat_map(|(_, n)| &n.stops)
            .filter_map(|s| s.operator.as_ref().map(|o| (s.key.clone(), o.clone())))
            .collect();
    }

    pub(crate) fn operator_stops(&self) -> &[StopKey] {
        &self.operator_stops
    }

    pub(crate) fn baseline(&self, key: &StopKey) -> Option<&OperatorSlot> {
        self.baseline.get(key)
    }

    /// The offered destinations from `from`: every outgoing route, priced and timed; a refused row says why.
    pub fn destinations(&self, from: &StopKey, ctx: &QuoteCtx<'_>) -> Vec<Quote> {
        self.outgoing(from).iter().filter_map(|&r| self.quote_route(from, r, ctx)).collect()
    }

    /// One route from `from`, quoted as `destinations` does.
    pub fn quote_route(&self, from: &StopKey, r: RouteRef, ctx: &QuoteCtx<'_>) -> Option<Quote> {
        let origin = self.stop(from)?;
        let route = self.route(r);
        let to_key = self.far_end(r, from);
        let dest = self.stop(&to_key)?;
        let network = &self.networks[r.net].0;

        let origin_at = origin.board.as_ref().unwrap_or(&origin.arrive.at);
        // Distances run to where this route lands (its own pose, else the stop's), as the fare and hours of an
        // adapter key on the pose the traveller reaches.
        let land = self.landing(r).map_or(&dest.arrive.at, |p| &p.at);
        let span = distances_m(origin_at, land);
        let (d3, d2) = span.unwrap_or((0.0, 0.0));
        let length_m = match &route.path {
            PathRef::Estimate { length_m } => *length_m,
            // TV2 bakes it; until then the scaffold estimate stands in.
            PathRef::Baked(_) => estimate_length_m(origin_at, land, ctx.params.detour_ratio).unwrap_or(0.0),
        };
        let speed = route.speed_mps.filter(|s| *s > 0.0).unwrap_or(ctx.params.speed_mps);
        let by_route = route_game_ms(length_m, speed, ctx.time_scale);

        let mut refusal = None;
        let mut cost = TravelCost::default();
        let price = ctx.rules.price(&route.price_rule);
        let time = match &route.time_rule {
            None => Some(None),
            Some(id) => ctx.rules.time(id).map(Some),
        };
        match (price, time) {
            (Some(price), Some(time)) => {
                cost.gold = price(&PriceCtx {
                    route,
                    length_m,
                    dist3d_m: d3,
                    dist2d_m: d2,
                    followers: ctx.followers,
                    buyer: ctx.buyer,
                });
                cost.game_ms = time.map_or(by_route, |t| {
                    t(&TimeCtx {
                        now: ctx.now,
                        route,
                        length_m,
                        speed_mps: speed,
                        time_scale: ctx.time_scale,
                        dist3d_m: d3,
                        dist2d_m: d2,
                        route_game_ms: by_route,
                        buyer: ctx.buyer,
                    })
                });
            }
            (None, _) => refusal = Some(Refusal::UnknownRule(route.price_rule.clone())),
            (_, None) => refusal = Some(Refusal::UnknownRule(route.time_rule.clone().unwrap_or_else(|| RecordId::new("")))),
        }
        if refusal.is_none() {
            refusal = ctx.gate.check(&GateCtx {
                network: Some(network),
                from: Some(origin),
                to: Some(dest),
                route: Some(route),
                cost: &cost,
            });
        }
        Some(Quote { from: from.clone(), to: to_key, network: network.clone(), route: r, cost, length_m, refusal })
    }
}

