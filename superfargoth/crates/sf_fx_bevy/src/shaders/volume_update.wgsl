    // The wind bends it, it does not lay it flat: the box shears, it does not turn.
    let tip = length(particle.f32x3_2);
    let farthest = 0.8 * particle.size * s.shown.z;
    if (tip > farthest) {
        particle.f32x3_2 *= farthest / tip;
    }
