//! What a world holds, sampled at the same point of every round of a long test (hundreds of doors, loads, fights): after
//! a warm-up each count is back at its level, or [`Levels::grown`] names what grew.
//!
//! - **Entities** by archetype, so a leak reads as the list of its components. Bevy 0.20 stores resources as entities:
//!   those are left out. A component's name comes from the type registry (Bevy's own names need its `debug` feature, a
//!   second Bevy to compile); one that is not reflected shows as a number unless the test names it ([`Levels::name`]).
//! - **Held things** by the name the test gives them: assets of a type, bodies, sounds, a queue in a resource
//!   ([`Levels::hold`]).
//!
//! A count may swing from round to round (a load that is still running, a random pick). It *grew* when its lowest value
//! in the last quarter of the rounds is over its highest in the second quarter (the first quarter is the warm-up). One
//! thing left behind every few rounds is found that way, a swing is not.

use std::any::TypeId;
use std::collections::BTreeMap;
use std::fmt::Write as _;

use bevy_ecs::component::ComponentId;
use bevy_ecs::prelude::*;
use bevy_ecs::reflect::AppTypeRegistry;
use bevy_ecs::resource::IsResource;

use crate::short_type_name;

/// Fewest samples a verdict needs: four quarters of two.
const MIN_SAMPLES: usize = 8; // tunables: const (arithmetic of the verdict: four quarters)

type Count = Box<dyn FnMut(&mut World) -> usize>;
type Sample = BTreeMap<String, usize>;

/// The counts of one world over the rounds of a test (module docs).
#[derive(Default)]
pub struct Levels {
    held: Vec<(String, Count)>,
    names: BTreeMap<TypeId, String>,
    totals: Vec<Sample>,
    archetypes: Vec<Sample>,
    components: Vec<Sample>,
}

impl Levels {
    /// Also counts `name` at every sample.
    #[must_use]
    pub fn hold(mut self, name: impl Into<String>, count: impl FnMut(&mut World) -> usize + 'static) -> Self {
        self.held.push((name.into(), Box::new(count)));
        self
    }

    /// The name of a component type that is not reflected.
    #[must_use]
    pub fn name<C: Component>(mut self) -> Self {
        self.names.insert(TypeId::of::<C>(), short_type_name(std::any::type_name::<C>()).to_owned());
        self
    }

    fn name_of(&self, world: &World, id: ComponentId) -> String {
        let named = world.components().get_info(id).and_then(bevy_ecs::component::ComponentInfo::type_id).and_then(|of| {
            self.names.get(&of).cloned().or_else(|| {
                let types = world.get_resource::<AppTypeRegistry>()?.read();
                Some(types.get(of)?.type_info().type_path_table().short_path().to_owned())
            })
        });
        named.unwrap_or_else(|| format!("unnamed #{}", id.index()))
    }

    /// Counts everything now: call it once a round, always at the same point of it.
    pub fn sample(&mut self, world: &mut World) {
        let mut total: Sample = self.held.iter_mut().map(|(name, count)| (name.clone(), count(world))).collect();
        let (mut archetypes, mut components, mut entities) = (Sample::new(), Sample::new(), 0);
        let is_resource = world.component_id::<IsResource>();
        for archetype in world.archetypes().iter().filter(|a| !a.is_empty()) {
            if is_resource.is_some_and(|c| archetype.contains(c)) {
                continue;
            }
            let n = archetype.len() as usize;
            let mut names: Vec<String> = archetype
                .components()
                .iter()
                .map(|c| self.name_of(world, *c))
                .collect();
            names.sort_unstable();
            names.dedup();
            for name in &names {
                *components.entry(name.clone()).or_default() += n;
            }
            *archetypes.entry(names.join(", ")).or_default() += n;
            entities += n;
        }
        total.insert(ENTITIES.into(), entities);
        self.totals.push(total);
        self.archetypes.push(archetypes);
        self.components.push(components);
    }

