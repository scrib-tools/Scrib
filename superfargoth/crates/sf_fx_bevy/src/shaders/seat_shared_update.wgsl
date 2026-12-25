    let seat = min(u32(particle.f32x2_1.x), SEATSu - 1u);
    // Its emitter is gone.
    if (((u32(s.seats.z) >> seat) & 1u) == 0u) {
        is_alive = false;
    }
    let at_seat = fx_seat_at(seat);
    let to = at_seat.xyz;
    let sized = at_seat.w;
    let turn = fx_seat_turn(seat);
