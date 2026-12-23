//! Query filters (Detour `dtQueryFilter`, UE `FNavigationQueryFilter`): which polygons a query may
//! use and what each area costs.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::{
    AgentClass, AgentClassId, AreaId, AreaTable, BakedLink, MAX_AREAS, NavLinkId, PolyFlags, TraverseKind,
};

/// What one mover can do at a link, meters; what is left out it cannot. Kinds that are no move of a
/// body's own (a walk, a door, a ladder) are not limited here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LinkLimits {
    /// Highest rise it climbs onto.
    pub mantle_m: f32,
    /// Deepest fall it takes.
    pub drop_m: f32,
    /// Longest jump from a link's start to its landing, seen from above: the gap and about a body's
    /// width more.
    pub jump_m: f32,
    /// Whether it vaults: how high the wall is, the link does not say.
    pub vault: bool,
}

impl LinkLimits {
    /// No move at all.
    pub const NONE: Self = Self { mantle_m: 0.0, drop_m: 0.0, jump_m: 0.0, vault: false };

    pub fn allows(&self, link: &BakedLink) -> bool {
        let d = link.b - link.a;
        match link.kind {
            TraverseKind::Mantle => d.y <= self.mantle_m,
            TraverseKind::Drop => -d.y <= self.drop_m,
            TraverseKind::Jump => d.x.hypot(d.z) <= self.jump_m,
            TraverseKind::Vault => self.vault,
            _ => true,
        }
    }

    /// Whether every number is a length.
    pub fn is_valid(&self) -> bool {
        [self.mantle_m, self.drop_m, self.jump_m].iter().all(|m| m.is_finite() && *m >= 0.0)
    }
}

/// What crossing an off-mesh link costs one query, on top of the link's own length: a move takes
/// longer than walking as far, and an actor that failed at a link tries it later.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LinkCosts {
    /// Extra walk meters by [`TraverseKind::code`]. [`f32::INFINITY`]: this mover has no such move.
    by_kind: [f32; TraverseKind::ALL.len()],
    /// Extra walk meters of single links ([`f32::INFINITY`] bars one). Few: the links one actor
    /// failed at lately.
    pub links: Vec<(NavLinkId, f32)>,
    /// What this mover can do at a link; the rest is barred. `None`: whatever the bake found.
    #[serde(default)]
    pub limits: Option<LinkLimits>,
}

impl Default for LinkCosts {
    /// A link costs its length.
    fn default() -> Self {
        Self { by_kind: [0.0; TraverseKind::ALL.len()], links: Vec::new(), limits: None }
    }
}

impl LinkCosts {
    /// `m` extra walk meters for every link of `kind`; [`f32::INFINITY`] bars the kind.
    #[must_use]
    pub fn with_kind(mut self, kind: TraverseKind, m: f32) -> Self {
        self.set_kind(kind, m);
        self
    }

    pub fn set_kind(&mut self, kind: TraverseKind, m: f32) {
        assert!(m >= 0.0, "link cost {m} is negative");
        self.by_kind[usize::from(kind.code())] = m;
    }

    pub fn of_kind(&self, kind: TraverseKind) -> f32 {
        self.by_kind[usize::from(kind.code())]
    }

    /// The extra meters of one link; [`f32::INFINITY`] when this mover cannot cross it.
    pub fn cost(&self, link: &BakedLink) -> f32 {
        if self.limits.is_some_and(|l| !l.allows(link)) {
            return f32::INFINITY;
        }
        let single = self.links.iter().filter(|l| l.0 == link.id).map(|l| l.1);
        self.of_kind(link.kind) + single.sum::<f32>()
    }

    /// Whether every link passes and costs its length.
    pub fn is_free(&self) -> bool {
        self.limits.is_none()
            && self.links.is_empty() && self.by_kind.iter().all(|&m| m == 0.0)
    }
}

