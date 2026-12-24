# Lamp shadows only where one sees them: state (branch `claude/after-lamps`, lane gaps)

**Claimed, nothing built, no code read yet.** CI never ran.

**The row:** `NEXT.md` "lamps" on `claude/orders`; ROADMAP 1.23 in `bevyrrowind/docs/archive/ROADMAP-to-2026-12-21.md`:93. Slice (b) there is the choice: which lamps get a shadow, by how
much their light shows beside sun and sky at the place it falls, and by how much of the screen it covers. Slice (a) is a measurement for the laptop.

**Read first:** `superfargoth/docs/specs/local-shadows.md` 3.2 (the one rule), 3.4 (queue and budget), 5 (tunables); `docs/ledger/shadows.md` "Standing facts"; in `docs/bugs.md`:
- BG-120: lamps cast shadows at noon, although `shadow.lamp.day_gate` is meant to stop it. Find out why before building anything new.
- BG-74: the owner refused a short reach without shadows on 2026-11-05 (towns got darker). Do not bring it back.
- BG-11: lamps of equal weight can swap shadows, since ties go by query order. BG-4: at night lamp shadows on buildings appear only within about 10 m.

**Not checked:** whether slice (c), still casters kept per lamp, is already built by local shadows v2. Search the code first.

**Proof without a graphics card:** headless tests of the choice over made-up lamps: noon, dusk, night, indoors, ties, a walk past a row of lamps without flicker. No milliseconds claimed.
