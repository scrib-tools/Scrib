/// How far down its smaller copies a sheet is read: by how many texels of it one pixel covers, `grid` = columns, rows.
fn fx_level(at: vec2<f32>, grid: vec2<f32>, pages: f32) -> f32 {
    let texels = vec2<f32>(textureDimensions(material_texture_1)) / (grid * vec2(1.0, pages));
    let across = dpdx(at) * texels;
    let down = dpdy(at) * texels;
    let most = f32(textureNumLevels(material_texture_1)) - 1.0;
    return clamp(0.5 * log2(max(max(dot(across, across), dot(down, down)), 1e-8)), 0.0, most);
}
// Where on a sheet of `pages` pages of `grid` frames the place `at` of frame `index` lies: never on a neighbour, at any `level`.
fn fx_leaf(at: vec2<f32>, index: f32, grid: vec2<f32>, page: f32, pages: f32, level: f32) -> vec2<f32> {
    let half = 0.5 * exp2(ceil(level)) * grid * vec2(1.0, pages) / vec2<f32>(textureDimensions(material_texture_1));
    let frame = vec2(index - grid.x * floor(index / grid.x), floor(index / grid.x));
    return ((clamp(at, half, 1.0 - half) + frame) / grid + vec2(0.0, page)) / vec2(1.0, pages);
}
