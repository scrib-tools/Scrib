//! Out of the solids: where a body stands that something moved without collision (a warped mantle or
//! vault) and then let go halfway. Both ends of its way are clear, so a sweep from each towards the
//! body stops at the nearest free place on that side.

use glam::Vec3;
use sf_coords::WorldPos;

use crate::mover::MoverParams;
use crate::probe::GroundProbe;

/// The free feet nearest to `feet` for a body stopped somewhere on its way between `from` and `to`,
/// both places where it can stand: in front of what it was crossing, on top of it or past it. `None`
/// where it is clear already. Never lower than the lower end of the way, and it may be in the air: the
/// mover's fall does the rest.
pub fn clear_of_walls(params: &MoverParams, feet: WorldPos, from: WorldPos, to: WorldPos, probe: &dyn GroundProbe) -> Option<WorldPos> {
    // Heights from the feet; everything is measured from there.
    let (a, b) = (feet.delta_f32(from), feet.delta_f32(to));
    let up = a.y.min(b.y).max(0.0);
    // From the end's own height or this one, whichever is higher: an end stands on its floor.
    let from_end = |end: Vec3| {
        let y = end.y.max(up);
        let start = Vec3::new(end.x, y, end.z);
        let d = Vec3::new(-end.x, 0.0, -end.z);
        let len = d.length();
        let free = params
            .sweep(feet.offset(start), d)
            .and_then(|q| probe.probe_one(q))
            .map_or(len, |h| (h.distance - params.skin).clamp(0.0, len));
        start + d.normalize_or_zero() * free
    };
    let (a, b) = (from_end(a), from_end(b));
    let nearest = if a.length_squared() <= b.length_squared() { a } else { b };
    // tunables: const (under a skin: rounding, not a place)
    (nearest.length() > params.skin.max(1e-3)).then(|| feet.offset(nearest))
}
