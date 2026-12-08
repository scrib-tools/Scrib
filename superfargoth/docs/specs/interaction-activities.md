# Interaction: activities (chains of object uses as data)

> One system runs a chain of uses (sit, scoot in, take the tankard, drink, put it back, leave) from a record. Owner go
> 2026-12-07 ("can we SCALE this"). Parents: [interaction.md](interaction.md) (slots, claims, "Workstation"),
> [interaction-object-use.md](interaction-object-use.md) (uses, grips, "The clip leads"), [ai-slots.md](ai-slots.md).
> Findings that led here: `docs/research/action-scale-2026-12-07.md`.

## Goal

A new action (a baker, a smith, a drinker) is a record, clips and grips: **no Rust**. Two proofs, in this order:

1. **Seated drinker:** pull the chair out, sit, scoot in to the table, take the tankard seated, drink, put it back, scoot
   out, stand, push the chair in. In the real game, on any chair at any table.
2. **Baker** at a counter: knead, roll, the dough becomes bread. If it needs Rust of its own, the system is not done.

Not here: choosing which activity an NPC does (schedules, `ai-freetime.md`), the player's own chains (the records and the
runner name no NPC; only the host below does), the crafting menu of IN42.

## Reuse check

- **Bevy 0.20:** nothing for this. **Crates:** none found in the earlier surveys (`docs/research/interaction-in3-beds-lean.md`, "bevy smart object").
- **Ours, reused:** uses, grips and marks (`sf.interact.use`); slots, claims and **hand claims** (`claims.rs` `hand_claim`, built,
  no host calls it); `DirectiveKind::Custom(RecordId)` ("a content record that names the behaviour"); the lead-in and its
  undo (`lead_in.rs`); the errand's walk and take (`errand.rs`).
