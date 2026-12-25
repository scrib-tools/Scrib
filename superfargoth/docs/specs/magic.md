# Magic: an open effect layer, spells as sentences of words (`sf_effects`)

Status 2026-12-23: M1 steps 1 to 3 built (tags, `needs`, records, words, `compile`; `sf_effects`); steps 4 to 8 open. Extends [effects.md](effects.md) (definitions, active instances, saves: unchanged unless said here);
flight and areas: [combat-delivery.md](combat-delivery.md). There is **one** effect system, `sf_effects`. Research:
[design survey](../research/magic-design-survey-2026-12-20.md), [architecture](../research/magic-moddable-architecture-2026-12-20.md).
"(agents)" below means: decided by the agents, owner to confirm.

## Goal

A modder ships new magic, or a whole different magic, as text files; the player builds spells from words found in the world. Items use the same
triggers. No verb is made for one spell.

## Owner

Pages: `docs/reviews/magic-brainstorm-2026-12-20.html` (answered), `docs/reviews/sheet-spell-words-2026-12-25.html` (answered 2026-12-25). The answers, 2026-12-23 (binding):

1. New magic: the basics are bought from trainers, rare words are only found by exploring.
2. A spell is a sentence of words: how it travels, what it does, modifiers. Ready-made spells are finished sentences.
3. Casting is instant, a wind-up, or held until the caster is hit, **depending on the spell**: a field of the spell's data, never one global rule.
4. Magic changes the world (wet, burning, frozen, pushed; people react). A **later stage** with its own research pass, shared with water and weather.
   Now only leave room for it: tags that a surface or a body can carry.
