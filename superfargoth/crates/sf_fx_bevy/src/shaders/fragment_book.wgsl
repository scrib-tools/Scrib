var fx_cover = 0.0;
{
    // Columns, rows, frames a second (0: once over its life), the longest way.
    let book = particle.f32x4_3;
    let count = max(book.x * book.y, 1.0);
    // Its own beginning, and which half of the cards is mirrored.
    let own = particle.f32x3_1.y;
    let flip = select(1.0, -1.0, fract(own * 61.0) > 0.5);
    let loops = book.z > 0.0;
    let once = clamp(particle.age / max(particle.lifetime, 1e-3), 0.0, 1.0) * (count - 1.0);
    let now = select(once, own * count + particle.age * book.z, loops);
    let part = fract(now);
    let first = floor(now) - count * floor(floor(now) / count);
    let next = select(min(first + 1.0, count - 1.0), first + 1.0 - count * floor((first + 1.0) / count), loops);
    let away = fx_level(uv, book.xy, PAGES);
    let at = vec2(0.5 + (uv.x - 0.5) * flip, uv.y);
    // Each of the two frames, moved along its own way to the moment between them. The way is right and up, in widths; a frame's place runs
    // down, in heights.
    let tall = (f32(textureDimensions(material_texture_1).y) / (PAGES * book.y)) / (f32(textureDimensions(material_texture_1).x) / book.x);
    let way_0 = (textureSampleLevel(material_texture_1, material_sampler_1, fx_leaf(at, first, book.xy, 0.0, PAGES, away), away).ba * 2.0 - 1.0) * book.w * vec2(1.0, -1.0 / tall);
    let way_1 = (textureSampleLevel(material_texture_1, material_sampler_1, fx_leaf(at, next, book.xy, 0.0, PAGES, away), away).ba * 2.0 - 1.0) * book.w * vec2(1.0, -1.0 / tall);
    let at_0 = at - way_0 * part;
    let at_1 = at + way_1 * (1.0 - part);
    let seen = mix(textureSampleLevel(material_texture_1, material_sampler_1, fx_leaf(at_0, first, book.xy, 0.0, PAGES, away), away), textureSampleLevel(material_texture_1, material_sampler_1, fx_leaf(at_1, next, book.xy, 0.0, PAGES, away), away), part);
    var glows = seen.r;
    var covers = seen.g;
    var hue = mix(color.rgb, particle.f32x3_0 * (particle.f32x2_0.y + particle.f32x2_0.x * view.exposure), smoothstep(0.35, 0.95, glows) * particle.f32x3_1.z);
LIGHTS
    // Premultiplied, as `fragment_rich_fog.wgsl` takes it: the light of the flame, and what the smoke hides.
    let most = max(max(glows, covers), 1e-4);
    fx_cover = particle.f32x3_1.x * covers / most;
    color = vec4(hue * (glows / most), color.a * most);
}
