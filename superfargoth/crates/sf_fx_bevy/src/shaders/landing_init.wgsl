    // Where falling things land (`Shape::Landing`): 5 the ground, 6 water, 7 an edge, 8 below an edge. The map's rows count from the
    // anchor; `land.x` is the water's height.
    let on = i32(s.shape.w + 0.5);
    let edge = f32(textureDimensions(LANDING_PICTURE).x);
    let down = -normalize(s.land_z.xyz);
    // Points whose heights differ by more are not one surface.
    let step_m = 0.5;
    var landed = false;
    var normal = vec3(0.0, 1.0, 0.0);
    var spot = to;
    var ends = s.born.w;
    // Edges are rare: some tries for each.
    let tries = select(1, 24, on > 6);
    for (var i = 0; i < tries && !landed; i += 1) {
        let round = 6.2831853 * frand();
        let from_there = vec4(to + vec3(cos(round), 0.0, sin(round)) * s.shape.x * frand(), 1.0);
        let on_map = vec2(dot(s.land_x, from_there), dot(s.land_y, from_there));
        let texel = vec2<i32>(floor((on_map * vec2(0.5, -0.5) + 0.5) * edge));
        if (any(texel < vec2(0)) || any(texel >= vec2(i32(edge)))) {
            continue;
        }
        let depth = fx_land_depth(texel);
        let here = fx_unland(s.land_x, s.land_y, s.land_z, vec3(fx_land_clip(texel, edge), depth));
        if (depth <= 0.0 || here.y < s.land.x) {
            // The water is met first, if there is any.
            if (on == 6 && s.land.x > -1e8 && down.y < -1e-3) {
                let above = fx_unland(s.land_x, s.land_y, s.land_z, vec3(on_map, 0.5));
                spot = above + down * ((s.land.x - above.y) / down.y);
                landed = true;
            }
            continue;
        }
        if (on == 5) {
            // The surface through the neighbours; a leaf or a twig has none.
            var along = array<vec3<f32>, 2>();
            var whole = true;
            for (var axis = 0; axis < 2; axis += 1) {
                var nearest = step_m;
                for (var side = -1; side < 2; side += 2) {
                    let beside = texel + vec2(select(side, 0, axis == 1), select(0, side, axis == 1));
                    let d = fx_land_depth(beside);
                    let there = fx_unland(s.land_x, s.land_y, s.land_z, vec3(fx_land_clip(beside, edge), d));
                    if (d > 0.0 && abs(there.y - here.y) < nearest) {
                        nearest = abs(there.y - here.y);
                        along[axis] = (there - here) * f32(side);
                    }
                }
                whole = whole && nearest < step_m;
            }
            if (whole) {
                normal = normalize(cross(along[0], along[1]));
                normal *= select(1.0, -1.0, dot(normal, down) > 0.0);
                spot = here + along[0] * (frand() - 0.5) + along[1] * (frand() - 0.5);
                landed = true;
            }
        } else if (on > 6) {
            let first = i32(frand() * 4.0);
            for (var k = 0; k < 4 && !landed; k += 1) {
                let way_out = (first + k) % 4;
                let beside = array<vec2<i32>, 4>(vec2(1, 0), vec2(0, 1), vec2(-1, 0), vec2(0, -1))[way_out];
                let d = fx_land_depth(texel + beside);
                let there = fx_unland(s.land_x, s.land_y, s.land_z, vec3(fx_land_clip(texel + beside, edge), d));
                let ground = max(select(-1e9, there.y, d > 0.0), s.land.x);
                if (ground < -1e8 || here.y - ground < step_m) {
                    continue;
                }
                // One texel's step out, and along the edge, in the world.
                let out_there = fx_unland(s.land_x, s.land_y, s.land_z, vec3(fx_land_clip(texel + beside, edge), depth)) - here;
                let aside = fx_unland(s.land_x, s.land_y, s.land_z, vec3(fx_land_clip(texel + beside.yx, edge), depth)) - here;
                spot = here + out_there * 0.6 + aside * (frand() - 0.5);
                landed = true;
                if (on == 7) {
                    normal = vec3(0.0, -1.0, 0.0);
                    ends = spot.y - ground;
                } else {
                    spot.y = ground;
                }
            }
        }
    }
    particle.position = spot;
    let leaves = mix(s.born.x, s.born.y, frand());
    particle.velocity = fx_about(normal, s.shape.y, frand(), frand()) * leaves;
    let falls_at = 9.81 * s.shown.w;
    if (on == 7 && falls_at > 1e-3) {
        // Until it meets the ground.
        let meets = max(-particle.velocity.y, 0.0);
        particle.lifetime = clamp((sqrt(meets * meets + 2.0 * falls_at * max(ends, 0.0)) - meets) / falls_at, 1e-3, s.born.w);
    }
    if (!landed) {
        // Nothing there: it dies before it is seen.
        particle.lifetime = 1e-3;
        particle.age = 1.0;
    }
