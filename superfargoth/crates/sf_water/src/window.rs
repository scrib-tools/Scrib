//! A square window of texels that follows a point over the world (camera-centred GPU grids: the foam field, ripples round the
//! player). Its texels stay where they are in the world: it moves by whole texels, so what a grid holds is moved by reading it
//! back [`Window::shift_from`] texels further. Corners are world texel counts, so the floating origin never touches them.

use glam::DVec2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    /// World texel of the low corner (XZ).
    pub corner: [i64; 2],
    /// Metres.
    pub texel: f64,
    /// Texels along a side.
    pub size: u32,
}

impl Window {
    /// The window of `size` texels of `texel` metres with `p` (world XZ) in its middle.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn around(p: DVec2, texel: f64, size: u32) -> Self {
        let half = i64::from(size / 2);
        let at = (p / texel).floor();
        Self { corner: [at.x as i64 - half, at.y as i64 - half], texel, size }
    }

    /// World XZ of the low corner.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn low(&self) -> DVec2 {
        DVec2::new(self.corner[0] as f64, self.corner[1] as f64) * self.texel
    }

    /// Metres along a side.
    #[must_use]
    pub fn side(&self) -> f64 {
        f64::from(self.size) * self.texel
    }

    /// World XZ of the middle of texel (`x`, `z`).
    #[must_use]
    pub fn centre(&self, x: u32, z: u32) -> DVec2 {
        self.low() + (DVec2::new(f64::from(x), f64::from(z)) + 0.5) * self.texel
    }

    /// Whether the square of half side `reach` round `p` lies inside.
    #[must_use]
    pub fn holds(&self, p: DVec2, reach: f64) -> bool {
        let at = p - self.low();
        at.cmpge(DVec2::splat(reach)).all() && at.cmple(DVec2::splat(self.side() - reach)).all()
    }

    /// Where this window's texel (0, 0) lies in `old`, in texels; `None` if `old` holds nothing for it (another grid, or a jump
    /// past its whole side).
    #[must_use]
    pub fn shift_from(&self, old: &Self) -> Option<[i32; 2]> {
        if self.size != old.size || (self.texel - old.texel).abs() > 1e-9 * self.texel {
            return None;
        }
        let shift = |k: usize| i32::try_from(self.corner[k] - old.corner[k]).ok().filter(|s| s.unsigned_abs() < self.size);
        Some([shift(0)?, shift(1)?])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_moves_by_whole_texels_and_keeps_its_places() {
        let a = Window::around(DVec2::new(1_000_003.1, -7.9), 0.25, 512);
        let b = Window::around(DVec2::new(1_000_005.0, -9.0), 0.25, 512);
        let s = b.shift_from(&a).expect("overlap");
        assert_eq!(s, [8, -4]);
        assert_eq!(b.centre(10, 20), a.centre(18, 16), "the same place");
        assert!(a.holds(DVec2::new(1_000_003.1, -7.9), 63.0) && !a.holds(DVec2::new(1_000_040.0, -7.9), 63.0));
        // A jump, another grid: nothing to keep.
        assert_eq!(Window::around(DVec2::new(0.0, 0.0), 0.25, 512).shift_from(&a), None);
        assert_eq!(Window::around(DVec2::new(1_000_003.1, -7.9), 0.5, 512).shift_from(&a), None);
    }
}
