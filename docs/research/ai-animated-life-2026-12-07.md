# AI and animated life: the contract between deciding and performing (2026-12-07)

Design pass, no code. Question (owner): how the chained animations join the AI, what to fix in the AI, how to move
forward; widened the same day: the bar is the aliveness of the densest shipped open worlds, across the whole world
(streets, markets, homes, workplaces, nature; alone, pairs, groups; reactions to each other, the player, weather, time,
events). The inn is one example among several. Simulated needs are **not** approved. Owner summary:
`docs/reviews/ai-animated-life-2026-12-07.html`. Code read at `e8133681` plus the working tree. Sources at the end; every
outside claim was opened in this run, and what could not be opened is listed as dropped.

## 0. The idea in five lines

1. **Three layers, one direction.** An *occasion* says why, where and until (a directive: schedule window, appointment,
   quest, event). A *choice* picks one way to honour it (HTN method records). A *performance* makes it visible (one
   **performer** per actor running activity and scene records). Nothing below the occasion decides what comes next.
2. **Done is a fact about the world**, read off the props (the plate is empty, the dough is worked, the lamp is lit, the
   friend has left), or the occasion's own end. Never a counter, never a clip's length.
3. **Two things at once = their body needs fit.** Activities declare what they need (pose, hands, mouth, gaze, a partner
   in range); the performer runs those that fit together and lets them take turns on a shared part. No clip per
   combination.
4. **An effect needs a mark.** In view, an NPC changes the world only at the mark of a clip it is playing. What a body
   cannot play is not offered to the choice layer. Out of view the same effect lands at the same time, logically.
5. **Aliveness is mostly content and reactions, on a simple decision layer.** So the plan grows the repertoire and the
   pipeline first, and keeps the decision layer small.

## 1. What makes a world read as alive, and where we stand

| Ingredient | Evidence | Comes from | Ours today |
|---|---|---|---|
| **A. Volume and variety of visible activity** | Rockstar states about 600,000 animations for its next game, against 300,000 for RDR2 and 55,000 for GTA V, and a dedicated team for NPC lines [G1][G2]. RDR2 days observed: farm work, building, wood chopping, flask breaks, saloon, harmonica at a fire [RD1] | content and pipeline | **weak.** `sources.ron` declares 117 slots: 57 seat, 22 `life.*` gestures, 12 `use.*`, 6 bed, 3 counter, 3 lean, no work move at all. The 22 gestures are played by one test level only (`bevyrrowind/levels/life-actions.ron:116`); no game system asks for them |
| **B. Right place, right time, fitting act** | routines are authored and place-owned: KCD's smart areas answer a request ("relax" in a city leads to a pub and a drink) [K1]; KCD2 day: breakfast with others, work, shopping, evening [K4]; Cyberpunk communities assign NPCs to spots per time period [C2]; RDR2 days reported as fully scripted [RD1]; AC Origins schedules with tags travelling, sleeping, eating, working [U1] | light decisions over authored data | **frame built, content thin.** Schedules, tiers, slots, claims, storm shelter, lamp rounds exist; `schedules.ron` has three patterns, each "stay near the post, then bed" (`bevyrrowind/crates/mw_mods/data/records/schedules.ron:13-32`) |
| **C. Reactions, to the player and to each other** | RDR2's interaction system "exists for the entire world" [RD2]; next game: NPCs notice eavesdropping, crimes need a witness, people may escalate rather than run [G2]; Watch Dogs 2 built its crowd on reactive characters [U4]. The critique of RDR2 is that people "exist for the player's benefit"; the cure named is "a sense that things happen irrespective of me" [RD3] | reaction rules + NPC-to-NPC scenes | **our best asset toward the player** (awareness bands, concern ladder, temperament, witnesses, barks, discovery: wiki `nav-and-ai.md` "Known limits"). **Missing between NPCs:** line exchanges exist as text (`sf_rpg/src/exchange.rs`, `ChatCue` only in `sf_rpg` and `mw_rpg_bevy/src/dialogue/exchanges.rs`), nothing in the AI emits one and no body acts it; "Alerted NPCs do nothing yet" |
| **D. Continuity and scale** | KCD2: "happening continuously in the entire world, whether you are there to see it or not" [K4], with AI level of detail hidden from scripts [K3]; AC Origins virtual / bulk / real [U1]; AC Unity: 10,000 on screen under a budget of 40 full AIs and 120 high-resolution models [U3] | simulation LOD | **strong.** Tier 0 logical states, unseen promotion, saves (wiki "Tiers"). Gap: a performance does not survive a tier change (section 5) |

**What is stated about GTA VI, and what is not.** Opened: press reports of two interviews (New York Times, IGN) [G1][G2][G3]
and Rockstar's own page [G4]. Stated by Rockstar people, as reported: the animation counts above; a Los Angeles team of
writers, directors and producers for NPCs; "We art-directed each individual one of them"; the RDR2 interaction system
returns, evolved; animations are retargeted on the fly to varied heights and builds; NPCs notice a player standing too
close; a crime is reported only if witnessed or an alarm goes off. **Not stated anywhere I could open:** how their NPCs
decide, whether they have schedules or needs, any architecture. Rockstar's page says nothing about NPC behaviour. Patent
coverage could not be opened and is not used. So "GTA 6 level" is evidenced as *content volume, art direction and
reactions*, not as a smarter planner.

