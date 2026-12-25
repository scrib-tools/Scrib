# `claude/after`: what is in

The common branch of everything after version 1 (`AFTER-V1.md` on `claude/orders`). On top of `claude/ui`, never into it. It compiles after every push; `[skip ci]` always; never force.
A lane that merges its branch adds or changes its line here: in at which hash and what was tested, or out and why. The handoff of each branch stays in its own file beside this one.

| Branch | State |
|---|---|
| `claude/ui` | in at 787caf65b |
| `claude/after-hosts` (`items`) | in at 392222786. `cargo check --workspace --all-targets` clean, censuses green. Tests: ten crates whole at 37e17dc63 (`hosts.md`); not run since the last merge of `claude/ui`: `sf_ui_screens`, `mw_boot_bevy`. CI never ran |
| `water-host` (brings level, menu, swim, sample), `sample-world`, `arrows`, `people-host`, `dev-panel`, `setup`, `crafting` | not in yet |
| `particles` (`touch`) | in, on top of 5c374c4b1. Clippy of the nine crates it meets green; tests: see `particles.md`. All of it off (`mw.particles.gpu`, `mw.particles.stand_ins`, `weather.precip.landing`), on in `level-fire`. CI never ran |
| `trees`, `weather`, cloth of `claude/lane-gaps`, `upscaler`, `haze`, `lamps`, `sea`, `shore`, `splashes`, `switches` | not in yet |
