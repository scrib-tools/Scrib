    // Shared by many emitters, each on a seat: one after the other, so that all get as many. The first births of this frame are for the
    // new ones: what would live by now had they always burnt.
    let warm = location.update_index < u32(s.seats.w);
    var takes = select(u32(s.seats.x), u32(s.seats.y), warm);
    let turns = select(particle_counter, location.update_index, warm) % max(countOneBits(takes), 1u);
    for (var i = 0u; i < turns; i += 1u) {
        takes &= takes - 1u;
    }
    let seat = min(firstTrailingBit(takes), SEATSu - 1u);
    let at_seat = fx_seat_at(seat);
    let was = at_seat.xyz;
    let to = at_seat.xyz;
    let sized = at_seat.w;
    let turn = fx_seat_turn(seat);
