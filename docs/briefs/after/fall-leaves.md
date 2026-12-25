# Handoff: fall-leaves (lane solid, 2026-12-25)

Row `fall-leaves` of `NEXT.md`, branch `claude/after-fall-leaves`, from `claude/after`. **Researched, spec and page written, no code yet**: nothing to try, nothing compiled.

- Spec: `superfargoth/docs/specs/fall-leaves.md` (sources, what `sf_fx` lacks, record, crate, slices).
- Page: `docs/reviews/sheet-fall-leaves-2026-12-25.html`. Two questions: how many leaves (A, B or C), and does the season count. Recommended: B, yes.

**Next:** slices 1 and 2 are what every option needs, so they need no answer. Slice 1 touches `sf_fx/src/def.rs`, `request.rs`, `sf_fx_bevy/src/effects.rs`, `pool.rs` and `shaders/`: look first what lane `touch`
changed there (`claude/after-particles`).
- `Run::numbers` and `Numbers` (`effects.rs`) carry what the shader gets; a new word follows `lean` / `upright_*.wgsl`: a `Variant` flag, attributes of its own, so that files without it keep their shader.
- `around` in `pool.rs` makes the box of an instance: it must know a crown's size and the ground.
- Rest on the ground goes into the update shader after the drag: under the plane, place on it, speed 0, the life cut to the seconds it lies.

**Sources blocked in this session:** `blog.playstation.com`, `gamedeveloper.com`, `80.lv`, `www.gamesradar.com`, `www.scitepress.org`, `sciopen.com`. If the environment allows them, read Sucker Punch's blog on the wind of Ghost of Tsushima before the numbers are set.

**ROADMAP line:** falling leaves `[~]`, designed, page awaiting the owner.