- **Generalised, then deleted:** the tankard round in Rust (the lab's old step machine, gone with ACT2), already a pure step
  function over what the driver sees: the runner is that function over a record.

## Industry comparison (read 2026-12-07)

Public material is thin: nothing found on seated prop use or a chair moved with its sitter. Those parts are our own design.

| Question | Source | Ours | Verdict |
|---|---|---|---|
| Who says how to get there | KCD2: behaviour trees name the wanted NPC state, a planner finds the actions from the current state to it; designers describe "the wanted results instead of a way to get to them" [KCD2] | a step names what it wants (`take` the cup, be `in` the seat); the host derives walk, align, pull-out | **same idea**, derived by rules, no planner: our steps have one way each |
| Nesting | UE StateTree: every state from root to leaf is active, so a parent's tasks run while children do; `Next` chains a sequence; failure climbs the tree [ST] | `in` a slot is a parent step: the seat holds while its steps run; failure unwinds to it | **match** |
| Ending early | UE: aborting the task that started an interaction does not stop the interaction or free the slot [UE-C] | the runner owns the use, the prop and the claims; every end goes through one unwind | **avoids that failure** |
| Slot life cycle | UE Smart Objects: claim, use, release; the agent must release on abort; a destroyed object notifies its users [SO] | the same (`interaction.md` "Claims") | **match** |
| Clips inside a spot | Cyberpunk workspots: sequences of clips, each naming the idle it belongs to [WS] | a use in a slot joins the slot's own loop pose at both ends ("Poses") | **match** |

[KCD2]: https://gdcvault.com/play/1035576/Game-AI-Summit-Combining-GOAP (abstract only).
[ST]: https://dev.epicgames.com/documentation/en-us/unreal-engine/overview-of-state-tree-in-unreal-engine
[UE-C]: https://forums.unrealengine.com/t/how-to-cancel-ongoing-interaction-with-a-smart-object/1786478
[SO]: https://dev.epicgames.com/documentation/unreal-engine/smart-objects-in-unreal-engine---overview
[WS]: https://wiki.redmodding.org/cyberpunk-2077-modding/modding-guides/animations/animations/abusing-workspots

## Model (`sf.interact.activity`, hot-reloaded like the uses)

```ron
// Illustrative.
define(kind: "sf.interact.activity", id: "table.drink", value: (
  roles: {
    "seat":  slot(all: ["seat"]),
    "drink": prop(any: ["tankard", "cup"], near: "seat", within_m: 1.2),
  },
  steps: [
    in(role: "seat", steps: [
      use(role: "seat", name: "scoot_in"),
      take(role: "drink"),
      repeat(times: (1, 3), steps: [wait(s: (1.0, 4.0)), use(role: "drink", name: "drink")]),
      put_back(role: "drink"),
    ]),
  ],
))
```

- **Roles** are what the activity needs, found when it starts (the slot is claimed on `in`): a slot by tags, a resting prop by class near a slot
  role. A role nobody fills: the activity does not start (the caller picks another). No record, placement or NPC is named.
- **`use` names the use, not its id:** `drink` on a tankard is `tankard.drink`, on a cup `cup.drink` (the class's own). One activity serves
  every class that has the uses.
- **Steps:** `in` (be in a slot while its steps run), `take`, `put_back` (where it belongs: "Home poses"), `use`, `wait`,
  `repeat`. Later, with the baker: `place` (a spot near a role), `become` (a prop turns into another record at a mark), `pick` (one of several, weighted).
- **Undo is a stack, not a script.** A use with `on_leave` pushes that use when it ran. Leaving an `in` runs the undos pushed inside it,
  newest first, then the exit, then the undo of the way in. Scoot-out, stand, push-in follow without being written.

### Bases without furniture, bases without a clip

**As built (LF-2 C2a parts 2 and 3, 2026-12-08; not seen in the game).** A base is an `sf.interact.clip_family` record with a `base`.

```ron
// On its own feet, no furniture slot: no parts needed, the body's own standing is the loop.
define(kind: "sf.interact.clip_family", id: "stand", value: (base: (at: spot))),
define(kind: "sf.interact.activity", id: "t.toast", value: (
  bases: ["stand"],
  spot: (before: "mug", off_m: 0.7),            // no off_m: where the mug's pick-up reaches it from; no spot: where the body is
  roles: {"mug": prop(any: ["tankard"], within_m: 5.0)},   // no near: around the actor
  ...)),
// A kind of slot nobody has a clip for yet: 1.6 s in, 1.6 s out.
define(kind: "sf.interact.clip_family", id: "roost", value: (base: (at: slot, blend_s: 1.6, parts: (loop: [(clip: "{slot}")])))),
```

- **At a spot.** The walker walks there (the side it comes from first, then round the thing, on the navmesh), faces the thing and is in;
  nothing is claimed. An activity rides on its slot role's base when its `bases` name it, else on the first of them that stands at a
  spot, so a slot role may only say where the table is (`tavern.drink_standing`). Hand uses there are the standing ones (their
  clips, their align) while their stand pose is within `interact.use.stand_max_m` of the spot; further off the thing is reached from
  where the body stands, as in a slot, or the move fails with the numbers.
- **No loop clip for this body.** With `perform.stand_ins` on, an activity may use a slot whose family has a base record: the body goes
  onto the slot's frame over `blend_s` (left out: `ai.slots.pose_blend_s`; also the time of any missing enter or exit clip), stands
  there on its own feet, its riders run, it leaves over the same time; the label says `stand-in base <base>`. A slot it has the clips
  for is picked first. Off: the slot is not offered, and the activity's reason for not starting names the clip family and the
  switch. `UseNear` directives and the player's Use verb never take such a slot.
- **Open.** A base on the move holds where the body is. Nothing puts a body shoved off its spot back.

### Clips at a spot

**As built (2026-12-08; not seen in the game).** An activity that stands can play clips the body has, at a thing of the world or a few
steps off:

```ron
define(kind: "sf.interact.activity", id: "t.peer", value: (
  bases: ["stand"],
  roles: {"well": landmark(is: "well", within_m: 12.0)},   // an object by its `sf.interact.landmark` record; never claimed
  spot: (before: "well", off_m: 1.2),                      // or (away_m: (2.0, 8.0)): somewhere that far off, facing back
  moves: [(play: "t.look_down", weight: 2.0), (play: "t.hum", channels: [mouth]), (rest: (2.0, 6.0))]))
```

- **`play`** is a clip played once over a base at a spot: the pose, both hands and `channels` (left out: the gaze) are the clip's for as
  long. Of several, one is drawn by weight, never the same twice in a row; one this body has is enough for the activity to be
  playable. Over any other base it fails. `length_s`: how long a stand-in of it lasts.
- **A base's own loop** (`parts.loop`) plays while the body stands at its spot, the `play`s in its place; its `enter` and `exit` do not.
- **One path with the everyday gestures** (`mw_walkers_bevy/src/standing.rs`): the graph's full-body slot, the person's pace, the gestures'
  blend, the feet kept. A greeting ends the clip, then the body turns back. While a hand holds a light up no clip plays, the body stands.
- **`landmark`**: the nearest lit one (today only lights are landmarks), around the actor or in the area of a `Do`. Several people have
  the same one, `interact.activity.apart_m` between them, each with a clear line to it (no hearth through a wall).
- **`away_m`** takes a free place within the area of the `Do` that the body walks straight to over the navmesh (from outside the area:
  that one does from its middle); none free: where the body is. A walk whose path ends short of its place fails at once.

### The performer: one owner of the body

**As built 2026-12-07 (row L1 of [animated life](../../../docs/research/ai-animated-life-2026-12-07.md), ACT3 widened).** A body has five
channels: `pose` (root and legs), `hand_l`, `hand_r`, `mouth`, `gaze`. Whatever moves an NPC asks its one performer
(`sf_interaction::performer`; component `WalkerBody`, `mw_walkers_bevy/src/performer.rs`). An ask has:

- **needs**: the channels it moves. The highest part that needs a channel has it.
- **keeps**: what no other part, above or below, may borrow meanwhile, whether or not it moves it itself. A hand on a cup keeps the
  pose still under it. A borrower keeps nothing.
- **a strength**: how it takes them from what runs below.

| Strength | Who asks so | What runs below does |
|---|---|---|
| Borrow | a greeting (mouth and gaze; the pose to stop and turn) | gets nothing that is kept; a walk with a goal of its own (`GoTo`, the lamp round, an activity's approach) stops and starts again after, the rest goes on |
| Displace | a directive's walk, an activity, a slot use, an errand, the hands | unwinds by its own way out (its directive tells it) |
| Abort | a perception reaction, a fight's approach | leaves at once: urgent exit, no undo, the held prop's `on_interrupt` |

The parts in order, lowest first: everyday gesture, off-hand light, errand, hands, slot use, lamp walk, directive's walk, activity, greeting, reaction. A part never
names another: it reads how a channel is taken from it (`taken`: by a part above that gets it, and from a borrower also by any part that
keeps it), whether a channel can be borrowed (`lends`), whether what runs below still needs one and has to unwind (`below`: never a
borrower, which just gives it back). The wander has no part: it runs while nobody has the pose. So has the head's tracking of people and
glances: it runs unless the hands have the gaze.

On the tick the hosts run in a fixed order (`HostSystems`): activity, slot use, lamp round, errand, the everyday gestures
("Mannerisms"), then the wander. An activity whose actor is still in a slot or has its hands at work holds the pose and waits,
at most `interact.activity.step_timeout_s`; then it does not start and its directive is cancelled.

| Part | Needs | Keeps |
|---|---|---|
| everyday gesture | its record's channels, the pose and both hands always (the clip plays on the whole body) | - |
| off-hand light that shows (a torch) | - | `hand_l`; an errand is taken all the same, with the other hand |
| slot use | pose, from the walk to the slot on | pose, once the slot has the body (lead-in to exit) |
| hands: a use | its hand or hands; gaze | the same hands, the pose; the gaze too when the prop is in the hand (the clip looks at it) |
| hands: a put-down's clip after its `release` | its hand or hands | the same hands, the pose |
| hands: a plain carry | - | the hand |
| errand | hands; pose while it walks or works | hands |
| activity | pose, hands | hands |
| greeting | mouth, gaze while in progress; pose while it holds still | - |
| reaction | pose, hands, mouth | - |

**Where the code differs from the design.** Every reaction aborts, also a curious look (as before this row). A use's hands come from its
record (`hands`), not from the clip's moved chains, and no use claims `mouth` yet: nothing drives lips against a clip today.
The stay is still inside the activity (L2).

### Mannerisms (everyday gestures)

**As built 2026-12-08 (row L1 part B). Not seen in the game.** What somebody who stands about does with itself: shiver, yawn, warm the
hands. Not an activity (no roles, steps or undo): one clip, the lowest part, a `Borrow`. Rules and choice are Bevy-free
(`sf_interaction::mannerism`), the numbers `interact.mannerism.*` (`sf_interaction_bevy::mannerism`, all Guess), the host
`mw_walkers_bevy::mannerism`.

```ron
// Illustrative.
define(kind: "sf.interact.mannerism", id: "shiver.rain", value: (
  clip: "life.shiver", channels: [pose, hand_l, hand_r, gaze], weight: 10.0,
  when: (sky: open, weather: ["mw_precip/rain"]),
))
define(kind: "sf.interact.landmark", id: "light_pitfire00", value: (is: "fire"))
```

- **`when`** (all must hold): `sky` (any, indoors, outdoors, open = no roof), `hours` (over midnight too), `weather` (a precipitation
  kind or weather tag falls), `dry`, `near` (a landmark within a distance), `after_work_s`, `glance_m` (somebody noticed at this
  distance). No need (hunger, tiredness) is simulated: a yawn is the hour's.
- **A landmark** says what an object is, one row per record id, so a mod adds a fire without editing a list. Today only lights are
  looked up, and only lit ones count.
- **Two moments** are answered soon (`moment_share`, `moment_delay_s`) and only by rows made for them: work done (a seat, errand, lamp
  round or activity of at least `work_s` ended) and the player noticed (not again for `glance_again_s`, nor after a greeting).
- **Who is noticed** is the head tracking's own test (`head_track::notices`: perceived, alive, not magically hidden); on top, nobody greets
  somebody they are at odds with.
- **Nobody plays another's film:** the liking for each row and the playing speed come from the actor's stable key; the pauses and the order
  from the key and the game time its body came in, so a reload at another hour is another film; no clip twice in a row; none that somebody near began within `apart_s`.
- **Start and end.** Only standing on the ground, with every channel free and lent. At a fire or for somebody, the body turns there
  first, or gives up after `turn_s`. A channel taken cuts the clip with a blend; a clip another host began in the same montage slot is left alone.
- **A missing clip** makes the row impossible for that body; it makes another gesture. Every row needs `pose`: none plays over a seat.
- **Modern and Classic:** `mw.rules.ai.mannerisms` (on). On, a body with at least one of the clips no longer plays Morrowind's Idle2-9; the
  roll still says how long it stands between walks, not counting the gestures it makes meanwhile (the wander and its timer pause). Off, or on a body with none (creatures, no generated clips), the rolls play.
  The greeting's own Idle2 is unchanged.
- **A kept hand** (a torch that shows, something carried): no gesture, one under way is cut, and the Idle2-9 rolls play, which lie below the
  torch's arm layer. Once the hand is free, a pause and then gestures again. So no NPC has neither.
- **Who:** every body with a wander, also one that keeps a post (2026-12-08; before, those had none). Test scene: `level-street-life`, check IN-LIFE.
- **Cost:** one look per body every `check_s`; the facts and one ray up only when a gesture is due; nothing beyond `seen_m` of a viewer.
- **Left out:** `life.drunk_sway`, `kneel_inspect` (activities play them, "Clips at a spot"), `point`, `beckon` (nothing gives them a reason), `talk.*`, `flinch`, `startle` (L4, L7). There is
  no clip of a plain nod: a near glance is answered with `life.bow`.

### Ending

| End | What happens |
|---|---|
| Steps done, or `until` / a schedule edge | the running use ends at its `release` or clip end, then the undo stack, then the claims; an `in` or a `take` the body still walks to is dropped |
| Pre-empted (a fight, damage) | the held prop follows its use's `on_interrupt`; the slot is left at once (`urgent`); no undo (a chair stays out, its home is remembered: "Home poses"). A fight, a death or a knockdown that takes the body from its host ends it in that tick; what is still held after `on_interrupt` is dropped |
| A role is lost (the cup taken, the chair broken) | what was done with it is forgotten, the rest unwinds as a normal end |
| A step takes longer than `interact.activity.step_timeout_s` | without progress: logged with the step, then as pre-empted (the host is stuck, so nothing it would undo is trusted) |

Every row ends with no claim, no held prop and no channel of the body. That is the runner's one invariant, tested for an end at every step
(`mw_walkers_bevy/src/activity_tests.rs`).

### Home poses

**As built 2026-12-08** (`sf_interaction_bevy/src/home.rs`; the "returns to where it stood before" part of ACT4, pulled forward). Not seen in
the game. A chair or a prop has a home: where it belongs, whatever an interrupted use left behind.

- **Where it is kept.** The `home` state blob of its placement in the world overlay: saved, loaded and reset with the placement. The
  authored placement is not enough: the overlay replaces it once a thing moved, a spawned item has none, and what the player placed
  belongs elsewhere. A thing nobody moved has no blob.
- **Who may change it: the path decides.**

| What moved it | Its home |
|---|---|
| A use's slide (a chair pulled out or pushed in, the player's too), a walker's take, a drop, a fight, a shove | stays; the first slide or take stores it |
| The player's hand (any carrier without `KeepsHome`): carried, dropped, thrown | where it then comes to lie still |
| A walker's errand that sets it on the spot it was sent to | that spot (not where it gave up) |
| A piece carried off (`LoosenFurniture`) | where it comes to rest |

- **A prop's first home** is where its body went into the world when its cell loaded, so one knocked off a table nobody took it from
  still belongs on the table. Limit: knocked off, never taken by anyone, and its cell unloaded: then the floor is its home (until its reset).
- **Moved before homes were kept** (an older save): a piece of furniture the overlay moved, not turned and without a blob, gets its authored
  placement as home when it is activated (`home::adopt`); a turned one was carried off and gets none. Limit: not one moved to another index page.
- **A chair that is out** is not pulled again; one left half-way is pulled only the rest (`StartUse::travel`). The sitter's `on_leave` slides it
  home, at most the record's distance: a chair twice as far out takes two sitters.
- **Near** (`within_m`) is measured from the slot's home to the prop's home; the prop itself must lie within
  `interact.activity.find_m` of the actor.
- **`put_back` brings the prop home.** When another prop stands there, no surface is under it, there is no way there or no arm reaches it, it is put down
  where it was taken, by the same put-down; its home stays, so the next one to use it tries again. Limit: a prop taken off the floor is
  still set down there without a reach (no crouch yet, BG-247).

## Seated uses

- **Poses.** In a slot, the slot's loop is the base pose. A hand use plays on the **upper-body** layer over it and starts and ends on
  that loop's pose; a use that moves the legs (the scoot) is full-body and does the same. A use names its variant by base pose: the clip family
  plus the slot's family (`use.pick_up.cup` in `seat.chair` looks for `use.pick_up.cup.seat.chair` first). No variant: a hand use refuses; it never
  plays the standing clip over a sitter.
- **Reach.** No align while seated: the feet stay. The grip must be in the arm's reach from the seated shoulder plus the trunk's give
  (`use_run::ReachBody`), checked when the role is picked **after** the scoot's end pose, so the chair ends where the cup is in reach.
- **Claims.** The prop is a hand claim of the body slot (`interaction.md` "Claims"): released on put-back, gone with the seat.

### The chair scoot

- A use that moves the piece its user sits on: `prop_motion: slide(...)` with `rides: true`. The sitter's root follows the **live**
  seat frame for the whole move (today `SlotGoal::Hold` pins it to the frame copied on entry), and the exit, the entrance
  and the push-in start from where the chair ended.
- **How far is measured, not authored.** The slide's `distance` is the most it may go. The move ends where the sitter's front is
  `interact.seat.table_gap_m` from the first surface edge ahead of the seat, never past it, and is skipped under
  `interact.seat.scoot_min_m`. A chair facing no table does not scoot.
- **The undo goes back by what the scoot did** (the measured distance, not the data's). The pull-out's push-in: to the chair's home
  ("Home poses", built).
- **As built (LF-2 C2b, 2026-12-08; not seen in the game).** The scoot is the base's: `settle_in` / `settle_out` on the base record
  (`sf.interact.clip_family` `base`, alternatives naming a use of the slot's own object after its class; the seat's are `chair.scoot_in`
  / `chair.scoot_out`), so a base that settles is a record and a class without such a use does not settle. The sitter rides the live seat
  frame (pinned to the frame carried by the piece's move, the frame re-read when it rests); the slot reports the body in only after the
  settle, so the reach is checked from the moved seat. Differs from the design above: no `rides` field (a base's settle always carries
  its sitter), and the distance is not measured from the table edge (`table_gap_m`, `scoot_min_m` not built): the way in goes to the
  chair's home, at most the slide's `distance` (`home::travel`), and is skipped under `Homes::near_m`; the way out goes back by what the
  way in moved. With no clip a stand-in plays it (`perform.stand_ins`), else no settle.

## Check against the code (2026-12-07)

| Needs | Today | Change |
|---|---|---|
| Sitter follows the chair | `slot_use.rs` `SlotGoal::Hold` pins `pose.frame` | a `Lead` may run in `Hold`; pin at the piece's live frame; the frame is re-read when it rests |
| Measured slide | `PropMotion::Slide { axis, distance }`, `track_offset` | **done**: `StartUse::travel`, default the data's; the scoot's measuring is left |
| Seated hand use | `pick_up` / `put_down` are `layer: full`, the seat's own montage slot; `npc_hold` aligns the feet | seated variants on `UPPER`; no align while `has_body()` |
| Hand claims | `Op::HandClaim` built, no host | the activity host asks and releases (ACT5) |
| Directive | **done (ACT2)**, `mw_walkers_bevy/src/activity.rs` | serves `Custom(id)` when the record is an activity; no new saved kind. The directive's end is the normal end; a pre-empted one stays on the stack and starts afresh; a role nobody fills is looked for again for `find_wait_s` (a prop still loading or settling), then the directive is cancelled |
| Roles claimed at the start | the claim table gives a body one slot, when it goes there | **done (ACT2)**: `in` claims the slot; until then roles are reserved among activities only. `Custom` has no place: the slot is sought around the actor, `interact.activity.find_m` (Guess 8 m) |
| `take` and `put_back` in a slot, uses of the slot, undos | no path yet | refused with the reason until ACT4 / ACT5; a prop still held in a slot when the activity ends is dropped, not put back |
| Generic | `slot_use`, `npc_hold`, `held_host`, `lead_in` are in the game crate | the runner and the record are framework (`sf_interaction`); the hosts move with the one-path slice, not here |

## Tunables

`interact.activity.step_timeout_s` (30 s, the lab's), `interact.activity.way_max_s` (Guess 120 s: not in its base by then, it fails), `interact.activity.find_m` (Guess 8 m),
`interact.activity.find_wait_s` (Guess 10 s), `interact.activity.find_every_s` (Guess 0.5 s), `interact.home.near_m` (Guess 0.05 m: this near its home is home), `interact.seat.table_gap_m` (Guess 0.12 m, sitter's front to the edge),
`interact.seat.scoot_min_m` (Guess 0.08 m). Waits and repeat counts are the record's.

## Build rows

**Re-ordered 2026-12-07 (owner go):** the order is L0-L8 of [animated life](../../../docs/research/ai-animated-life-2026-12-07.md) section 8: ACT6 first (L0), ACT3 widened
into the performer (L1), the `repeat` / `wait` model replaced by goals (L2), ACT7 in L3, ACT4 and ACT5 in L6.

| Row | What | Check |
|---|---|---|
| ACT1 | **done 2026-12-07** (`sf_interaction/src/activity.rs`). The record, its validation and the runner (Bevy-free): steps, undo stack, ends | exact: the drinker's order; an end at every step leaves nothing held or claimed |
| ACT2 | **done 2026-12-07** (live: 2 full rounds, `is over: done`; owner: "everything is exactly as before"). Walker host under `Custom`; the standing tankard round and the chair are the record `tavern.drink_and_sit`; the lab's Rust round is deleted | `level-object-use` runs the record; **the real scene is run and its log read before anyone is asked to look** |
| ACT3 | **done 2026-12-07** as the performer ("The performer" above): channels and strengths, the ownership flags and the greeting's and head's special cases gone | `tests_performer.rs`; the greeting, gaze, slot, errand, lamp and activity tests pass unchanged |
| ACT4 | Chair scoot: live frame, measured slide, undo by what was done (home poses **done 2026-12-08**) | headless on the real chair and table; then the live scene |
| ACT5 | Seated take, drink, put back: variants, reach, hand claims, clips (raw takes to the owner before wiring) | live scene; owner check |
| ACT6 | Generator: hands pinned to a prop between keys, loop mode, step key, `sources.ron` rows and marks written by the tool | the trial's three measured faults gone |
| ACT7 | Baker: `become`, `pick`, his records and clips, in the market scene | no Rust of his own; owner check |
