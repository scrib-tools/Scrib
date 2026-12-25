    // The way of its level axis, how far it is tipped about it; its own chance (its time in the swing, its speed), and how far
    // through its life it was when it lay down: not yet.
    particle.f32x2_2 = vec2(6.2831853 * frand(), particle.f32x4_2.w);
    particle.f32x2_3 = vec2(frand(), -1.0);
    particle.axis_z = vec3(0.0, 1.0, 0.0);