**What a small team with generated clips can reach.** Not the volume: 600,000 against our ~120 authored slots is three to
four orders of magnitude. Reachable: B, C and D at full quality (they are rules and data), and A through combination
instead of count (section 6). The honest target is a town that reads like KCD2's or RDR2's *structure* of life with a few
hundred moves, not Rockstar's density of bespoke moments.

**Cheapest large gains, in order:** (1) play what is already baked (22 gestures) by context; (2) gaze and attention
everywhere (procedural, no clips; already first on the characters order); (3) ten work moves at the posts NPCs already
stand at; (4) NPC-to-NPC chats with the two talk clips and the exchange runner that exist; (5) people already mid-activity
when the player arrives; (6) a reaction wave with the existing flinch and startle clips and barks.

## 2. Simulated needs: what went wrong in Radiant AI, and what replaces them

Sourced facts. Oblivion's NPCs were "given general goals", example "Eat in this location at 2pm", and "left to determine
how to achieve them" [R3]. In testing a quest's skooma merchant was found dead because addicts "were killing the merchant
to get it"; the designer's summary: "the AI is so goddamned smart and determined it screws up our quests", "Designers need
a certain amount of control over the scenarios they create", and the team had "to consciously tone down the types of
behavior they carry out" [R1][R2]. Skyrim's lead designer: "The quirkiness of Radiant AI in Oblivion is what makes it
noticeable"; the smoother version "didn't stand out" [R4]. (A 2023 article repeats wider killing stories without a source
[R5]: not relied on. The claim that hungry low-responsibility NPCs steal food could only be seen in search summaries:
dropped.)

Analysis (ours):

1. **Open means.** A goal with unbounded ways to satisfy it will find crime and killing. The failure is the open search,
   not the wish to eat.