/// A polygon passes when its flags share a bit with `include` and none with `exclude` (Detour's
/// rule) and its area's cost is finite. Moving a meter across an area costs its multiplier.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QueryFilter {
    pub include: PolyFlags,
    pub exclude: PolyFlags,
    #[serde(serialize_with = "ser_costs", deserialize_with = "de_costs")]
    area_cost: [f32; MAX_AREAS],
    /// The links of a query that opted in ([`QueryFilter::with_links`]).
    #[serde(default)]
    pub links: LinkCosts,
}

impl Default for QueryFilter {
    /// Every flag included, only off-mesh links excluded, every area costs 1 (Detour's default,
    /// less the links: [`QueryFilter::with_links`]).
    fn default() -> Self {
        Self {
            include: PolyFlags::all(),
            exclude: PolyFlags::LINK,
            area_cost: [1.0; MAX_AREAS],
            links: LinkCosts::default(),
        }
    }
}

impl QueryFilter {
    /// Costs from the adapter's table for `class` (areas it doesn't list cost 1), every flag
    /// included, [`PolyFlags::DISABLED`] excluded.
    pub fn for_class(table: &AreaTable, class: AgentClassId) -> Self {
        let mut f = Self {
            exclude: PolyFlags::DISABLED | PolyFlags::LINK,
            ..Self::default()
        };
        for a in table.iter() {
            f.area_cost[a.id.index()] = a.cost[class.index()];
        }
        f
    }

    /// [`QueryFilter::for_class`], also excluding [`PolyFlags::SWIM`] for a class that can't swim.
    pub fn for_agent(table: &AreaTable, class: &AgentClass) -> Self {
        let mut f = Self::for_class(table, class.id);
        if !class.can_swim {
            f.exclude |= PolyFlags::SWIM;
        }
        f
    }

    /// Lets the query route over off-mesh links: only for a mover that can cross them.
    #[must_use]
    pub fn with_links(mut self) -> Self {
        self.exclude -= PolyFlags::LINK;
        self
    }

    /// Whether the query may route over off-mesh links.
    pub fn uses_links(&self) -> bool {
        !self.exclude.intersects(PolyFlags::LINK)
    }

    #[must_use]
    pub fn including(mut self, flags: PolyFlags) -> Self {
        self.include = flags;
        self
    }

    #[must_use]
    pub fn excluding(mut self, flags: PolyFlags) -> Self {
        self.exclude |= flags;
        self
    }

    pub fn area_cost(&self, area: AreaId) -> f32 {
        self.area_cost
            .get(area.index())
            .copied()
            .unwrap_or(f32::INFINITY)
    }

    /// Sets one area's cost multiplier; `f32::INFINITY` excludes the area (UE `SetExcludedArea`).
    /// Costs below 1 are allowed but make Detour's A* inexact (its heuristic assumes 1).
    pub fn set_area_cost(&mut self, area: AreaId, cost: f32) {
        assert!(
            area.index() < MAX_AREAS,
            "area id {} outside 0..{MAX_AREAS}",
            area.0
        );
        assert!(cost >= 0.0, "area cost {cost} is negative");
        self.area_cost[area.index()] = cost;
    }

    /// Whether a polygon with this area and these flags may be used.
    pub fn passes(&self, area: AreaId, flags: PolyFlags) -> bool {
        flags.intersects(self.include)
            && !flags.intersects(self.exclude)
            && self.area_cost(area).is_finite()
    }

    /// The cheapest finite area cost: the scale of an admissible A* heuristic.
    pub fn min_cost(&self) -> f32 {
        let m = self
            .area_cost
            .iter()
            .copied()
            .filter(|c| c.is_finite())
            .fold(f32::INFINITY, f32::min);
        if m.is_finite() { m } else { 0.0 }
    }
}

fn ser_costs<S: Serializer>(costs: &[f32; MAX_AREAS], s: S) -> Result<S::Ok, S::Error> {
    s.collect_seq(costs)
}

fn de_costs<'de, D: Deserializer<'de>>(d: D) -> Result<[f32; MAX_AREAS], D::Error> {
    let v = Vec::<f32>::deserialize(d)?;
    let n = v.len();
    v.try_into()
        .map_err(|_| serde::de::Error::invalid_length(n, &"64 area costs"))
}
