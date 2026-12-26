var fx_cover = 0.0;
{
    // Height and lean of the wall in widths of the foot, jets, how much a thin wall hides (`Coronet`).
    let word = particle.f32x4_3;
    let foot = color.rgb;
    let far = length(foot);
    let wide = fx_coronet_wide(particle.size, far);
    let fine = clamp(0.7 * fx_pixel(far) / wide, 0.008, 0.25);
    let part = clamp(particle.age / particle.lifetime, 0.0, 1.0);
    let tops = word.x * fx_coronet_up(part);
    let lean = word.y;
    // The way of this pixel from the eye, which is the origin here.
    let on_view = (in.position.xy - view.main_pass_viewport.xy) / view.main_pass_viewport.zw;
    let on_near = view.world_from_clip * vec4(on_view.x * 2.0 - 1.0, 1.0 - on_view.y * 2.0, 1.0, 1.0);
    let way_there = normalize(on_near.xyz / on_near.w - view.world_position);
    // In the coronet's own axes (y along it) and widths, from the point of the way nearest its foot: far from it squares would lose its size.
    let along = particle.f32x3_2;
    let side = normalize(cross(along, select(vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0), abs(along.x) > 0.7)));
    let other = cross(side, along);
    let nearest = way_there * dot(way_there, foot) - foot;
    let from_there = vec3(dot(nearest, side), dot(nearest, along), dot(nearest, other)) / wide;
    let way = vec3(dot(way_there, side), dot(way_there, along), dot(way_there, other));
    // Where it meets the cone `radius = 0.5 + lean * y`: the wall before, the wall behind.
    let radius = 0.5 + lean * from_there.y;
    var a = way.x * way.x + way.z * way.z - lean * lean * way.y * way.y;
    a = select(a, 1e-4, abs(a) < 1e-4);
    let b = from_there.x * way.x + from_there.z * way.z - lean * radius * way.y;
    let c = from_there.x * from_there.x + from_there.z * from_there.z - radius * radius;
    let under_root = b * b - a * c;
    var light = 0.0;
    var through = 1.0;
    if (under_root > 0.0) {
        let one = (-b - sqrt(under_root)) / a;
        let two = (-b + sqrt(under_root)) / a;
        for (var i = 0; i < 2; i += 1) {
            let at = from_there + way * select(max(one, two), min(one, two), i == 0);
            let out_there = 0.5 + lean * at.y;
            if (at.y < 0.0 || out_there <= 0.0) { continue; }
            let round = fract(atan2(at.z, at.x) / 6.2831853 + 1.0);
            let water = fx_coronet(round, at.y, tops, out_there, part, word.z, particle.f32x3_1.y, fine);
            // A thin wall mirrors the sky from its edge and is nearly clear from its front.
            let up_wall = vec3(at.x / out_there, -lean, at.z / out_there) / sqrt(1.0 + lean * lean);
            let grazing = pow(1.0 - min(abs(dot(up_wall, way)), 1.0), 3.0);
            let film = water.x * clamp(word.w + 0.6 * grazing, 0.0, 1.0);
            let hides = max(film, 0.9 * water.y);
            light += through * hides * mix(0.7, 1.2, water.y);
            through *= 1.0 - hides;
        }
    }
    // Premultiplied, as `fragment_rich_fog.wgsl` takes it.
    fx_cover = 1.0 - through;
    color = vec4(particle.hdr_color.rgb * light * (particle.f32x2_0.y + particle.f32x2_0.x * view.exposure), color.a);
}
