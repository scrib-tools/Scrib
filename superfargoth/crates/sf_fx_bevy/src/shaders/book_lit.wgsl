    // Lit from where the light stands, by how much of it gets through the smoke from each side; the rest comes from all round, more from
    // above. 1.6: what gets through on the whole is about 0.6, and the light it is given was reckoned for a cloud that sends it all on.
    let sides = mix(textureSampleLevel(material_texture_1, material_sampler_1, fx_leaf(at_0, first, book.xy, 1.0, PAGES, away), away), textureSampleLevel(material_texture_1, material_sampler_1, fx_leaf(at_1, next, book.xy, 1.0, PAGES, away), away), part);
    let to_right = view.world_from_view[0].xyz;
    let to_top = view.world_from_view[1].xyz;
    let key = particle.f32x3_3;
    let level = vec2(dot(key, to_right), dot(key, to_top));
    let side = vec3((level.x * aside.x + level.y * aside.y) * flip, level.y * aside.x - level.x * aside.y, dot(key, view.world_from_view[2].xyz));
    let way = side * side;
    let through = way.x * select(sides.g, sides.r, side.x > 0.0) + way.y * select(sides.a, sides.b, side.y > 0.0) + way.z * mix(1.0, select(0.2, 0.75, side.z > 0.0), covers);
    let all_round = 0.4 * sides.b + 0.2 * (sides.r + sides.g + sides.a);
    hue = color.rgb * (1.6 * mix(vec3(all_round), vec3(through), vec3(particle.f32_0, particle.f32_1, particle.f32_2)));
    glows = covers;