5. It costs magicka, for now. (Proposal of the agents, not the owner's words: the cost names its resource, so that a mod can use another one.)
6. In co-op, spells combine through that world state. Friendly fire is an option.
7. (2026-12-25, about 18:00) "spell words: A (one window); anywhere outside a fight; free to make."

## Reuse check

**The engine, read in the code** (paths under `superfargoth/crates/`):

| What | Where | Use |
|---|---|---|
| Definitions, active instances, stacking, seeded rolls, events | `sf_effects/src/{def,active,step,op}.rs` | kept; the target of every sentence |
| `Tag` (folded string) | `sf_effects/src/def.rs:64` | becomes the tag of everything; today only a cure group and a request kind |
| `Archetype::Request`, `EffectRequest` | `def.rs:197`, `op.rs` | kept: where a verb that is no stat change leaves `sf_effects`. One kind is mapped today (soul trap) |
| `SourceDef`, `SourceTable`, `SpellBook` | `book.rs` | a sentence compiles **into** a `SourceDef`; the book holds it by id |
| `worn_ops`, `EffectOp::UseItem` | `worn.rs`, `op.rs` | kept: "while worn" and "used" |
| **Condition language** `sf_rpg::rules::Condition` over facts | `sf_rpg/src/rules/condition.rs:14` | reused as it is. Its module calls itself "the one condition language of every `when`"; `sf_interaction/src/life` and `sf_ai/src/place.rs` add their own fact namespaces through `FactResolver`, and so do we |
| Projectiles, bursts | `sf_combat/src/{projectile,area}.rs` | the travel shapes stand on them |
| Cast moves (`cast: (release: s)`), `CastCue`, `DrawDef` (held button) | `sf_combat/src/sheet.rs`, `sf_combat_bevy/src/lib.rs:311` | the body of a cast |
| Records: `define`, `copy`, `patch`, `delete`, errors with line and column | `sf_records/src/file.rs` | the file format, nothing new |

`sf_ui`'s and `sf_ai`'s own `Condition`/`Predicate` (settings rows, planner bits) are other things and stay out. `sf_effects` gains the dependency
`sf_rpg` (Bevy-free; it does not depend on `sf_effects`, so no ring).

**Bevy** has no ability system. **Crates and projects** (manifests and sources opened 2026-12-23):

| Project | Version, Bevy, licence | Verdict |
|---|---|---|
| [bevy-magic](https://crates.io/crates/bevy-magic) | 0.18.0 (2026-03-21), Bevy 0.18, MIT | A spell is a RON file with a list of runes, the closest in idea. A rune is a Rust trait object (`Vec<Box<dyn Rune>>`), so a new word is code; no records or patches; two Bevy versions behind. Not used |
| [bevy_diesel](https://github.com/DEMIURGE-studio/bevy_diesel) | 0.3.0, Bevy 0.20.1, MIT OR Apache-2.0 | Abilities written in Rust; brings `bevy_gauge` and `bevy_gearbox`, which double `sf_stats` and `sf_effects`. An idea source for targeting |
| [bevy_gameplay_ability_system](https://github.com/SuitedRioter/bevy_gameplay_ability_system) | 0.1.0, Bevy 0.18.1 | Same overlap, old Bevy |
| [bevy_gameplay_tag](https://crates.io/crates/bevy_gameplay_tag) | 0.3.0 | Hierarchical tags. Ours is one existing type plus a prefix test, needed in a Bevy-free crate. Not used |
| [leafwing_abilities](https://crates.io/crates/leafwing_abilities) | 0.13.0 | Cooldowns and charges on the input side; no effect model |
| [Spell Engine](https://github.com/ZsoltMolnarrr/SpellEngine) | Minecraft, Java | The best data model found: read for the shape, no code taken |

Our own code, because none reads patchable files, saves, and runs on our stats and fixed tick.

## Industry comparison

Only sources opened in this run.

| Engine | What it does | Us |
|---|---|---|
| Unreal GAS ([tranek's documentation](https://github.com/tranek/GASDocumentation)) | Tags granted while an effect runs; requirements that switch it; removal by tag; the cost of an ability is itself an effect and may be shared; an ability is blocked by, or cancels, by tags | **Match**: granted tags, needs, removal by tag, blocking by tag. **Differ**: requirements are checked at the landing, not switched on and off (gap, low); a cost is a field, not an effect |
| Spell Engine ([`Spell.java`](https://github.com/ZsoltMolnarrr/SpellEngine/blob/1.21.1/common/src/main/java/net/spell_engine/api/spell/Spell.java)) | A spell's data names its cast type: `STANDARD` (released on completion), `CHANNEL` (repeated deliveries over the duration), `CHARGE` (let go early, power grows with the hold); passive spells start on triggers; targets and deliveries are named shapes | **Match**: casting, shape and triggers as data of the spell. **Differ**: no charge type (nobody asked; it fits as a fourth value) |
| Ars Nouveau ([validator](https://github.com/baileyholl/Ars-Nouveau/blob/main/src/main/java/com/hollingsworth/arsnouveau/common/spell/validation/StandardSpellValidator.java), [`AbstractSpellPart`](https://github.com/baileyholl/Ars-Nouveau/blob/main/src/main/java/com/hollingsworth/arsnouveau/api/spell/AbstractSpellPart.java), [`SpellResolver`](https://github.com/baileyholl/Ars-Nouveau/blob/main/src/main/java/com/hollingsworth/arsnouveau/api/spell/SpellResolver.java)) | One cast method, first in the sentence; effects, each with the augments behind it; per word a cost, a limit per spell, forbidden pairs, a "starter" mark; checked apart from the cast; mana leaves after a successful cast | **Match**: grammar, limits per word, check apart from cast, pay on release. **Differ**: a word is a file, there a Java class; no forbidden pairs, tags say what fits |
| Cataclysm: DDA ([`MAGIC.md`](https://github.com/CleverRaven/Cataclysm-DDA/blob/master/doc/JSON/MAGIC.md)) | Spells in JSON; `energy_source` names what is paid (mana, stamina, health, none); `shape`; casting time per spell; `extra_effects` casts further spells | **Match**: the cost names its resource, shape and casting time per spell, a spell that releases another |

Not claimed for want of an opened source: Noita, Baldur's Gate 3, Elden Ring (see the survey, partly search-level).

## Way A: the open effect layer

### Tags

A `Tag` is a dotted lower-case name: `element.fire`, `state.wet`. Asking for `element` also finds `element.fire` (prefix up to a dot).

- An **effect** has `tags` (what it is) and `grants` (what its target carries while it runs).
- A **character** has the tags content gives it (`Effects::tags`, a new field of the component: `undead`, `metal`) plus what its running effects grant.
  Granted tags are computed from the active set, never stored or saved.
- **Room for the world**: tags are read through `trait Tagged { fn has(&self, tag: &Tag) -> bool; }`. A surface patch, water or a loose body can
  implement it later. Which key such a target has beside `ActorRef`, and who stores the state, is that stage's own research; nothing is built now.
- Tags with a meaning in code: `state.silenced` (refuses and ends casts). Every other name is content.

### Conditions

`needs` and `when` are lists of `Condition` texts, all of which must hold. Namespaces, answered by key text through a `FactResolver`:

| Key | Value |
|---|---|
| `caster.tag.<tag>`, `target.tag.<tag>`, `self.tag.<tag>` | 1 or missing |
| `caster.stat.<key>`, `target.stat.<key>`, `self.stat.<key>` | the sheet's value (`.pct` behind a pool: 0 to 100) |
| `event.amount`, `event.distance_m` | what the event reports |

`self` is who carries a trigger, `target` the other party; in `needs` both are the body landed on. As built: a key nobody answers (`world.hour`, `place.kind`
until the host's reader is wired) and a stat that is not in the table are errors at load, never a condition that silently fails. Type: `Conditions`, written as
its texts.

### Triggers: "when this happens, then that"

One type for spells and items:

```rust
pub struct Trigger {
    pub on: When,
    pub while_running: Option<EffectKey>, // carrier's events count only while this effect of the source runs; None: while any instance of it does
    pub when: Condition, pub chance: f32, pub cooldown: u32 /* ticks */,
    /* pub cost: Option<Cost>: with the meters, M2 */ pub to: Toward /* Me | Other; Every has no Other */, pub then: RecordId, // a source in the table
}
pub enum When { Cast, Lands, Ends, Strikes, Struck, Kills, Dies, Worn, TakenOff, Used, Every(f32 /* s */) }
```

- `Cast`, `Lands`, `Ends` belong to the source itself. The others belong to its **carrier**: who has a running instance of the source (a ward, an
  ability, a worn thing), or holds the item (`Strikes`, `Used`).
- **What an item says** (row 5 builds it on this): "while worn" is its worn source (`WornSources`); one that only has triggers lands a `Mark` effect to live by;
  strikes, is struck, used, time passes are triggers of the same type, whose cost names the item's own meter. No second kind of trigger.
- **Firing** (`fire`, `every` in `trigger.rs`): a `TriggerFact { on, carrier, other, source, amount, distance_m, depth }`. Combat facts come from whoever knows, as
  `TriggerFactMessage`; each landing by somebody that had an effect reports one `Lands` in `EffectOut::facts` (`self` is the caster, the other the body landed on; `source` limits it
  to that source's own triggers). `Every` counts from its source's landing, also over a load. A dead carrier answers `Dies` only; what it cast before still lands and releases. A trigger fires as `EffectOp::Release { source, item, target, rolls, depth }`: deliver a source of
  the table without book, chance or cast cost. It runs on the **next** tick, so a trigger never recurses inside a step. Its `Delivery` has `aim` (whom a bolt flies at; `None` for a
  cast) and `depth`; a landing with a depth is `EffectOp::Land`. The item that struck joins the fact with M2.
- The definition is looked up in the source table, not copied into the instance: **the save format stays**. If the record is gone, the effect ends
  normally and nothing fires.

**Loops are bounded three times**: (1) at load: a ring of sources that release each other must hold a trigger with `cooldown_s > 0`, else every record in the ring
is refused and named (`refuse_rings`, for the host's whole list: words alone make no ring); (2) at run time a release carries `depth`, one more than its cause, and past `magic.trigger.max_depth` it does not fire;
(3) `magic.trigger.max_per_tick` for the whole world, the rest dropped and counted in one log line. `Ends` starts again at depth 0 (instances do not save
depth), so rule 1 counts it. A trigger that did not fire (chance, conditions, a limit, no `Other`) starts no cooldown. Trigger cooldowns are per carrier, source and index, kept in the component, not saved (agents).

### Travel shapes

| Shape | Who is struck | Stands on |
|---|---|---|
| `OnSelf`, `Touch` | the caster; whoever stands in front | `Range` (`op.rs`) |
| `Bolt(projectile)` | the body it hits, and by an entry's area whoever is near | an `sf.combat.projectile` record |
| `Around(radius_m)` | everybody round the caster's middle | `sf_combat::field` |
| `Cone(angle_deg, length_m)` | everybody in front, as far as it goes | the same |
| `Beam(length_m, radius_m)` | everybody along a line, up to the first wall | the same |
| `AtPoint(range_m, radius_m)` | everybody round the point aimed at: the first body or wall, else the ground under the end of the range | the same |

- The last four, **fields**, strike on the tick of the release: nothing flies. Each ends in the existing `Delivery::inflict` per body, every entry in full, once per release.
- **An entry's area makes the field bigger** for that entry (radius, length, thickness), as it does a bolt's burst. So `wide` needs no second meaning.
- The nearest part of a body counts, not its feet; walls shield; whoever dodges is spared; at most `combat.delivery.area.max_candidates`, the nearest first. `combat.delivery.area.*` rule fields and bursts alike.
- `Around`, `Cone` and `Beam` spare their caster. `AtPoint` treats them as a bolt's burst does (`magic.bolt.burst_hits_caster`). Allies are struck (combat-delivery.md "Friendly fire"); `spares` is not built.
- With `Held` a field strikes at every pulse, along the aim of that moment. Released by a trigger, it points at whom it answers.
- A shape only names who is struck; it never lands effects itself.

**Industry comparison** (files opened 2026-12-25; the hosts of the Path of Exile and D&D rules were blocked, so nothing is said of them):

| Source | What it does | Us |
|---|---|---|
| Spell Engine, [`Spell.java`](https://github.com/ZsoltMolnarrr/SpellEngine/blob/1.21.1/common/src/main/java/net/spell_engine/api/spell/Spell.java) and [`TargetHelper.java`](https://github.com/ZsoltMolnarrr/SpellEngine/blob/1.21.1/common/src/main/java/net/spell_engine/utils/TargetHelper.java) | `Target.Type` `AIM`, `BEAM`, `AREA`; a cone is an area with `angle_degrees`; a body counts by its centre or its nearest point, if a ray to either is free; a beam ends at the first block; the caster only with `include_caster`; an optional cap | **Match**: the shapes, the wall test, the end of the beam, the caster spared, a cap. **Differ**: always the nearest part of the body, one ray |
| Ars Nouveau, [`EffectBurst.java`](https://github.com/baileyholl/Ars-Nouveau/blob/main/src/main/java/com/hollingsworth/arsnouveau/common/spell/effect/EffectBurst.java) | What follows happens in a sphere around the target; the augment "AOE" adds to its radius | **Match**: a word adds metres to the shape. **Differ**: no sphere through walls |
| OpenMW, [`spellcasting.cpp`](https://github.com/OpenMW/openmw/blob/master/apps/openmw/mwmechanics/spellcasting.cpp) `explodeSpell` | Every effect of a spell has its own area; the caster is spared | **Match**: per entry. The caster: see above |

**Reuse check:** `sf_combat::area` has the reach, the wall test and the cap, `projectile::entry` the first body on a line, `sf_combat_bevy::projectile` the bodies and the probe of the tick. No new crate.

**Owner:** the sheet's answer of 2026-12-23 ("a spell is a sentence of words: how it travels, what it does, modifiers") and the lane's goal of 2026-12-25 ("touch, bolt, area, ward: one flight
system, hit and splash"). Which shapes, and their numbers: decided by the agents, owner to confirm in the scene `level-spell-shapes`.

### Record formats

Kinds registered by `sf_effects::register_kinds`; ids are record ids; every struct is `deny_unknown_fields` with defaults, so a file says only what differs.

**`sf.effects.effect`** = `EffectDef` in file form: `does: Archetype` (required), `tags`, `grants`, `needs`, `flags`, `arg`, `base_cost`, `resisted_by`, `weakened_by`,
`stack`, `title` (`EffectFlags` gets `#[serde(default)]`, so a file names only the flags it sets). The archetypes stay as they are plus **`Mark`**: does nothing itself, carries tags and triggers while it runs.

**`sf.effects.word`**:

```rust
pub struct WordData { pub title: String, pub text: String, pub word: Word, pub tags: Vec<Tag>,
    pub cost: f32 /* 0 */, pub cost_times: f32 /* 1 */, pub max: u8 /* per sentence, 1 */, pub learn: Learn /* Basic | Rare | Hidden */ }
pub enum Word {
    Travels { shape: Shape, casting: Option<Casting> },              // default way of casting of a made spell
    Does { effect: String, arg: Option<ArgRef> /* the stat or record, when the effect leaves it open */, magnitude: (f32, f32), duration_s: f32, area_m: f32 },
    Changes { fits: Vec<Tag> /* empty: all */, what: Vec<Change> },
    Then { effect: String, duration_s: f32, on: When, to: Toward, when: Vec<String>, chance: f32, cooldown_s: f32 }, // `effect`: a Mark
    Casts { casting: Casting, what: Vec<Change> },                   // "Making a spell"
}
pub struct Change { pub of: Quantity /* Magnitude | Duration | Area | WindUp */, pub plus: f32 /* 0 */, pub times: f32 /* 1 */ }
```

**`sf.effects.spell`**: `title`, `words: Vec<String>` (required), `casting: Option<Casting>` (else the travel word's, else `Instant`), `cost: Option<f32>` (else from the words),
`cost_of: Option<String>` (a pool's stat key; else the sheet's `Mana` role), `skill`, `cooldown_s`, `tags` (`spares` comes with M4; until then it is an unknown field).

### Adding, patching, merging

A mod's file uses the same words as the base game. Records merge by the rules of `mods.md`: later sources win per field, `append` adds to a list, disjoint patches
both hold, a clash is in the conflict report.

```ron
[
  // one more word, one more spell, one change to somebody else's word
  define(kind: "sf.effects.word", id: "frugal", value: (
    title: "word-frugal", word: Changes(what: [(of: Magnitude, times: 0.5)]), cost_times: 0.6, learn: Rare)),
  define(kind: "sf.effects.spell", id: "thrifty_dart", value: (title: "spell-thrifty-dart", words: ["bolt", "flame", "frugal"])),
  patch(kind: "sf.effects.word", id: "flame", set: { "cost": 9.0 }),
]
```

### Checks and messages

`MagicTables::build(db, stats, limits) -> (MagicTables, Vec<MagicIssue>)`; `MagicIssue::by` names the mod. A bad record is left out and reported with the mod that wrote it last; the rest loads. Messages name record,
field and cure:

```
sf.effects.word `flame`: effect `burning` is not defined
sf.effects.word `mourn`: on: `Dies` is not built yet
sf.effects.spell `ember_dart`: word 2 `lost` is not defined
sf.effects.word `ward`: when[0] `self.stat.life <`: malformed condition
sf.effects.spell `ember_dart`: word 1 `flame` does not travel; a sentence starts with a word that says how it travels
sf.effects.spell `ember_dart`: word 3 `longer` fits [timed], but `flame` has [element.fire]
sf.effects.spell `ember_dart`: `stronger` is used 4 times, at most 3
sf.effects.word `flame`: cost: must be 0 or more, not -3
sf.effects.spell `ward/then`: another spell releases a sentence of this name; give this one another id
sf.effects.spell `echo_a`: releases itself through `echo_b`; one of them needs a cooldown_s
```

## Way B: words on top

### Grammar

```
sentence = travels  casts?  changes*  part+    // changes right after `travels` apply to every part
part     = does  changes*                      // changes apply to the `does` before them
         | then  changes*  sentence            // everything behind it is the sentence that is released; nothing follows it
```

The rule is Ars Nouveau's (form first, a modifier belongs to what stands before it), plus `then`. The grammar is code; every word is data. Another way of combining
(a deck in a wand, a queue of elements) would be a second compiler into the same `SourceDef`; none is planned.

### How a sentence compiles

`compile(id, &SpellData, &Words, &EffectTable, &Limits) -> Result<Vec<SourceDef>, MagicIssue>`, pure, at load, on a live edit and when a player makes a spell; never at a cast.

1. The travel word gives every entry its `Range`, the source its `travel` (projectile record) and the default casting.
2. Each `does` becomes one `EffectEntry`. Its numbers are `(base + sum of plus) x product of times`; `magnitude` changes both ends. The k-th repeat of one word acts
   with `magic.words.repeat_share`^(k-1) of its strength (`times` counted from 1; of a `does` word its magnitude), at full price. Repeats and `max` count per sentence.
   `WindUp` is the whole spell's: an instant spell given a wind-up becomes a `WindUp`. Changes right behind `travels` must fit every part.
3. A `then` becomes an entry for its `Mark` effect plus a `Trigger` on the source; its sentence compiles to a second source `<spell>/then`, put in the table, never in a book.
4. The result has `class: Cast`, the union of tags, the cost and the casting.

`SourceDef` gains `travel: Option<RecordId>`, `casting: Option<Casting>` (`Some` only for spells made of words: that is how a host tells them from its own), `cost_of: Option<StatKey>`, `triggers: Vec<Trigger>` (all defaulted by `SourceDef::new`).

### Cost, and what limits a chain

`cost = travels.cost_times x (travels.cost + sum over parts( (does.cost + sum changes.cost) x does.cost_times x product changes.cost_times )) + the full cost of the released sentence`. It becomes `SourceDef::cost`,
so the game's `CastModel` still decides skill discount, chance and refusals. For a held spell it is the price of one pulse.

A chain is limited by: the count of words (`magic.words.max`), `max` per word, one `then` per sentence and `magic.words.max_then` nested, the falling strength of repeats at full price, and
`magic.words.min_cost_share`: no set of changes takes a part under that share of its plain cost. The compiler returns a readout (each word, what it changed, what it cost)
for the window.

### Knowing words

- `learn: Basic` words are what a trainer may sell; `Rare` ones are never on a trainer's list, only on things in the world (book, stone, a creature's spell: which is content's); `Hidden` is not
  offered to players (enemies, items).
- A known **spell** is castable without knowing its words; making one needs every word known (agents). Learning a finished spell does not teach its words (agents).
- **Saved**: `SpellBook` gains `words: Vec<RecordId>`; a made spell is an `sf.effects.spell` record in the save's created-records overlay, i.e. its **sentence**, never the compiled
  result, so a mod that changes a word changes the spell too. Active effects keep their rolled numbers as today.
- **A word is gone** (mod removed): the spell stays in the book, cannot be cast and says which word is missing; it works again when the word is back.

## Casting

```rust
pub enum Casting {
    Instant,
    WindUp { seconds: f32, breaks: Breaks /* Stagger */ },
    Held   { wind_up_s: f32 /* 0 */, every_s: f32, longest_s: f32, breaks: Breaks /* Hit */ },
}
pub enum Breaks { Hit, Stagger, Never }
```

| | Leaves on | Paid | Ends |
|---|---|---|---|
| `Instant` | the tick the press is run | at the release | at once |
| `WindUp` | first tick `>= press + round(seconds x 60)`; letting go changes nothing (agents) | at the release; broken before it: nothing | release |
| `Held` | after `wind_up_s`, then every `every_s` while the button is held (agents) | each release pays one pulse | let go, broken, no resource, `longest_s` after the first pulse |

- A held spell is **released again** on each pulse; an entry with a duration a little over `every_s` runs on through the existing `Replace` stacking. Nothing new has to end.
- **What breaks a cast**: `Hit`: any landed, unguarded harm; `Stagger`: only a hit that forces a reaction (`CastMoment::Cancelled`). Always: death, `state.silenced`, travel. A guarded hit does not, unless it staggers (agents).
- Broken on the very tick it was due: it does not leave. A held spell that is tapped leaves once; let go while it winds up, never. A press during a cast does nothing (agents).
- Press checks the cost early and refuses without a start; the release checks again. The cooldown counts from the last release: pulses after the first skip the check and set it anew.
- **Aim** is the caster's at the release tick, for each pulse anew.
- **Networking**: press, let go and choose are commands with a tick; the host runs `CastClock` (pure, fixed tick, seed from tick, caster and pulse) and decides. A client may show the
  wind-up before the answer; nothing it shows feeds the game.
- The clock belongs to the spell, the body follows it: slice 3 scales the cast move so that its `release` falls on the spell's release.

## Cost names its resource

`Cost { of: CostOf, amount: f32 }`, `CostOf::{Mana /* the sheet's role */, Pool(StatKey), Meter(String) /* of the item that acts */}`. The code today always takes from `Role::Mana`
(`step.rs`, `cast`). The query gets the pool; too little is `CastFailReason::NoMana` with the pool's name in the message. One resource per spell until something needs two (agents).

## The owner's examples

Checked in the code 2026-12-23. General verbs are `Archetype::Request` kinds with a handler outside `sf_effects`; each is generic and gets a test under a made-up name.

| Spell | Verbs | Exists | Missing |
|---|---|---|---|
| Turn someone into a goat | `body.wear` (argument: a creature record) for a duration | effect lifetime, start and end requests, record arguments | wearing another record's body, moves and AI and coming back: nothing found; belongs to characters |
| A tornado | `thing.spawn` (a record with lifetime and path) + `field.force` (lift, swirl in a volume) | impulses and velocities on bodies (`sf_physics/src/world.rs`), launching a mover (`sf_controller/src/mover.rs`), particles by record | things with a lifetime, force volumes, the same push on characters |
| Gravity turned over | `field.gravity` in a volume | gravity is a number per mover (`mover.rs:90`) | bodies have one gravity for the world (`sf_physics/src/body.rs:197`), it only points down for movers, no volumes |
| Blink | `body.move` (to the aimed point) with `AtPoint` | `ActionCharacter::teleport` (`sf_action_bevy/src/lib.rs:304`) | aim point in the cast command, valid-ground rule, marker while held |
| Reading thoughts | an effect that grants `sense.thoughts`; a HUD view that shows for tag carriers | tags after slice 1; what a character is doing as data (`sf_ai/src/doing.rs:59`) | the HUD view and its texts |

So: blink and reading thoughts are near; force and gravity volumes are one verb family for physics; the goat is a character feature. None starts before the owner picks it.

## Performance

500 characters, 2,000 active effects: effects.md's 0.03 ms per tick stays. Triggers: carriers are indexed by `When`, a fact that nobody waits for costs one lookup; 100 facts and 50 releases per tick
under 0.05 ms on the target laptop; `CastClock` under 2 µs per caster. Compiling 1,000 spells at load under 20 ms. Printed by `#[ignore = "measurement"]` tests, never limits. A guess until measured.

## Saves and versions

Slices 1 to 4 change no save format: definitions are content, casts under way and trigger cooldowns are dropped by a save. Slice 5 adds `words` to the book: a new version of `EffectsSave`'s
holders with a step that sets it empty. `Archetype`, `SourceClass` and `EndReason` only grow at the end.

## Tunables

Declared in `sf_effects`, registered by `SfEffectsPlugin`, listed in the game's catalog. Source of all: `Guess`.

| Id | Default (range) | Unit |
|---|---|---|
| `magic.words.enabled` | false | switch: spells made of words are offered and cast |
| `magic.words.max` | 8 (2 to 32) | words |
| `magic.words.max_then` | 1 (0 to 3) | nested sentences |
| `magic.words.repeat_share` | 0.7 (0 to 1) | ratio |
| `magic.words.min_cost_share` | 0.25 (0 to 1) | ratio |
| `magic.trigger.max_depth` | 3 (0 to 8) | releases |
| `magic.trigger.max_per_tick` | 64 (1 to 1024) | releases |

`magic.words.enabled` is bound to `WordsEnabled` (`sf_effects_bevy`); the game half reads it. Times, costs and strengths of a word or spell are content.

## Build plan

| Slice | What | Who |
|---|---|---|
| **M1** | Tags, triggers, words, casting as data, four spells in a level (below) | items |
| **M2** | Row 5: an item's meters; its triggers are M1's; the three made-up items in `sf_sample` (which has no `sf_effects` today, only its own item code) | items |
| **M3** | The body follows the spell's clock: the cast move scaled, a looping held pose from the existing clips, what a broken cast looks like. **Then `claude/lane-combat`: enemies that cast**, i.e. AI presses `CastCommand` for spells of its creature's record, by range, cost and `Casting` | items, combat |
| **M4** | Shapes `Around`, `Cone`, `Beam`, `AtPoint` (built, "Travel shapes"); `spares` is open | magic |
| **M5** | Knowing words, trainers' and found words, made spells saved, `compile`'s readout. **Then `claude/lane-screens`: the window where words are put together**: known words by kind, the sentence, the readout with cost and errors. It calls `compile` and `Learn` and owns no rule. Its spellmaking screen (`sf_ui_screens::compose_screen`, a session, model and refusals) can carry it with another model; the crate `mw_crafting::spellmaking` stays the classic rules | items, screens |
| **M6** | The first content pack's magic as one data set: its adapter makes the same `SourceDef`s from its records, its spellmaking is numbers on words (a word spoken with its own magnitude, duration, area). **All its existing tests pass unchanged** | items |
| **world** | World state on things, patches and bodies: "The world reacts" below. Built, awaiting the owner (scene `level-world-reacts`) | items |
| **later** | Verbs of "The owner's examples"; charge casting | owner picks |

### M1, exactly

**No new crate.** Order of work; each step compiles and has its test.

1. `sf_effects/Cargo.toml`: add `sf_rpg`, `sf_tunables`. `src/tags.rs`: `Tag::covers(&self, other: &Tag) -> bool` (prefix up to a dot), `trait Tagged`, `ActiveSet::has_tag(&self, &EffectTable, &Tag)`.
   `def.rs`: `EffectDef` gains `tags`, `grants: SmallVec<[Tag; 2]>`, `needs: Vec<String>`; `Archetype::Mark` (`stat_target` = `None`, no ops, like `Request` without a request). Fill the new fields
   where `EffectDef` is built by hand (`mw_effects`: empty).
2. `src/facts.rs`: `MagicNamespaces: FactResolver` (`caster`, `target`, `self`) and a reader over two `SheetRead`s and two `&dyn Tagged`. `needs` is parsed once into `EffectTable` (private, by index); a landing whose
   `needs` fail is `EffectEvent::Rejected { reason: Rejection::Needs }`.
3. `src/data.rs`: `EffectData`, `WordData`, `SpellData`, `register_kinds`, `MagicTables { effects: Vec<EffectDef>, words: Words, sources: Vec<SourceDef> }`, `MagicTables::build`, `MagicIssue { kind, id, message }`.
   `src/words.rs`: `compile`, `Limits`, the repeat, cost and grammar rules. `book.rs`: the four new fields of `SourceDef`.
4. **Built.** `src/trigger.rs`: `Trigger`, `When`, `TriggerFact`, `TriggerClock`, `fire`, `every`, `refuse_rings`. `op.rs`: `Release`, `Land` and `Pulse` at the end of `EffectOp`, because waiting ops
   are in saves whose format names no fields: no field was added to an older op. M1 runs `Lands`, `Struck`, `Strikes`, `Every`; the other `When`s parse and give the issue "not built yet".
5. **Built.** `src/casting.rs`: `CastClock`, `CastInput { Press | LetGo | Harmed { staggered, guarded } | Gone }`, `run_cast(&mut Option<CastClock>, input, &CastEnv) -> CastSteps`,
   `CastStep { Started | Release { pulse } | Done | Broke(BrokenBy) | Refused(reason) }`; after `Started` exactly one of the last three ends it. A source without `casting` is refused.
6. **Built.** `sf_effects_bevy/src/magic.rs`: in `CastCommand { caster, input, target }` and `TriggerFactMessage`, out `CastStepMessage`; components `Casts { clock, contact }` and `TriggerClocks`, required by `Effects`.
   In `EffectSystems::Commands`: `run_casts` **before** `run_commands` (a release becomes `EffectOp::Pulse` in the same tick; above 0 it skips the cooldown check), after it
   `end_failed_holds` and `run_triggers`. The tunables. A touch strikes `Casts::contact`, which the press that starts the cast sets and the host may keep current. The dead start nothing.
7. **Built** (`cast/words.rs`, `effects.rs` `read_words`: again when the records or the limits change). Game: `mw_mods` registers the kinds (`base_record_db` and `register_kinds`, beside `sf_effects::page`); `mw_rpg_bevy/src/effects.rs` appends `MagicTables` to the table and sources it builds (an id already taken by the
   game: issue, the game's stays) and logs the issues. `cast/bolts.rs` flies `SourceDef::travel` when set. `cast/readied.rs`: for a source that has words, `CastCue::Start` sends `Press`, the button's release `LetGo`, `Cancelled` sends
   `Harmed { staggered: true }`, and the `Release` cue does nothing; other sources go the old way. `HitLanded` on a character sends `Harmed` and the facts `Struck` and `Strikes`. With `magic.words.enabled` off such a source is not offered or cast.
8. **Built**, awaiting the owner. The attacker is a sparring partner. Level `bevyrrowind/base/levels/spell-words.ron` + `.kit.ron` (switch `magic.words.enabled`), scene `level-spell-words`: `spell-range`'s floor, one target 10 m ahead, one attacker 3 m to the side who strikes the player (for the
   ward and to break casts), `player_known` the four spells. Content in `bevyrrowind/base/records/magic_words.ron`, stat keys of that game's table:

```ron
[
  define(kind: "sf.combat.projectile", id: "word_bolt", value: (speed: (15.0, 15.0), radius: 0.15, life_s: 10.0, owner_grace_s: 0.25)), // `spell_bolt` leaves its speed to the old effect records
  define(kind: "sf.effects.effect", id: "lab_burn", value: (does: Pool(pool: Fixed("health"), mode: Hurt), tags: ["element.fire"], flags: (harmful: true), title: "effect-lab-burn")),
  define(kind: "sf.effects.effect", id: "lab_mend", value: (does: Pool(pool: Fixed("health"), mode: Heal), tags: ["timed"], title: "effect-lab-mend")),
  define(kind: "sf.effects.effect", id: "lab_ward", value: (does: Mark, grants: ["state.warded"], title: "effect-lab-ward")),

  define(kind: "sf.effects.word", id: "self", value: (title: "word-self", word: Travels(shape: OnSelf))),
  define(kind: "sf.effects.word", id: "bolt", value: (title: "word-bolt", word: Travels(shape: Bolt("word_bolt")), cost_times: 1.5)),
  define(kind: "sf.effects.word", id: "touch", value: (title: "word-touch", word: Travels(shape: Touch))),
  define(kind: "sf.effects.word", id: "flame", value: (title: "word-flame", word: Does(effect: "lab_burn", magnitude: (8.0, 12.0)), tags: ["element.fire"], cost: 6.0, max: 3)),
  define(kind: "sf.effects.word", id: "mend", value: (title: "word-mend", word: Does(effect: "lab_mend", magnitude: (5.0, 5.0), duration_s: 0.6), tags: ["timed"], cost: 2.0)),
  define(kind: "sf.effects.word", id: "stronger", value: (title: "word-stronger", word: Changes(what: [(of: Magnitude, times: 1.5)]), cost_times: 1.6, max: 3)),
  define(kind: "sf.effects.word", id: "wide", value: (title: "word-wide", word: Changes(what: [(of: Area, plus: 3.0)]), cost_times: 1.5)),
  define(kind: "sf.effects.word", id: "when_struck", value: (title: "word-when-struck", cost: 4.0, learn: Rare,
    word: Then(effect: "lab_ward", duration_s: 20.0, on: Struck, to: Other, cooldown_s: 0.5))),

  define(kind: "sf.effects.spell", id: "ember_dart", value: (title: "spell-ember-dart", words: ["bolt", "flame"], casting: Instant)),
  define(kind: "sf.effects.spell", id: "great_ember", value: (title: "spell-great-ember", words: ["bolt", "flame", "stronger", "stronger", "wide"], casting: WindUp(seconds: 1.5))),
  define(kind: "sf.effects.spell", id: "mending_breath", value: (title: "spell-mending-breath", words: ["self", "mend"], casting: Held(every_s: 0.5, longest_s: 8.0))),
  define(kind: "sf.effects.spell", id: "ember_ward", value: (title: "spell-ember-ward", words: ["self", "when_struck", "touch", "flame"], casting: Instant)),
]
```

For a triggered `Touch` the body struck is the trigger's `Other`; no reach is measured. With the defaults `ember_dart` costs 9 (1.5 x 6), `ember_ward` 10 (4 + 6), `mending_breath` 2 per pulse.

**Not in M1**: the body following the clock (the cast clip plays at its own speed), learned words, any window, `CostOf::Meter`, new shapes, item records.

**Tests** (synthetic stats `life`, `power`; the content above under its made-up names):

- Words: each message of "Checks and messages"; numbers and costs above exactly; repeats fall by the share; the cost floor holds; `then` makes two sources.
- **One more word and one more spell = a file**: a second source applies "Adding, patching, merging" as text through `apply_record_file`; `thrifty_dart` casts, halves the magnitude, costs less; the patched `flame` changes `ember_dart`. No Rust names either.
- Tags: prefix; granted while running, gone after; `needs` rejects. Triggers: struck fires once per cooldown on the attacker, not after the ward's 20 s; depth stops at the limit; a ring without a cooldown is refused, with one it runs.
- Casting: the three ways release on the exact ticks; a hit without stagger breaks `Held`, not `WindUp`; a broken wind-up costs nothing; a hold pays per pulse and ends without resource; same inputs, same bytes.
- Game, headless: `mw_rpg_bevy` with `spell-words` content reaches all four spells through the press; with the switch off none is offered; the existing cast, bolt, strike, worn and save tests unchanged.

The owner's look: is each way of casting clear, does the ward answer, is a broken cast understood.

## Making a spell (M5; 2026-12-25)

**Industry comparison** (opened in this run). Hosts that were blocked (noita.wiki.gg, tyranny.fandom.com, gamedeveloper.com, gamepressure.com) are not used.

| Game | What its window does | Us |
|---|---|---|
| Ars Nouveau ([`GuiSpellBook.java`](https://github.com/baileyholl/Ars-Nouveau/blob/main/src/main/java/com/hollingsworth/arsnouveau/client/gui/book/GuiSpellBook.java)) | Glyphs under Form, Effect, Augment; after every change it tests the sentence **and each glyph as the next one**, and a click on one that does not fit does nothing; the cost is drawn against the player's mana; an invalid spell cannot be saved | **Match**: words by kind, each judged as the next word with its reason, cost, no saving of what does not work. **Differ**: a replaced first word swaps, no empty slots |
| Morrowind, in OpenMW ([`spellcreationdialog.cpp`](https://github.com/OpenMW/openmw/blob/master/apps/openmw/mwgui/spellcreationdialog.cpp)) | Effects, a name, a price in gold; Buy tells one refusal at a time (no effect, no name, no cost, too little gold) | **Match**: name, one reason at a time. Its numbers per effect stay in the classic window |
| Spell Engine ([`Spell.java`](https://github.com/ZsoltMolnarrr/SpellEngine/blob/1.21.1/common/src/main/java/net/spell_engine/api/spell/Spell.java)) | The way of casting is part of the spell's data | **Match**: and here the player picks it, as a word |

**Reuse check:** `compile` judges, `sf_ui_screens::compose_screen` shows, the save's created records keep the sentence. Ars Nouveau's Java is read for the design only. No new crate.

**Owner:** 2026-12-23, "Casting is instant, a wind-up, or held until the caster is hit, depending on the spell"; the lane's goal, 2026-12-25: "A player builds a spell from words (what, how it
travels, on whom, how strong), chooses how it is cast". The page `docs/reviews/sheet-spell-words-2026-12-25.html` is answered (2026-12-25): "A (one window); anywhere outside a fight; free to make".

- **`Word::Casts { casting, what }`** is the way of casting as a word: directly behind the first word, once in a spell, never in a released sentence. Its changes and price count for every part, so a
  spell that is gathered can hit harder. One more way = a record. A spell with its own `casting` has no such word: both together are an error.
- **`SentenceError`** says what is wrong with a sentence as data: the log prints it, a window gives its own text. `is_unfinished`: more words can still cure it.
- **`SpellDraft`** (`sf_effects/src/draft.rs`, no Bevy) is the sentence under construction: `add`, `remove`, `offer` (each known word with the reason it does not fit now), `prices` (what
  each word added to the cost), `spell` (the record to keep). It never keeps a sentence that no further word can cure. Added words that travel or say the way of casting take the place of the one there.

**The window (as built, 2026-12-25; the first row of the magic window opens it while `magic.words.enabled` is on, and the panel of `level-spell-words`):**

- `sf_ui_screens::compose_screen`: options stand under headings (`group`), one that does not go in now (`refused`) is quiet, stays in reach and says why in the note.
- The host (`bevyrrowind`, `mw_rpg_bevy/src/cast/make.rs`): words by kind, a line per word with what it added to the cost, the way of casting and every effect at the right. Each `SentenceError` has a player's text.
- A made spell is a `sf.effects.spell` record of the save, its `title` the typed name. It is compiled whenever the sources are built, so a changed word changes it; one whose words no longer fit stays in the book
  as a source without effects.
- Not in a fight (`mw_rpg_bevy` `FightGate`, as brewing and repairing): the row is quiet and says why, and a window that is open already makes nothing. Making is free.
- The world waits while it is open. The new spell is listed and readied at once all the same: `Learning` (`cast/readied.rs`) reads what the waiting commands will teach; the book has it on the next fixed tick.
- Missing: which words a player has found (every word not `Hidden` is offered).

## The world reacts

Built; its spec, with the research, is [reacting-world.md](reacting-world.md).
