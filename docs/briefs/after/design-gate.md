# Design gate (row `design-gate`, lane `tools`)

Branch `claude/after-design-gate`. The owner, 2026-12-25: "it's very important we follow this procedure every time and that it's
enforced". Nothing to see in the game.

**What it does**
- `tools/design-census.mjs`: each feature switch (`FeatureSwitch`, and each `def!(bool "x.enabled")`), each `levels/<name>.ron` and each
  crate names its spec. The spec needs "Industry comparison" with three different sources (links, or `path:line` in others' code), "Reuse
  check" with text, "Owner" with an existing `docs/reviews/sheet-*.html` or a quote with its date. `--check` runs in the policy job.
- Where to write it: `// spec: <path>` at the switch or at the top of `lib.rs`; `spec: "<path>"` in the level's entry of `scenes.ron` (new
  field of `SceneDef`). Repair, moved code, tool, test: `spec: none (<reason>)`; every run lists these.
- `node tools/design-census.mjs --spec <path>` says what a spec still lacks: run it before the first line of code.
- `tools/design-baseline.json`: what stood there before and fails. It may only shrink.
- `tools/work_gate.mjs`: a new agent's brief that builds a feature and names no `specs/<name>.md` is refused; `DESIGN-GATE: <reason>`
  passes and is logged in `.sessions/work-gate.log`. It reads plain words ("build a new system"), so a brief can be worded past it; the census
  in CI is the net below.
- `CONTRIBUTING.md`: rule 7 of the first list, two rows of the table; "How we decide" 0 now fits it.

**Cannot see:** whether a source was really opened, whether the quoted words are the owner's, a feature with no switch, level or crate.

**Owing a spec.** These three came into `claude/after` within the hour before the gate, so they stand in its first baseline, taken when it landed, and CI
stays green. Their lanes still owe the spec (`COMMON.md` 12 d); then `--update-baseline` takes them out:
- `env-clouds`: level `env-clouds`, switch `sky.clouds.env.enabled`
- `sun-glare`: level `sun-glare`, switch `sky.sun_glare.enabled`
- `world-reacts`: crate `sf_reactions_bevy` (its spec `magic.md` has no "Owner"), level `world-reacts`, switch `magic.world.enabled`

The other open branches, tried on a merge about 13:00, bring nothing the gate stops. What comes after must name its spec.

**What ran:** `design-census --self-test` (37), `work_gate_test.mjs`, the other censuses, catalog, wiki refs on the last merge; before it `cargo check
-p mw_game_core` and the game's `built_in_registry_parses` (reads `scenes.ron` with the new field). Nothing compiled on the last merge. CI, hakari, deny never ran.
