/// Where on a sheet of `pages` pages of `grid` frames the place `at` of frame `index` lies: never on a neighbour.
fn fx_leaf(at: vec2<f32>, index: f32, grid: vec2<f32>, page: f32, pages: f32) -> vec2<f32> {
    let half = 0.5 * grid * vec2(1.0, pages) / vec2<f32>(textureDimensions(material_texture_1));
    let frame = vec2(index - grid.x * floor(index / grid.x), floor(index / grid.x));
    return ((clamp(at, half, 1.0 - half) + frame) / grid + vec2(0.0, page)) / vec2(1.0, pages);
}
