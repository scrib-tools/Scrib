//! Smaller copies (mip levels) of a sheet of frames, made as its picture arrives, so that a far flame neither shimmers nor costs more to
//! read. A picture's own averages would not do: a frame must not run into its neighbour, and what is empty says "still" and "half lit",
//! which would creep into the flame's edge. So each frame is halved on its own, and only what is seen counts for ways and sides.

use bevy_asset::{AssetEvent, Assets};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_render::render_resource::TextureFormat;
use sf_fx::Flipbook;

use crate::pool::Pool;

/// A frame is not made smaller than this, texels: below it there is nothing left to read.
const LEAST_PX: u32 = 4; // tunables: const (maths: a clamp of half a texel at either side needs some between)

/// How the sheets that were asked for are divided.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Grid {
    pub columns: u32,
    pub rows: u32,
    pub pages: u32,
}

impl Grid {
    pub fn of(book: &Flipbook) -> Self {
        Self { columns: book.columns.max(1), rows: book.rows.max(1), pages: 1 + u32::from(book.lit) }
    }
}

/// Every sheet that arrived, or was saved anew, gets its levels.
pub(crate) fn fill(mut arrived: MessageReader<AssetEvent<Image>>, pool: Res<Pool>, mut images: ResMut<Assets<Image>>) {
    for event in arrived.read() {
        let (AssetEvent::Added { id } | AssetEvent::Modified { id }) = event else { continue };
        let Some(&grid) = pool.sheets.get(id) else { continue };
        // Looked at first: to change it says `Modified`, which comes back here.
        if images.get(*id).is_some_and(|i| i.texture_descriptor.mip_level_count == 1)
            && let Some(made) = images.get(*id).and_then(|i| levels(i, grid))
            && let Some(mut image) = images.get_mut(*id)
        {
            image.texture_descriptor.mip_level_count = made.0;
            image.data = Some(made.1);
        }
    }
}

/// How many levels, and all of them one after the other. `None`: it has no room for a second, or is no picture of four bytes.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a mean of bytes
pub(crate) fn levels(image: &Image, grid: Grid) -> Option<(u32, Vec<u8>)> {
    let d = &image.texture_descriptor;
    let (mut wide, mut high) = (d.size.width, d.size.height);
    let (across, down) = (grid.columns, grid.rows * grid.pages);
    let whole = image.data.as_ref()?;
    if d.format != TextureFormat::Rgba8Unorm || !wide.is_multiple_of(across) || !high.is_multiple_of(down) || whole.len() != (wide * high * 4) as usize {
        return None;
    }
    let (mut data, mut last, mut count) = (whole.clone(), whole.clone(), 1);
    let halves = |side: u32| side.is_multiple_of(2) && side / 2 >= LEAST_PX;
    while halves(wide / across) && halves(high / down) {
        let page = high / grid.pages;
        let texel = |x: u32, y: u32| -> [f32; 4] { std::array::from_fn(|c| f32::from(last[((y * wide + x) * 4) as usize + c])) };
        let mut next = Vec::with_capacity(last.len() / 4);
        for y in 0..high / 2 {
            for x in 0..wide / 2 {
                let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| (2 * x + i, 2 * y + j));
                // How much of it is seen: the first page says so for both.
                let seen = four.map(|(x, y)| {
                    let [light, cover, ..] = texel(x, y % page);
                    light.max(cover) + 0.01
                });
                let all: f32 = seen.iter().sum();
                for c in 0..4 {
                    let plain = 2 * y < page && c < 2;
                    let mean: f32 = four.iter().zip(seen).map(|(&(x, y), seen)| texel(x, y)[c] * if plain { 0.25 } else { seen / all }).sum();
                    next.push(mean.round() as u8);
                }
            }
        }
        (wide, high, count) = (wide / 2, high / 2, count + 1);
        data.extend_from_slice(&next);
        last = next;
    }
    (count > 1).then_some((count, data))
}

#[cfg(test)]
mod tests {
    use bevy_asset::RenderAssetUsages;
    use bevy_render::render_resource::{Extent3d, TextureDimension};

    use super::*;

    fn picture(width: u32, height: u32, at: impl Fn(u32, u32) -> [u8; 4]) -> Image {
        let data = (0..width * height).flat_map(|i| at(i % width, i / width)).collect();
        Image::new(Extent3d { width, height, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8Unorm, RenderAssetUsages::all())
    }

    /// Two frames side by side, one full and one empty, down to 4 texels: neither takes anything from the other.
    #[test]
    fn frames_stay_apart_on_every_level() {
        let image = picture(32, 16, |x, _| if x < 16 { [200, 100, 255, 0] } else { [0, 0, 128, 128] });
        let (count, data) = levels(&image, Grid { columns: 2, rows: 1, pages: 1 }).unwrap();
        assert_eq!((count, data.len()), (3, (32 * 16 + 16 * 8 + 8 * 4) * 4));
        let least = &data[data.len() - 8 * 4 * 4..];
        for (i, texel) in least.as_chunks::<4>().0.iter().enumerate() {
            assert_eq!(*texel, if i % 8 < 4 { [200, 100, 255, 0] } else { [0, 0, 128, 128] }, "{i}");
        }
    }

    /// At a flame's edge the light is the mean, its way and its sides are the flame's own.
    #[test]
    fn what_is_empty_does_not_slow_the_edge() {
        let image = picture(8, 16, |x, y| match (x % 2 == 0, y < 8) {
            (true, true) => [200, 200, 250, 10],
            (false, true) => [0, 0, 128, 128],
            (true, false) => [240; 4],
            (false, false) => [128; 4],
        });
        let (count, data) = levels(&image, Grid { columns: 1, rows: 1, pages: 2 }).unwrap();
        assert_eq!(count, 2);
        let small = data[8 * 16 * 4..].as_chunks::<4>().0;
        assert_eq!((small[0], small[4 * 4]), ([100, 100, 250, 10], [240; 4]));
    }

    #[test]
    fn a_picture_that_does_not_divide_stays_as_it_is() {
        let grid = Grid { columns: 3, rows: 1, pages: 1 };
        assert_eq!(levels(&picture(32, 16, |_, _| [9; 4]), grid), None);
        assert_eq!(levels(&picture(12, 4, |_, _| [9; 4]), grid), None, "too small to halve");
    }
}
