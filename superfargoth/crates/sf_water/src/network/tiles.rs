//! The network's surface cut into tiles, each with its own box, and its levels for the mirror plane (RF-6 "Tiles and the mirror").

use std::collections::{BTreeMap, HashMap};

use glam::{DVec2, Vec3};

use super::surface::NetworkMesh;
use super::Network;
use crate::body_mesh::BodyAabb;
use crate::mirror::{LevelPoint, WaterLevels};

impl NetworkMesh {
    /// The mesh in squares of `side` metres, each triangle in the one its middle lies in. All tiles keep the mesh's origin, and a
    /// vertex two of them share is the same copy of every number in both: no cracks, no edge in the light.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)] // whole tiles
    pub fn tiles(&self, side: f32) -> Vec<Self> {
        let mut tiles: BTreeMap<[i32; 2], (Self, HashMap<u32, u32>)> = BTreeMap::new();
        for t in self.indices.as_chunks::<3>().0 {
            let at = |axis: usize| t.iter().map(|&v| self.positions[v as usize][axis]).sum::<f32>() / 3.0;
            let (tile, known) = tiles.entry([at(0), at(2)].map(|v| (v / side).floor() as i32)).or_default();
            for &v in t {
                let i = *known.entry(v).or_insert_with(|| {
                    let of = v as usize;
                    tile.positions.push(self.positions[of]);
                    tile.normals.push(self.normals[of]);
                    tile.current.push(self.current[of]);
                    tile.agitation.push(self.agitation[of]);
                    u32::try_from(tile.positions.len() - 1).unwrap_or(u32::MAX)
                });
                tile.indices.push(i);
            }
        }
        let boxed = |mut tile: Self| {
            let (min, max) = tile.positions.iter().map(|p| Vec3::from(*p)).fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
            tile.aabb = BodyAabb { min, max };
            tile
        };
        tiles.into_values().map(|(tile, _)| boxed(tile)).collect()
    }
}

impl Network {
    /// The levels of its wet cells round `origin`, in squares of `square` metres. (The mesh's vertices dive under the bank.)
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn levels(&self, origin: DVec2, square: f32) -> WaterLevels {
        let wet = self.cells().filter(|c| c.water.depth > self.film);
        WaterLevels::gather(
            wet.map(|c| {
                let at = (c.centre - origin).as_vec2();
                LevelPoint { at: Vec3::new(at.x, c.water.level as f32, at.y), area: (c.size * c.size) as f32 }
            }),
            square,
        )
    }
}

#[cfg(test)]
#[path = "tiles_tests.rs"]
mod tests;