    /// What is held more of with every few rounds, one line each; empty when everything came back to its level.
    ///
    /// # Panics
    /// With too few samples for a verdict.
    pub fn grown(&self) -> Vec<String> {
        assert!(self.totals.len() >= MIN_SAMPLES, "{} samples: a verdict needs {MIN_SAMPLES}", self.totals.len());
        let mut lines = growth(&self.totals);
        // More entities: which ones. As many entities, but more of them with a component: which component.
        let entities = lines.iter().any(|l| l.starts_with(ENTITIES));
        let (detail, what) = if entities { (&self.archetypes, "entities with") } else { (&self.components, "component") };
        lines.extend(growth(detail).into_iter().map(|l| format!("{what} {l}")));
        lines
    }

    /// Every total of the first and the last sample, for a test's output.
    pub fn summary(&self) -> String {
        let mut out = format!("{} rounds:", self.totals.len());
        if let (Some(first), Some(last)) = (self.totals.first(), self.totals.last()) {
            for (name, n) in last {
                let _ = write!(out, " {name} {}..{n};", first.get(name).copied().unwrap_or_default());
            }
        }
        out
    }
}

const ENTITIES: &str = "entities";

fn growth(samples: &[Sample]) -> Vec<String> {
    let quarter = samples.len() / 4;
    let (level, end) = (&samples[quarter..2 * quarter], &samples[samples.len() - quarter..]);
    let names: std::collections::BTreeSet<&String> = samples.iter().flat_map(BTreeMap::keys).collect();
    let of = |s: &Sample, name: &String| s.get(name).copied().unwrap_or_default();
    let mut lines = Vec::new();
    for name in names {
        let before = level.iter().map(|s| of(s, name)).max().unwrap_or_default();
        let after = end.iter().map(|s| of(s, name)).min().unwrap_or_default();
        if after > before {
            lines.push(format!("{name}: {before} after the warm-up, {after} at the end"));
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Component)]
    struct Lantern;
    #[derive(Component)]
    struct Lit;
    #[derive(Resource, Default)]
    struct Errands(Vec<u32>);

    fn spawn(w: &mut World, bundle: impl Bundle) {
        w.spawn(bundle);
    }

    fn rounds(n: u32, mut round: impl FnMut(&mut World, u32)) -> Vec<String> {
        let mut world = World::new();
        world.init_resource::<Errands>();
        let mut levels = Levels::default().name::<Lantern>().name::<Lit>().hold("errands", |w| w.resource::<Errands>().0.len());
        for i in 0..n {
            round(&mut world, i);
            levels.sample(&mut world);
        }
        levels.grown()
    }

    #[test]
    fn a_leak_is_named_and_a_swing_is_none() {
        // Things come, and go again; the first rounds set up what stays.
        let clean = rounds(40, |w, i| {
            if i < 5 {
                w.spawn(Lantern);
            }
            let old: Vec<Entity> = w.query_filtered::<Entity, With<Lit>>().iter(w).collect();
            for e in old {
                w.despawn(e);
            }
            for _ in 0..i % 3 {
                spawn(w, (Lantern, Lit));
            }
            w.resource_mut::<Errands>().0 = vec![0; (i % 4) as usize];
        });
        assert_eq!(clean, [""; 0]);

        // One entity left behind every third round.
        let entity = rounds(40, |w, i| if i % 3 == 0 { spawn(w, (Lantern, Lit)) });
        assert_eq!(entity, ["entities: 7 after the warm-up, 11 at the end", "entities with Lantern, Lit: 7 after the warm-up, 11 at the end"]);

        let queue = rounds(40, |w, i| w.resource_mut::<Errands>().0.push(i));
        assert_eq!(queue, ["errands: 20 after the warm-up, 31 at the end"]);

        // As many entities, but one more of them lit every round.
        let mark = rounds(40, |w, i| {
            if i == 0 {
                for _ in 0..40 {
                    spawn(w, Lantern);
                }
            }
            let dark = w.query_filtered::<Entity, Without<Lit>>().iter(w).find(|e| w.entity(*e).contains::<Lantern>());
            w.entity_mut(dark.unwrap()).insert(Lit);
        });
        assert_eq!(mark, ["component Lit: 20 after the warm-up, 31 at the end"]);
    }
}