2. **A meter is a reason nobody wrote.** A decaying need creates urgency on its own clock, at any place, for any NPC,
   including the ones quests depend on. In a life sim the player is the caretaker of that failure (Sims "may not
   prioritize them effectively" and can die of neglect [S4]); in an RPG nobody is.
3. **Permanent effects on authored people.** The merchant stays dead.
4. **Legibility.** The player sees neither the meter nor the reason, only the odd result (and, the owner's point, sometimes
   not even an animation). Success is invisible, failure is a meme.

What shipped references do instead: the reason is **authored and belongs to a time and a place** [K1][K4][C2][RD1]; events
bend it (KCD2: after violence or theft nearby they "stay home instead of going for a beer" [K4]); and a planner, where one
exists, is aimed at *how*, under a designer's wanted result [K2]. The AC Odyssey postmortem adds that an always-optimal AI
is wrong for narrative NPCs: "the 'game' the AI is playing is not the same as what the players are playing" [U2].

**Answer.** No hunger, no need meters, in any hidden form that can *create* a goal. Reasons to act are **occasions**, five
authored kinds: routine (schedule windows by role: work, meal, leisure, errand, home, sleep), appointment (one window
shared by a party), event (weather, an incident, a festival), duty and reaction (the concern ladder), quest or script.
What is left of "needs", bounded:

- **Duration comes from the props.** A meal lasts until the plate is empty; state is on the plate.
- **Variety memory** (optional, later): the day an NPC last did an occasion's option, read only as a weight among
  authored options. It never adds an option, never raises anything's urgency, has no failure state.
- The existing rule stands unchanged: no escalation ladder, comfort never feeds offence (`ai.md` "Drives"; roadmap
  decision 5). A failed or missing option means *the NPC does something else it was offered, or nothing*.

## 3. The contract

### 3.1 Layers and records

| Layer | Question | Record | State of the code |
|---|---|---|---|
| Occasion | why, where, until, with whom | directive (`sf_ai/src/directive.rs:50-74`), pushed by `sf.ai.schedule` windows, scripts, quests, events | built, saved, tier-safe. Windows know only `Stay` and `Use` |
| Choice | which way, which fallback, in what order across places | `sf.ai.method` | planner built (`sf_ai/src/htn.rs`); **no method record ships** (only tests name the kind); the game's library is three wander methods built in Rust (`mw_ai/src/methods.rs:297`, `mw_walkers_bevy/src/walkers.rs:1336`) |
| Place | what can be done here, who is here, which scenes to start | **new, light:** offers on an area | none (`AiAmbient` indexes interiors and shelter only) |
| Performance | how, visibly | `sf.interact.use` (one move), `sf.interact.activity` (one actor, a goal), **new** `sf.interact.scene` (several actors, roles) | uses, grips, marks built; activity runner ACT1, walker host ACT2 (owner-checked); scenes none |

**Where the lines are.** A directive is a saved, authored *reason*; an activity is a *way of being visibly busy*. One
reason has several ways (supper: a table, the bar, at home); one way serves several reasons (drinking: leisure, waiting for
someone, a quest's "wait here"). So:

- **Activities are operators, not directives and not compound tasks.** `Perform(activity)` is the one primitive through
  which choice touches the body, beside moving (`MoveTo`, `Traverse`). Its precondition is `can_perform` (3.4), its
  planning effect the facts its goal declares.
- **A directive may name an activity directly when there is one way** (`Custom(id)`, as ACT2 does: a job at a post, a
  lab, a script's "do this"). It names a task when there are several, and method records choose.
- **HTN works between places, the performer inside one, a scene between actors.** HTN gets ordered alternatives with
  preconditions and chains across places (buy bread, carry it home, put it away). It never sequences body motion: a plan is
  dropped on every interruption ("replan from the root", `ai.md` "Interrupt contract"), which is right for errands and
  wrong for a hand half-way to a cup. This matches the shipped split: KCD2's trees name the wanted state and a planner
  finds the actions [K2]; UE's smart objects hold data and the claim, the behaviour runs elsewhere [E1]; for AC Odyssey's
  human NPCs "an action is a movement and an animation" [U2].
- **Disagreement with the spec:** `interaction-activities.md` puts the seat *inside* the activity (`in(role: "seat", ...)`),
  so finishing the drink means standing up. The pose belongs to the occasion (the **stay**); activities ride on it and
  come and go without leaving the chair.

### 3.2 What the AI hands over, what comes back

Declarative, like `reconcile`: each decide tick the brain states what it wants; the performer makes the body match.

```rust
// Illustrative. Bevy-free, in sf_interaction beside the runner (names no AI type).
pub struct Wanted {                 // one per actor, written by whoever serves the directive
    pub source: DirectiveRef,       // claim priority, and who hears the reports
    pub stay: Option<Stay>,         // where and in which pose family: slot tags near a place, or "standing at"
    pub riders: SmallVec<[Rider; 4]>,
    pub leave: Leave,               // Stay | Finish (unwind politely) | Now (urgent exit)
}
pub struct Rider { pub activity: RecordId, pub with: Option<ActorKey>, pub role: Need /* Must | May | Filler */ }

pub enum Report {                   // performer -> brain, messages
    Seeking(RiderRef), Running(RiderRef), Paused(RiderRef, By), Done(RiderRef),
    Failed(RiderRef, Why),          // NoRole(role) | NotPlayable(use) | NoPath | Lost(role) | Timeout(step)
    Unwound,                        // nothing held, no claim, no channel: the one invariant ACT1 already tests
}
```

- **Who owns the goal.** The activity record declares it as a predicate over its roles (closed vocabulary: `used_up(role)`,
  `worked(role)`, `said` for a talk that ran out, `none`). The directive owns the time. The performer *evaluates* (it is
  next to the props) and reports `Done`; only the brain decides what follows (stay and linger, another rider, leave).
- **Finished** = the first of: goal reached, the directive's limit, withdrawn by the brain, `Failed`.
- **State lives in the world.** Portion left and work done are prop state, changed by a use's effect at its mark; stages
  of a chain are directive params (existing rule, `ai.md` "Kept"). So nothing in the runner is saved, and **resume is free**:
  after any interruption the brain re-decides from the directive and the half-eaten plate is still half eaten.
- **A failed rider never unseats.** `Failed` goes to the choice layer, which tries its next method after `ai.slots.repick_s`.

### 3.3 Pause, resume, interrupt (three strengths, mapped onto the existing contract)

| Strength | Raised by (`ai.md` row) | Performer does |
|---|---|---|
| **Borrow** | overlays: glance, bark, greeting; Converse (row 3) when the pose allows | the asked channels (gaze, mouth) are lent; a running move goes on to its next **safe mark** (`release`, or the clip's end) and riders hold in the stay's loop; a prop stays in the hand in its carry pose. Hand back = riders continue |
| **Displace** | a directive above, the window's end, a role lost, the place closing | polite unwind: put back, undo stack, exit, release (ACT1's normal end) |
| **Abort** | Combat, Flee, damage, Pursue (rows 1-2) | urgent exit: `on_interrupt` for the held prop, no undo |

Safe marks come from the use data that exists (`grab`, `release`); a use without them is safe only at its ends.

### 3.4 Knowing it can be done before choosing it

`can_perform(body, activity, around) -> Ok(bindings) | No(Why)`, pure, in the interaction core:

1. **Playable**, static: every use the activity may ask has a clip for this body's graph in the stay's pose family.
   Computed once at load into an **offer table** (body graph x activity). Precedent in the code: the player's pose verbs
   are offered only when the host can play the family (ledger 2026-12-07, slice 3, `SeatClipSets::playable`), and
   `pick_slot` only takes slots whose own family the body loops (`slot_use.rs:15-19`).
2. **Fillable**, per place: roles exist and are free. The claim table answers; a place keeps counts per tag so tier 0 and
   the planner ask without a spatial query. The seat is **claimed at choice time** with a lease the walk renews (UE:
   claim, then move, then use [E1]); ACT2 reserves roles "among activities only" until the body arrives
   (`activity.rs:9-10`), which lets anyone else take the chair meanwhile.
3. **Reachable:** a path (existing).

The load report lists every activity withheld for a missing clip, per body graph: that list is the clip to-do list.

### 3.5 Two things at once

Canonical technique: **constraint-based multitasking** (The Sims 4). Interactions declare constraints (position, posture,
carry and hands, surfaces, line of sight); two are compatible "if the intersection of their constraints is non-empty";
there is "no true concurrent execution", it is cooperative context switching [S1][S2]. Limits named by the same team: what
the hands hold and the posture decide what can be added [S3]. Layering one animation on part of the body while another
plays on the rest is the standard graph technique [E2].

Ours: five **channels**, `pose` (root and legs), `hand_l`, `hand_r`, `mouth`, `gaze`.

- A **use** claims channels for its length. They are *derived from the clip* at bake (which chains it moves; the sanity
  pass already made "a clip leads only the hand it moves", ledger 2026-12-07) plus its marks, not authored a second time.
- The **stay** holds `pose`. A hand use plays on the upper-body layer over the stay's loop (`mw_graphs/src/build.rs:254`
  `UPPER`; spec "Seated uses"). Gaze is procedural look-at; a talk line holds `mouth` and asks `gaze`.
- The performer starts the next move of whichever rider is due and whose channels are free. Eating and talking share
  `mouth`: a bite waits for the line's end, a line waits for the bite's `release`; the listener chews. A drinker with the
  cup in the right hand gestures with the left only: the gesture clip is masked to the free arm at run time.
- Clips needed: per **use x pose family** (standing, seated; the spec's variant rule), never per pair of activities.

The draft notes proposed the same channels and turn-taking; kept. What they lacked: the stay as its own thing, channels
derived from clips, and scenes.

### 3.6 Scenes: several actors

Canonical: KCD's **situations**, "short coordinated behaviors among several NPCs", with explicit references between
participants and a shared synchronisation context; coordination is centralised in the smart entity, which "removes the need
for NPC negotiation"; if one participant aborts, all do [K1].

`sf.interact.scene`: roles with filters (acquaintance, class, free channels, distance), a formation (facing pair, ring
around a point, seller and buyer across a surface), per role an activity or moves, and **sync points** (role B's `receive`
starts at role A's `give` mark). A scene is a rider for each participant, so it borrows and pauses like any other and one
participant leaving ends it for all, each going back to what it was doing. First scenes: chat (standing, seated), greeting
in passing, hand-over, trade across a counter, onlookers around an incident.

**Who starts one: the place.** A place (inn room, market, street stretch, workshop, home, field) carries offers
(activities and scenes by occasion kind and role) and a small **director**: on a budgeted timer and on events it proposes
a scene to present NPCs whose occasion allows it (`May` riders: a smith at work accepts a chat that needs mouth and gaze,
not a walk to watch a fight). NPCs do not negotiate with each other. This is the "smart areas own the activity" line
`ai-freetime.md` already names as canonical.

## 4. "Never un-animated" as a rule the engine enforces

1. **Effect cause.** Every effect an actor can have on the world (toggle, open, transfer, consume, become, lock) is
   applied through one path that takes its cause: `Mark` (a token only the use runner creates when a mark of a playing
   clip fires), `Logical` (tier 0, or beyond the legible range: 4), `Player`, `Script`. An `ActivateCommand` from an actor
   with a body in view and no token is **refused and counted**. Today the command carries no such thing
   (`sf_interaction_bevy/src/activate.rs:158`).
2. **Offer table** (3.4): no clip, no offer. A missing clip removes the *action*, never only its animation.
3. **Fallbacks withhold, they do not teleport.** Each "at once" branch below becomes `Failed(NotPlayable)`.
   `lead_in.rs:160` already does it right: no pull-out clip, the chair stays.
4. **Distance.** Within `ai.perform.legible_m` (Guess 60 m) an effect needs its mark. Beyond it, in view, the actor holds
   its activity's loop pose and effects land at their logical times (a mark nobody can resolve). Out of view: logical.
   Timing is one table: the logical time of an effect is the clip's mark time, so waiting equals watching (the existing
   tier-0 principle).
5. **Coming into view mid-action** (promotion, or a door into a loaded interior): the body is placed **in its stay, in
   the loop pose, props in their logical state**, at a moment nobody sees (the promotion rule already places only unseen:
   `sf_ai/src/promote.rs:162-171`). Today a promoted `Use` only re-claims the slot (`promote.rs:187-190`) and the walker
   host walks and sits again; an activity is aborted on demotion ("pre-empted (out of range)", `activity.rs:715`) and
   starts afresh. Shipped precedent: communities put NPCs on their spots when the sector loads [C2].
6. **Counter and overlay.** `ai.stats` gains `effects without a mark: N` (must read 0 in view); dev labels show it.
7. **Scripts** are their own cause: a content script that changes an NPC stays possible (classic content relies on it)
   and is counted apart, so a pack can be audited.

### NPC effects with no animation today

| # | Where | What happens |
|---|---|---|
| 1 | `mw_walkers_bevy/src/lamp_round.rs:174-183` (`lamp_command`), sent by the system at `:246`; docs `:16-21` | the lamplighter stands at the lamp's foot and it lights or goes out |
| 2 | `mw_walkers_bevy/src/door_pass.rs:342` (docs `:29-32`) | a walker stops, the door swings open; no reach or push |
| 3 | `mw_walkers_bevy/src/npc_hold.rs:667-705` (`give`) | hand-over is "release and grab in one frame" |
| 4 | `npc_hold.rs:855` (pick-up: "else the carry takes it at once"), `:641` (put-down: "else set there at once"), `:894-909` (cannot reach: set or taken "with no reach") | the prop changes hands or place without a move |
| 5 | `mw_walkers_bevy/src/held_host.rs:19` | "No clip: the runtime warns once and attaches at once" |
| 6 | `mw_walkers_bevy/src/activity.rs:15` | `PutBack` with no clip: "set there at once" |
| 7 | `mw_walkers_bevy/src/slot_use.rs:23-24` (`ai.slots.pose_blend_s`, `sf_ai_bevy/src/slots.rs:52`) | no enter clip: a 0.25 s blend into the seat. The owner allowed a procedural sit as a fallback the same day; listed so it is a choice, not an accident |
| 8 | `mw_actors_bevy/src/held.rs:4-7`, `:248-258` | at dusk a torch appears in every NPC's hand |
| 9 | `mw_exterior_bevy/src/shop_locks.rs:69-95` | a shop's doors read locked when its keepers' window ends; nobody locks them |
| 10 | `mw_walkers_bevy/src/logical.rs:680` | tier 0 relights: allowed by rule 4 (out of view) |
| - | `mw_walkers_bevy/src/lead_in.rs:160` | compliant: no clip, the effect is withheld |

Not audited here: script-driven effects (`mw_scripts_bevy`), combat equips, greeting turns.

## 5. The AI system: keep, fix, remove

**Good, must stay.** The directive stack with its policy and saves; tier 0 with unseen promotion; schedule `reconcile`;
slots, claims, tickets; perception, awareness bands, concerns, temperament, witnesses, barks (the backbone of C); uses,
grips, marks as hot-reloaded data; the activity runner's undo stack and single way out; the AI labels.

**Fix, in order of pain.**

1. **No single owner of the body.** `DirectiveDrive` keeps "one ownership flag per executor that may drive the actor"
   (`directive_drive.rs:289-305`: `slot_owns`, `lamp_owns`, `errand_owns`, `activity_owns`, plus `goto`); the wander also
   asks `reaction.owns()` and `greeting.holds()` (`walkers.rs:947-950`); `apply_held_intent` special-cases the slot's and
   the activity's own intents (`walkers.rs:1123-1127`); the activity host reads greeting, reaction, tier, dormancy,
   errands and the slot use by name (`activity.rs:623-659`); the head tracker has its own `use_gaze` (`head_track.rs:231`).
   Each new behaviour adds a flag and edits every host. **The performer replaces all of it:** one component says what
   holds which channel, everyone else reads it. ACT3 (`Occupied`) is this; it is not a cleanup row, it is the foundation.
2. **Parallel hosts become move providers under the performer:** `slot_use` (the stay), `npc_hold` + `held_host` (hand
   uses), `lead_in` (a stay's way in and out), `errand` (an activity: take, carry, place or a give scene), `lamp_round`
   (an activity with one use and a clip; its 418-line host and its tier-0 special case go), `door_pass` (a use with a
   reach), `greeting` (a borrow), `reaction` (displace or abort). Two seat paths remain, player
   (`sf_interaction_bevy/src/seat.rs`) and NPC (`slot_use.rs`; wiki "Still a parallel host"): the performer is where they
   meet, and it belongs in the framework, not the game crate.
3. **The planner has no content.** HTN, MTR replans, partial plans: all tested, serving three wander methods. Give it its
   job (alternatives and chains as method records) at the step that needs it, and add **no planner feature** before ~20
   method records ship. GOAP stays a non-goal.
4. **Arbitration is not one call.** `arbitrate` runs in two systems (`sf_ai_bevy/src/combat.rs:412`,
   `discovery.rs:482`), each with its own arbiter state, and row 5 is served by the walker hosts directly; the spec's
   single pure `decide` does not exist as one place. Check that one actor cannot be ruled twice in a tick, then make it
   one arbitration per decide tick.
5. **A performance does not survive a tier change** (section 4, point 5). `Custom` at tier 0 is `Hold` unless a transition
   is registered (`sf_ai/src/logical.rs:181`): activities need a generic logical transition (progress by time).
6. **Schedules know two acts** (`Stay`, `Use`). They need an occasion kind and a `Do`.
7. **Built and unused:** the 22 `life.*` clips; hand claims (`Op::HandClaim`, no host; spec "Reuse check");
   `WorkstationDef` and IN42's separate "job" kind (parses, nothing runs it: `sf_interaction/src/def.rs:202`; drop the
   kind, an activity is the job); the exchange runner without an emitter or bodies (AI42b); leisure picks
   (`ai-freetime.md` "Not here").
8. **Method, not code:** proofs that hand-drive a host are not the game (post-mortem 2026-12-07). Every row below ends in
   a real-path run of a lab level whose log is read before the owner is asked to look.

**Activity record changes (replaces the spec's "Model" and ACT2b's sketch).** `repeat` and `wait` go. An activity is a
goal, needs, and a weighted set of moves chosen one at a time (so two drinkers never play the same film); `in` goes to the
occasion's stay; `take` / `put_back` / `place` / `become` stay as moves; undo stays a stack.

```ron
// Illustrative.
define(kind: "sf.interact.activity", id: "meal.eat", value: (
  needs: (pose: ["seat.table", "counter.bar"], roles: {"food": prop(any: ["plate", "bowl"], reach: true)}),
  goal: used_up("food"),
  moves: [ (use: "bite", role: "food", weight: 5), (use: "look_around", weight: 1), (rest: (2.0, 6.0), weight: 3) ],
))
define(kind: "sf.interact.scene", id: "chat.pair", value: (
  roles: {"a": actor(), "b": actor(knows: "a", within_m: 2.5)}, formation: facing,
  goal: said, moves: [ (role: "a", use: "talk.explain", then: (role: "b", use: "talk.listen")), /* and the mirror */ ],
))
define(kind: "sf.ai.schedule", id: "town.commoner", value: (windows: [
  (from: "07:00", to: "12:00", kind: Work,    place: Anchor("post"),          act: Do("job")),      // the place offers the job
  (from: "19:00", to: "21:30", kind: Leisure, place: Nearest(tags: ["tavern"]), act: Do("evening_out")), // a task: methods choose
]))
```

## 6. Content pipeline: what must be true

Constraints that stand: no mocap, no paid packs; the generator is for key poses joined by MotionBricks, and locomotion and
combat are outside it. Activity moves are exactly its ground: pose to pose, hands on a prop (trial: 7 clips from 10 key
poses in 9 s, three measured faults, `docs/research/action-scale-2026-12-07.md`).

- **How many.** A first town that reads as busy: about 40 activities, 200 moves, 8 scenes. Families: sit, eat, drink;
  bench work (knead, hammer, saw, chop, stir, scrub, sweep, write, sort); carry and stock; trade (weigh, count, hand over);
  tend (water, feed, rake, pick); rest (lean, stretch, warm hands, smoke); social (talk, argue, laugh, greet, point);
  react (flinch, look, step back, cower, shield the eyes); upkeep (light a lamp, lock a door, open a shutter); outdoors
  (fish, gather, chop wood); devotion; play (dice, music).
- **How fast.** One new move in the game in under 30 minutes, no Rust: key poses, generate, marks written by the tool,
  `sources.ron` row written by the tool, hot re-bake, played in a lab level. ACT6's three fixes (hands pinned to the prop
  between keys, loop mode, step key) are the gate.
- **Variety without a clip per case:** use x pose family; the reach solved by IK to the grip, so one pick-up serves many
  heights (built: stand pose and hand IK, ledger "Reach and place"); mirroring for the other hand; layers (gaze, mouth,
  gesture on the free arm); pace per person and weighted pauses; weighted choice of moves seeded per NPC; retargeting to
  body scale (ours 0.9-1.25 measured; Rockstar retargets on the fly too [G2]); uses named by grip class, so every
  long-handled tool shares a family. About 200 moves then give thousands of distinct-looking moments.
- **A small sample of raw takes goes to the owner before wiring**, per new kind of move or method, never every clip (owner 2026-12-08,
  below); the sample's acceptance rate is the pipeline's real throughput.

## 7. Scale

Frame target: High, 11.1 ms median, 16.7 ms p99 (CONTRIBUTING). Existing caps: High 128 full / 400 reduced, provisional;
128 full measured at 0.75-0.80 ms headless (roadmap AIM). Shipped evidence that full detail is always a small ring: AC
Unity's 40 full AIs under 10,000 visible [U3]; Origins' three states with update periods by distance [U1].

| Ring | Who | Performer | Animation |
|---|---|---|---|
| Near (Guess 25 m; tier Full) | cap as today | everything: IK reach, grips, fingers, layers, scenes | every frame |
| Mid (to `legible_m`; Reduced) | cap as today | same moves, no IK correction, no finger poses, gaze off; effects at marks | throttled by significance: a fixed animation budget is the standard tool [E4] |
| Far (in view beyond it) | the rest in view | the stay's loop only; effects on logical time | loop at low rate |
| Unseen | everyone else | logical progress by time | none |

The performer is **event-driven**: it steps at marks and timers, never per frame for an NPC sitting in a loop. Budget to
prove early (row P): 200 performers in one lab market inside the existing AI share. An anonymous filler crowd beyond named
NPCs (what dense city games add) is a separate lane, not designed here.

## Owner decisions (2026-12-07, after reading the report)

- The order below: **go**, starting with L0. Breadth before depth.
- The chair scoot stays in the plan (clip in L0, wired in L6).
- A missing clip means the NPC does something else: "yes of course" (the procedural sit stays the one fallback).
- Pivots (turns, starts, stops) run beside L1 with their own agent; raw takes to the owner before any wiring.
- Agents: Opus for building, Sonnet for research, no Fable.
- 2026-12-08: the owner will not rate every clip, "especially if we do thousands of them". Proposal, not yet discussed: the owner sees a few
  clips per new kind of move or method; checks throw out broken takes; the rest is seen in the game scenes, where a bad clip is named and dropped.
- Simulated needs stay out (the owner's own doubt; section 2). The smaller decisions of section 10 were offered as "followed unless you object"; no objection.

## 8. Rows, in order (each ends with one thing to see in the real game)

| Row | What | Needs | Seen in the game |
|---|---|---|---|
| **L0** | Raw takes of 10 work moves from the generator, shown before anything is wired (the riskiest assumption, tested first; section 9) | generator as is + ACT6's hands-pinned and loop fixes; no engine code | the takes, in the clip lab |
| **L1** | **[~] Part A, the performer, built 2026-12-08 (`interaction-activities.md` "The performer"); part B: the everyday gestures built 2026-12-08 (same spec, "Mannerisms"), `level-street-life` left.** **Performer v0 + fillers.** The body's one owner (ACT3 widened: channels, the borrow rule); fillers: the 22 baked `life.*` gestures as activity records with context conditions (weather, hour, near a fire, after work, on a glance), replacing the Idle2-9 rolls in Modern; gaze as a channel | code: performer, filler rider; data: ~20 records; clips: none | a street where people shiver in rain, yawn late, warm hands, look at the sky, nod at the player; a drinker still glances at who speaks |
| **L2** | **Goals and prop state** (ACT2b): `until` goal, weighted moves, portion and work on props, stay split from riders; effect cause + counter; lamp lighting becomes an activity with a reach clip (breach 1) | code: runner model, effect path; clip: 1 | two drinkers who differ; take the tankard, see the reaction, give it back, it resumes; the lamplighter raises an arm and the lamp lights |
| **L3** | **Work at the posts**: the accepted L0 moves as activities with goals, `Do(job)` on the `Work` window, offer table with its load report (ACT7's baker is one of them, with `become`) | data mostly; schedule `kind` + `Do` | Balmora by day: ten kinds of work where people stood |
| **P** | **Scale probe**: lab market, 200 performers, rings and animation throttle, one measured run | code: rings; bench under 10 min | fps and ms per preset in the ledger; the market from a rooftop |
| **L4** | **Scenes for two**: chat standing (talk clips + the exchange runner), greeting in passing, hand-over with synced marks (breach 3); the place director proposing them | code: scene runner, director v0; clips: give, receive | walk past two people talking with their hands; a porter hands a sack to a trader |
| **L5** | **Arriving mid-life**: warm start at promotion and interior load, logical progress, generic tier-0 transition | code | open the inn's door at 20:00: people already seated, mid-drink |
| **L6** | **Places and evenings**: place offers, `Leisure` and `Meal` windows, first method records (table, else bar, else home), seated uses (ACT5: raw takes first), eat while talking | first real HTN data; clips: seated take, bite, sip | a town with a day and an evening; a full inn sends people to the bar |
| **L7** | **Reactions that spread**: incident -> flinch near, heads turn farther out, onlookers ring, some leave, barks, later chat about it (concern ladder + scenes) | data mostly; clips: 3-4 reactions | knock a stack of crates over in the market |
| **L8** | Errand chains across places (HTN), appointments, a server bringing food, door and lock moves (breaches 2, 9), torches lit by hand (8) | mixed | a delivery you only walk past |

Rows already written, verdict: **ACT1** keep (model changes in L2). **ACT2** done and owner-checked: keep; it is the
"directive names one activity" path. **ACT2b** do, as L2. **ACT3** first, widened into the performer (L1). **ACT4** chair
scoot: **in the plan** (owner 2026-12-07, against the park proposed here): its clip is made in L0, it is wired with the seated uses in L6. **ACT5** seated take and drink: keep, inside L6. **ACT6**
generator: **move to the front** (L0). **ACT7** baker: keep, as one of L3's ten, not a scene of his own.

## 9. Riskiest assumption

That generated pose-to-pose clips, layered and IK-corrected, are accepted by the owner often enough to supply ~200 moves.
If they are not, no decision layer makes the world alive. Cheapest test: L0, about a day, no engine work: ten raw takes in
the clip lab, yes / maybe / no. Under half usable means clip sources are the first problem (Morrowind's own idles, free
packs), before more AI is built. Second risk: upper-body layering over seated and standing loops with our graph; L1 shows
it in the game (a gesture over a seat loop).

## 10. Decisions that are the owner's

1. No needs at all; occasions and prop state instead (section 2). Recommend yes.
2. Missing clip = the action does not happen (the NPC does something else), except the procedural sit already allowed.
   Recommend yes.
3. Beyond the legible range, effects may land without their mark while the pose is right (section 4.4). Recommend yes.
4. Breadth before depth: gestures, work and chats before the chair scoot and seated polish. Recommend yes.
5. The player in NPC life: may take a reserved seat, a plate, break into a chat; NPCs answer through the concern ladder,
   never silently. Recommend allowed.
6. Classic content scripts may still change NPCs instantly, counted apart. Recommend yes.
7. An anonymous filler crowd, as dense city games have: a new lane. Recommend parking it until named NPCs live well.

## Sources (opened 2026-12-07)

- [R1] GamesBeat, "Dimming the Radiant AI in Oblivion", 2010-12-17 (Pagliarulo quotes): https://gamesbeat.com/dimming-the-radiant-ai-in-oblivion/
- [R2] Bitmob, same piece by Evan Griffin, 2010-12-16: https://bitmob.com/articles/dimming-the-radiant-ai-in-oblivion
- [R3] Wikipedia, "Radiant AI" (citing Gaming Nexus 2005, Game Chronicles): https://en.wikipedia.org/wiki/Radiant_AI ; and https://en.wikipedia.org/wiki/Development_of_The_Elder_Scrolls_IV:_Oblivion
- [R4] FRVR blog, Bruce Nesmith on Radiant AI, 2025-10-16: https://frvr.com/blog/news/elder-scrolls-designer-explains-that-radiant-ai-is-an-enormous-investment-for-bethesda-but-every-improvement-actually-makes-it-less-noticeable-to-players/
- [R5] SlashGear, 2023-03-23 (secondary, unsourced anecdotes; not relied on): https://www.slashgear.com/1237314/why-oblivions-npc-rampage-matters-for-the-future-of-ai-development
- [K1] Černý, Plch, Marko, Ondráček, Gemrot, Brom, "Using Behavior Objects to Manage Complexity in Virtual Worlds" (Charles University + Warhorse): https://ar5iv.labs.arxiv.org/html/1508.00377
- [K2] GDC 2025, Marko, "Combining GOAP and MBTs to Create NPCs' Behaviors for 'Kingdom Come: Deliverance II'" (abstract): https://gdcvault.com/play/1035576/Game-AI-Summit-Combining-GOAP
- [K3] GDC 2026, Smrcek, "Supporting Thousands of NPCs in 'Kingdom Come: Deliverance' & 'II'" (abstract): https://gdcvault.com/play/1035718/Supporting-Thousands-of-NPCs-in
- [K4] Wccftech 2024-07-18, quoting Warhorse's Martin Ziegler (Epic Games Store interview): https://wccftech.com/kingdom-come-deliverance-2-dev-talks-about-dynamic-npc-routines-and-emergent-storytelling-for-side-quests/
- [RD1] MeinMMO 2018-11-06, three RDR2 NPCs followed for a day: https://mein-mmo.de/en/3-npcs-red-dead-redemption-2-einen-tag,286499
- [RD2] Wccftech 2018-09-25, Imran Sarwar (Official Xbox Magazine): https://wccftech.com/rockstar-explains-npc-interaction-rdr2/
- [RD3] Kotaku 2018-10-29, "Red Dead Redemption 2's Puppet-Like NPCs Clash With Its Meticulous World": https://kotaku.com/red-dead-redemption-2s-puppet-like-npcs-make-its-world-1830081078
- [G1] TechRadar 2026-08-28, reporting Aaron Garbut and Rob Nelson (New York Times interview; original not opened): https://techradar.com/gaming/rockstar-reveals-it-built-a-gta-6-team-that-focused-solely-on-creating-more-realistic-npcs-with-over-600-000-animations-twice-as-many-as-red-dead-redemption-2-had
- [G2] Inven Global 2026-10-07, reporting IGN's interview transcript with Rob Nelson (original not opened): https://www.invenglobal.com/articles/26913/gta-6-full-interview-with-rockstars-rob-nelson-reveals-new-details
- [G3] Notebookcheck 2026-10-07, same interview: https://www.notebookcheck.net/GTA-6-details-Red-Dead-Redemption-2-systems-taken-to-the-next-level-physical-intimacy-and-more.1418407.0.html
- [G4] Rockstar Games, official page (nothing on NPC behaviour): https://www.rockstargames.com/VI
- [S1] Ingebretson, "Concurrent Interactions in The Sims 4", GDC 2014 slides: https://www.slideshare.net/clairehyunjunglee/concurrent-interactions-in-sims4-by-peter-ingebretson
- [S2] AIIDE 2014 invited talk abstract, "Constraint-Based Multitasking in The Sims 4": https://cdn.aaai.org/ojs/12703/12703-52-16220-1-2-20201228.pdf
- [S3] Polygon via SimsCommunity 2014-03-21: https://simscommunity.info/2014/03/21/multitasking-in-the-sims-4/
- [S4] Wikipedia, "The Sims (video game)": https://en.wikipedia.org/wiki/The_Sims_(video_game)
- [U1] Ubisoft 2018-05-02, "Assassin's Creed Origins: Building Living Worlds Through Artificial Intelligence": https://news.ubisoft.com/en-us/article/322805/assassins-creed-origins-building-living-worlds-through-artificial-intelligence
- [U2] Game Developer 2021-11-18, Girard, "Postmortem: AI action planning on Assassin's Creed Odyssey and Immortals Fenyx Rising": https://www.gamedeveloper.com/programming/postmortem-AI-action-planning-on-Assassins-Creed-Odyssey-and-Immortals-Fenyx-Rising-
- [U3] GDC 2015, Cournoyer, "Massive Crowd on Assassin's Creed Unity: AI Recycling" (abstract): https://www.gdcvault.com/play/1022141/Massive-Crowd-on-Assassin-s
- [U4] GDC 2017, Blouin-Payer, "Helping It All Emerge: Managing Crowd AI in 'Watch Dogs 2'" (abstract): https://gdcvault.com/play/1024152/Helping-It-All-Emerge-Managing
- [C1] RED modding wiki, AISpot nodes: https://wiki.redmodding.org/cyberpunk-2077-modding/modding-guides/world-editing/ai-and-npcs/placing-aispot-nodes
- [C2] RED modding wiki, creating communities: https://wiki.redmodding.org/cyberpunk-2077-modding/modding-guides/world-editing/ai-and-npcs/creating-communities
- [E1] Epic, Smart Objects overview: https://dev.epicgames.com/documentation/en-us/unreal-engine/smart-objects-in-unreal-engine---overview
- [E2] Epic, Using Layered Animations: https://dev.epicgames.com/documentation/en-us/unreal-engine/using-layered-animations-in-unreal-engine
- [E3] Epic, Animation Notifies (events synchronised to animation, the canonical form of "effects at marks"): https://dev.epicgames.com/documentation/en-us/unreal-engine/animation-notifies-in-unreal-engine
- [E4] Epic, Animation Budget Allocator: https://dev.epicgames.com/documentation/en-us/unreal-engine/animation-budget-allocator-in-unreal-engine

**Dropped for lack of an opened source:** UESP and Construction Set pages on Oblivion's eat packages and theft (403);
PC Gamer and GamesRadar pieces on Radiant AI and on the RDR2 system behind GTA VI (body not served); GamesBeat's and IGN's
own GTA VI interviews and the New York Times piece (not reachable: only the reports above); Take-Two patent coverage
(403); the Sims' motive and advertisement model (paper and transcript unreadable); Witcher 3's schedule and reaction
anecdotes (search summaries only); TLOU2 (nothing opened). Nothing in this document rests on them.
