var fx_cover = 0.0;
{
    // Steps, flame heights a second, calm, fat (`Volume`); `core`'s w: how much it hides.
    let word = particle.f32x4_3;
    let wide = particle.size;
    let high = wide * particle.f32x4_1.w;
    // The way of this pixel from the eye, which is the origin here; the flame's foot from it.
    let foot = color.rgb;
    let on_view = (in.position.xy - view.main_pass_viewport.xy) / view.main_pass_viewport.zw;
    let on_near = view.world_from_clip * vec4(on_view.x * 2.0 - 1.0, 1.0 - on_view.y * 2.0, 1.0, 1.0);
    let way = normalize(on_near.xyz / on_near.w - view.world_position);
    // Through the box: from, to, metres. A way along a face divides by a tiny number, not by zero.
    let lean = particle.f32x3_2;
    let half = vec3(0.5 * wide, 0.5 * high, 0.5 * wide) + 0.5 * abs(vec3(lean.x, 0.0, lean.z));
    let middle = foot + vec3(0.0, 0.5 * high, 0.0) + 0.5 * lean;
    let safe = select(way, vec3(1e-6), abs(way) < vec3(1e-6));
    let one_side = (middle - half) / safe;
    let other_side = (middle + half) / safe;
    let ins = min(one_side, other_side);
    let outs = max(one_side, other_side);
    let start = max(max(ins.x, max(ins.y, ins.z)), 0.0);
    var to = min(outs.x, min(outs.y, outs.z));
    // It ends at what is solid. The picture holds near / distance along the view's axis, 0 where there is nothing.
    let seen = textureLoad(material_texture_DEPTH_SLOT, vec2<i32>(on_view * vec2<f32>(textureDimensions(material_texture_DEPTH_SLOT))), 0).r;
    to = min(to, view.clip_from_view[3][2] / max(seen, 1e-7) / max(dot(way, -view.world_from_view[2].xyz), 1e-3));
    var light = vec3(0.0);
    var through = 1.0;
    if (to > start) {
        let steps = clamp(word.x, 4.0, 64.0);
        let pace = (to - start) / steps;
        // Each pixel starts elsewhere within its first step, and elsewhere in each frame: grain that the view's smoothing over time
        // averages, instead of rings.
        let grain = floor(in.position.xy) + 5.588238 * f32(view.frame_count % 64u);
        let first = fract(52.9829189 * fract(dot(grain, vec2(0.06711056, 0.00583715))));
        let edge = particle.hdr_color.rgb;
        let hot = particle.f32x3_0;
        for (var i = 0.0; i < steps; i += 1.0) {
            let at = way * (start + (i + first) * pace) - foot;
            let up = at.y / high;
            // In flame heights; the tip goes with the wind.
            let own = (at - lean * up * up) / high;
            // Never cut by the box's sides.
            let side = max(abs(own.x), abs(own.z)) * high / wide;
            let heat = smoothstep(0.5, 0.42, side) * fx_flame(own, particle.f32x3_1.y, sim_params.time * word.y, word.z, word.w * wide / high);
            if (heat > 0.004) {
                // 13 and 7.15 make a flame's light 1 (`on_screen`) where nothing shines through it at `thick` 0.55.
                let there = heat * pace / wide * 13.0;
                light += through * mix(edge, hot, smoothstep(0.25, 0.9, heat)) * heat * heat * there * 0.55;
                through *= exp(-there * particle.f32x3_1.x);
                if (through < 0.01) { break; }
            }
        }
    }
    // Premultiplied, as `fragment_rich_fog.wgsl` takes it.
    fx_cover = 1.0 - through;
    color = vec4(light * (particle.f32x2_0.y + particle.f32x2_0.x * view.exposure), color.a);
}
