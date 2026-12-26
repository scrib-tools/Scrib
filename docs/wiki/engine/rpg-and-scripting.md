# RPG, stats and scripting

## What it does
Dialogue, journal, quests, inventory, trade and stats run on a Bevy-free framework core with the Morrowind rules
plugged in through adapter hooks. MWScript is read by a native interpreter that today serves dialogue results and
the console. The sandboxed Luau runtime exists in the framework and is parked.

## How it works
- **Framework RPG** (`superfargoth/crates/sf_rpg`): item stacks, `Loadout` (`equip.rs:92`), `QuestLog`
  (`quest.rs:55`), `Journal` (`:155`), the quest a player follows and its steps (`tracked.rs`: `PlayerQuests`,
  `QuestSteps`, `current_step`; the host player's is `Rpg::quests`, kept and told to the HUD by `mw_rpg_bevy/src/quest_track.rs`,
  worked out again only when `QuestLog::revision` or `Journal::revision` moved (`Topics::revision` is the third, for the journal screen): the scripts' fixed tick marks `Rpg` changed every time), `DialogueSession` state machine (`dialogue.rs:182`), services (`service/`).
  No rules or formats: hooks `DialogueRules`, `EquipRules`, `LinkRules`, `ServiceRules`. All saved data is plain serde
  keyed by stable ids.
- **Meters** (`sf_rpg/src/meter.rs`; `sf_effects/src/item.rs`, `sf.effects.item`; spec rpg.md "Meters"): an item's fuel, edge or growth, moved
  at the triggers' moments, kept as an attribute of its stack. Only the sample uses them (`sf_sample/src/meters.rs`); Morrowind's wear and charge do not.
- **Loot lists** (`sf_rpg/src/loot.rs`, `sf.rpg.loot`; spec rpg.md "Loot lists"): weighted, nested lists with conditions, checked at load, drawn from a
  seed. The sample's chest and dead creatures are filled from them (`sf_sample/src/search.rs`); Morrowind's levelled lists still run on `mw_rpg/src/levelled.rs`.
- **A bark through a wall** carries `barks.occluded_mul` of `barks.range_m`: the queue asks its host (`BarkHost::muffled`, `superfargoth/crates/sf_rpg/src/barks/mod.rs`). Morrowind sets 1 (no change) until it was heard. The sample's host is `superfargoth/crates/sf_sample/src/shouts.rs`.
- **Dialogue rules and barks** (`sf_rpg::rules`, `sf_rpg::barks`; spec dialogue-rules.md): a rule DB queried by
  concept (`RuleDb::select`), `DialogueMemory` (once, cooldown, recency, `memory.*`; save `sf/dialogue` v1) and the
  `BarkQueue` (cues in, TTL, urgency order, dedupe, gates, cap + pre-empt, query budget, `BarkLine` out; `run` in
  `barks/mod.rs`). Morrowind INFOs compile onto it at load (`mw_rpg::rules`, `MwDialogue::rules`; equal to `accepts`
  on the install). Since DQ-24b the game's dialogue session, topic list, link learning and refusals pick through it (`mw_rpg::MwRuleDialogue`, the `DialogueRules::select` hooks).
  Voice barks (DQ-25b): the RPG host runs the queue on the fixed tick (`mw_rpg_bevy::dialogue::barks`; `BarkCue`
  messages in, every cue with `event.choice = 0` as OpenMW's `say`; the walkers' Hello asks as a `bark.greet` cue
  answered that tick), facts from its own view, then per line the subtitle toast, the INFO result script as the
  speaker and `BarkLine`/`BarkCut` out; `mw_audio_bevy::voices` (dev) turns idle chatter and `SayVoice` into cues and
  plays lines (`BarkPresenter`; it reports ends with `BarkQueue::finished`). A crime's witnesses cue
  through `sf_crime_bevy/src/say.rs`; nobody flees yet, so nobody sends a combat flight cue (AI37).
  Exchanges (DQ-45a, `sf_rpg::exchange`, spec dialogue-exchanges.md): a `ChatCue { a, b, concept }` starts a two-NPC
  chain of `chat.*` queries through `then` (`Listener` swaps roles), paced on the host from `LineTiming`; each line holds
  its speaker in the `BarkQueue` (`hold`; an urgent bark cuts it, `BarkTick.cut_held`, then `ExchangeRunner::cancel`).
  Each line lists who hears it (`ExchangeLine.heard`: players within `exchanges.hear_m` of its speaker, x `occluded_mul`
  without line of sight; `event.overheard` in the query); a heard line a criterion reads (`RuleDb::heard_read`) or that
  teaches is remembered as `memory.player.heard.<rule>` (`DialogueMemory::record_heard`) and its `DialogueEffect::Learn`
  goes out once per player (`ExchangeTick.learned`; the game maps `Learn` to AddTopic). The game runs it in
  `mw_rpg_bevy/src/dialogue/exchanges.rs` (`FixedUpdate` after the barks; hearing ray on the physics probe at
  `mw.exchanges.ear_height_m`; lines as "Name: line" toasts for a hearing player); content `bevyrrowind/base/dialogue/chat.ron`;
  nothing sends `ChatCue` yet but the talk lab's `0` key (AI42/AI42b will).
  Walking talks (DQ-46a, `sf_rpg::walk`): a session in `SessionMode::Walking` plays its own `walk.*` rule chain
  (`DialogueSession::open_walking`, then `walk_tick(now, dist_m, env, mem)` each host tick; lines paced by the shared
  `LinePacing`); past `pause_m` it pauses (line cut, replayed on resume within `resume_m`; a timed choice's deadline moves
  by the pause), `pause`/`resume` hold it for the host, past `dialogue.walk.end_m` or the pause timeout `walk_tick` reports
  `WalkChange::End(Left)` and the host calls `interrupt` (`ResumeRecord.next` keeps the unplayed step). Claims via
  `Conversations::claim_walking` never block saving; open talks save as `sf/walktalk` and load paused. Nothing in the game
  opens one yet (DQ-46b host, after AI38).
  Recall (DQ-49b, `sf_rpg::recall`, spec dialogue-recall.md): memory reaches rules through the `RecallSource` seam
  (`KnownView`: fact, kind, hops, conf, age, value, teller, place); `speaker.knows.<kind>[.<detail>]` is routed by
  `RuleDb::read` to `Facts::knows` with the query's `event.fact` (default `Missing`; hosts answer with `knows_fact`).
- `world.weather` (preset record id), `world.raining`, `world.night`: `Outside::fact` (`sf_rpg/src/rules/facts.rs`). The game writes it
  through `Rpg::set_outside` (`mw_exterior_bevy/src/ai_ambient.rs` `tell_the_talk`) when it changes; Morrowind's `Weather` dialogue filter
  reads the same as its index 0 to 9. `world.hour` and `world.day` are not answered.
  `once_per: fact` marks `<rule>@<fact hex>` (each deed once); rules on `talk.recall.*`/`bark.recall.*` must declare
  `voice` (`saw` adds `hops == 0`, `heard` `>= 1`); `expand`/`check_text` handle `{place}{when}{teller}{value}`. No
  `RecallSource` exists yet (DQ-49a after AI13). Flow (DQ-50): `recall::pick` tries the speaker's facts best first
  (at most `dialogue.recall.max_candidates`, first winner fires and starts the meeting cap `dialogue.recall.gap_s`);
  `recall::greeting` lets recall replace only a plain greeting (`RuleDb::yields_to_recall`: quest, crime and functional
  greetings stay); `DialogueSession::open_recall` expands the text; `BarkQueue::run_with_recall` tries
  `bark.recall.<kind>` on a `bark.greet` cue inside the bark budget (`BarkLine.recall`). The game does not call them yet.
  Interrupts (DQ-31a, `sf_rpg::interrupt::interrupt`): ends the session, releases the claim, keeps a `ResumeRecord`
  (last `dialogue.resume.history_lines` lines for `dialogue.resume.window_s`; the greeting then gets `event.resumed`)
  and returns `Interrupted` plus a `talk.interrupted` cue (`event.reason`; none for `Left` or a self-started fight,
  whose last line finishes as a bark). `Conversations::blocks_save` is the save gate. No game trigger calls it yet
  (DQ-31c); the walk-away close (BG-49) still settles as Back. Timed choices (DQ-31b): `offer_choices_timed` with a
  `Deadline`; the host's `DialogueSession::expire(now)` picks the default on `at_tick` (no content uses it yet).
  Quick replies (DQ-39a, `sf_rpg::replies`, spec quick-replies.md): `BarkLine.replies` carries the rule's set (else
  the host's attach query `replies.<concept>`); `ReplyOffers::offer` opens one timed offer per player (`Ranked` on
  `reply.<set>`), `pick` fires memory (the option and the attach rule, so an unanswered offer comes back with the next
  greeting; `dialogue.replies.gap_s` still holds it) and returns the outcome cue (`event.reply`, push with `BarkQueue::push_later`)
  or `open_talk`, `tick` (before the tick's picks) ends ignored/cancelled offers, a speaker's who now fights the player too
  (`ReplyHost::hostile`, BG-377); every end is a `ReplyResolved`. Morrowind host (DQ-39c):
  `mw_rpg_bevy::dialogue::replies` on the fixed tick after the bark queue, pack data `bevyrrowind/base/dialogue/replies.ron`
  (guard and common sets on greetings, compiled with the INFOs), keys `1`-`4` / D-pad in context `quick_replies`.
  `barks::BarkWorld` (barks, replies, exchanges, the lab's voice buttons) leaves the `PlayerAvatar` out: it is a character too.
  Follow-up cues (`BarkCue.follow_up`: `then`, reply answers) skip the speaker's gaps and wait for a busy speaker.
  Gated options (DQ-41a, `sf_rpg::options`, spec dialogue-checks.md): a shown line's set comes from the adapter's
  `DialogueRules::option_set` (`options::line_set`: the rule's `Response.options`, else attach `options.<concept>`);
  `DialogueSession::options(env)` lists `option.<set>` `Ranked` with `OptionState` (`requires` unmet -> `Locked` with
  `Req` have/need, or `Hidden` under `lock: Hide`); non-modal beside the topics, dropped by an ask or script choices;
  `pick_option` refuses locked and answers through the rule's `then` (`event.choice`), returning rules to fire.
  Criteria compare two facts with `Test::CmpFact` (`"<key> > @<key>"`).
  Checks (DQ-41b, `sf_rpg::checks`): an option's `check` names a `CheckDb` record (stat key, dc, `Roll`/`Score`,
  retry); the adapter's `CheckRules` resolves it (`D20Rules` default), `odds` counts the faces the same `pass` accepts,
  the roll is seeded without the tick (player key, speaker key, check id, attempt), and `resolve` records the try in
  the player's dialogue memory per speaker (`check.<id>.<speaker>.*`, fixed point). `checks::lock` makes a passed
  check's option leave the list and a failed one `Locked { failed }` until its retry rule reopens it.
  Outcomes (DQ-41c): picking a check option returns `OptionPicked.check`; the host runs `checks::resolve`, then
  `DialogueSession::answer_check` answers through `check.<id>.pass/.fail` (`event.margin`). An answering rule's
  `effects` (`DialogueEffect`: disposition, stat, fact, gold, topic, item: a negative count takes, quest stage) follow its line as `DialogueOutput::Effect` for the host
  to apply. After an NPC line the host calls `options::passives` for the player's skill interjections
  (`passive.<concept>`, at most `dialogue.passive.max`), shown as `DialogueOutput::Interjection`.
  Window (DQ-42): the host turns `options()` into `sf_rpg_ui::option_row`s (`[Persuasion 35/40]`, `[Failed]`,
  `[Persuasion: Likely 70%]`, `[One chance]`) and hands them to `DialogueView::set_options`; the window numbers them
  after any choices (keys 1-9), greys locked ones, and a pick sends `DialogueRequest::PickOption(value)` for the host's
  `pick_option`. Interjections land in the scrollback as `SKILL - text`.
  Morrowind host (DQ-42b, `mw_rpg::checks`, `mw_rpg_bevy/src/dialogue/checks.rs`): pack rules, checks and line text
  (`bevyrrowind/base/dialogue/replies.ron` + `checks.ron`, one `DialoguePack`) compile beside the INFOs; `player.stat.<id>` reads the
  `Pc<Attribute>`/`Pc<Skill>` filter function (unknown ids refused at load); pack `Roll` checks are percentile
  (`MwSkillCheckRules`: 50 % at `dc`, `mw.check.percent_per_point`). `host_dialogue` routes `PickOption` to
  `Rpg::pick_option` and calls `Rpg::options_tick` each frame (passives of new lines, option rows from the shared
  `DialogueMemory`) and `Rpg::refresh_actions` (the Persuasion odds follow the sheet); answer and reply effects apply as result-script ops. Showcase: Arrille's greeting and "latest
  rumors" (talk lab, check DJ-11). Persuasion (DQ-43a): the Persuasion submenu prefixes each attempt with its exact
  odds, `[62%] Admire` (`mw_rpg::persuasion_odds`: the passing rolls of the same `persuasion_change` that resolves it,
  via `MwPersuasionRules: CheckRules`); `Rpg::show_persuasion_odds` is the Classic switch (on until a rules preset).
  `Rpg::standing` is what the window shows of an NPC's disposition (none for a creature), set by `refresh_actions` too.
  Look (DQ-43b): `player.look.attire` (0-100) = mean over body zones of the outermost worn item's look value
  (`sf_rpg::look`, adapter `LookRules`); Morrowind's `MwLookRules` maps armour/clothing records to head, torso, legs,
  feet, hands (robe over armour over clothing; log of gold value, `mw.look.attire_full_gold`); `View::look` reads the
  loadout, the `player` record's outfit while nothing is worn. `player.look.bloody/groomed` read `Missing`.
- **Cover for fighters that shoot** (`superfargoth/crates/sf_ai/src/cover.rs`, host `superfargoth/crates/sf_ai_bevy/src/cover.rs`): a fighter with a
  `Launcher` and a style (`AiUsesCover`, records `sf.ai.cover`) searches a place on the navmesh, runs there, hides, steps out to shoot, leaves when found
  out. Off (`ai.cover.enabled`); the game names styles by NPC or class (`mw_walkers_bevy/src/relations.rs` `name_covers`, `records/cover.ron`; a level actor's `cover:` wins). One that loses its foe (`Search`) comes out to look, then lets its place go and searches. Spec `superfargoth/docs/specs/ranged-cover.md`.
- **View-models** (`sf_rpg_ui`): dialogue window, journal, trade, service list, quick-reply panel (`ReplyPanel`:
  rows, bar, press = `ReplyCommand`, confirm/fade/close; DQ-39b); screens never read `sf_rpg`. Widgets
  live in `sf_ui_screens` (see ui-and-menus); the reply panel (DQ-39d) is `sf_ui_screens::replies` under the HUD
  root, fed `ReplyPanelView` by `mw_rpg_bevy::dialogue::reply_panel`. Test level `talk-lab` (scene `level-talk-lab`).
- **Stats** (`sf_stats`): `StatTable` (content defines stats), `Sheet`, `StatOp` run by pure `apply`/`tick`
  (`ops.rs:158`, `:187`); layered source-tracked modifiers, never mutate-and-undo. Content rules: `DerivedModel`,
  `SkillUseModel`, `LevelingModel`. `sf_stats_bevy` schedules it (`Stats` component, owner by `StatOwner`, no
  `Entity` in saves).
- **Morrowind RPG** (`mw_rpg`, Bevy-free, ported from OpenMW): dialogue DB from DIAL/INFO, filters and text macros
  (`MwDialogueRules`), result scripts (`MwResults`, `runner.rs:113`), barter, disposition, persuasion, training,
  repair, services, equip slots. One store per NPC (`RpgState::inventories`), seeded from its record by whoever comes first, barter,
  a script or a search (`mw_rpg_bevy/src/body_loot.rs` `body_store`): levelled lists rolled, worn things and the best weapon equipped
  and so not for sale, restocking piles marked (`ATTR_RESTOCK`; what leaves the pile drops the mark). `mw_stats`: stat table from attributes and SKIL, GMST, sheet init, `openmw_rules`, faction
  ranks.
- **In the game** (`mw_rpg_bevy`): `dialogue::add` (`exterior.rs:316`): `Rpg` resource is the `MwView`/`MwWorld`
  over live state; E activates the focused NPC, an unhandled activation opens dialogue; `J` toggles the journal
  (day headings: calendar date and day count, `Rpg::day_heading`, `dialogue/words.rs`; other words or another calendar raise `Rpg::labels_version`,
  or an open journal keeps the old ones; in the hands: [ui-and-menus](ui-and-menus.md) "The journal in the hands").
  The window closes when player and speaker are over `dialogue.interrupt.leave_range_m` (6 m) apart or the speaker
  is gone (`dialogue/walk_away.rs`, BG-49). Any Menu or Modal screen (a message box too) pauses the player's controls
  and frees the cursor (`menu_open`, `pause_player`; BG-46).
  List services (training, travel, spells, repair) share `dialogue/service_list_screen.rs`: `MwServiceRules::entries` lists, a
  press re-checks the row (`buy_entry`; gone or changed = refused, no gold) and `apply_service_effects` applies it at once.
  Repair: damaged weapons and armour of the player, whole = no `mw.health` attribute. A purchase sends the feel action
  `service.bought` with the service's name (`mw.repair`, ...); a `ui.feel` row `service.bought.<name>` gives it a sound. Spells (`mw_rpg/src/spell_sale.rs`): the
  castable ones of the seller's book and record the player lacks, no race powers; an autocalc seller's are computed
  (`mw_effects::auto_npc_spells`, learned in `attach_actor_stats`). A bought one waits in `Rpg::paid_spells`, known to the
  lists, until the fixed tick puts it in the book (`services::teach_spells`).
  Merchant stock (`dialogue/shop_stock.rs` `seed_store`, by `Rpg::npc_store`): an actor's store is filled once, at the first
  service opened or script item change, then saved and never refilled; a negative count is a restocking stack (`mw.restock`,
  sold without running out, the mark never leaves the shop: `inventory::move_stack`). Levelled lists roll by the actor's
  key and the player's level then, except one the look took something worn or held from: that gives the look's own pick
  (`LevelledSeed::BY_RECORD`). Worn and held pieces are equipped, so not for sale; a search of the body opens the same store.
  `stats::add` (`exterior.rs:318`): player sheet on its own entity, NPC/creature sheets attached on spawn,
  write-back on unload. `inventory`, `inventory_ui`, `item_use` (potions), `effects`, `cast` (spells; a successful player spell cast trains its school, `spell_skill_uses`; a harmful effect landing on another actor is an `AiDamaged` blamed on the caster, `cast/harm.rs`; a dead caster is refused).
- **Magic as files, off in the game** (`magic.words.enabled`; the host's half: `mw_rpg_bevy/src/cast/words.rs`, tables: `read_words` in
  `mw_rpg_bevy/src/effects.rs`, content: `base/records/magic_words.ron`; `superfargoth/docs/specs/magic.md` M1; `sf_effects/src/data.rs`): records
  `sf.effects.effect`, `.word`, `.spell`; `MagicTables::build` reads them, leaves bad ones out and names them (`MagicIssue`).
  How it is cast can be a word too (`Word::Casts`, behind the first word). `SpellDraft` (`sf_effects/src/draft.rs`) puts a sentence together word by word: what fits next and why not
  (`SentenceError`), what each word costs; no window uses it yet.
  Every landing asks the target's own sheet (`EffectEnv::sheet`, as it stood before the tick's ops) for the stats that resist or weaken the effect
  (`resist_rule`, `sf_effects/src/standard.rs`): resistance ends at 100, a weakness has no end; without a magnitude it is all or nothing. Abilities ignore it.
  A spell is a sentence of words that `compile` (`sf_effects/src/words.rs`) makes into `SourceDef`s; limits `magic.words.*`
  (`WordLimits`). Tags: `EffectDef::grants` and `Effects::tags`, asked by `has_tag`; `needs` asks them at the landing
  (`sf_effects/src/facts.rs`). `run_casts` and
  `run_triggers` (`sf_effects_bevy/src/magic.rs`) stand around `run_commands`: a `CastCommand` drives the casting clock (`run_cast`, `sf_effects/src/casting.rs:141`),
  which says what it did in `CastStepMessage`; only `run_casts` starts one and lists it in `ActiveCasts`, and it runs only for a command or a
  listed clock (so do the host's `gone` and `aim`; its `report_blows` waits for a blow, `let_go` for a held button); triggers (`fire`, `sf_effects/src/trigger.rs:152`) answer `TriggerFactMessage`s and landings with
  `EffectOp::Release` on the next tick, within `magic.trigger.*`. The dead answer nothing but their death; a load drops both waiting messages (`mw_saves_bevy` `forget_commands`).
- **The world reacts** (off: `magic.world.enabled`; the records: `bevyrrowind/base/records/world_reacts.ron`, scene `level-world-reacts`; `sf_effects/src/world.rs`, `sf_reactions_bevy/src/lib.rs`; magic.md "The world reacts"): records
  say which lasting states (`sf.effects.state`) things, ground patches and bodies carry and what meets what (`sf.effects.reaction`). A `Stimulus`
  meets every `Reacts` near it; only carriers whose states end, give off or pulse are ticked; slippery patches set `MoverParams::grip`, slowing states `MoverParams::pace`. Who is in the world's water (`Bathed`, from the swim rule) is met by `place.water`.
  Grass burns: the host says what grows at a point (`Turf`, `sf_reactions_bevy/src/turf.rs`), and what arrives there makes cells of a lattice that carry
  states, up to `magic.world.turf_cells_max`; `sf_groundcover_bevy::Cleared` takes the plants with a model out of the scorched ones (blades stay).
  Shapes that strike at once (`Shape::{Around, Cone, Beam, AtPoint}`, `sf_effects/src/data.rs`): the cast writes `StrikeField`, `sf_combat/src/field.rs` says who is in it, `land_fields` in `mw_rpg_bevy/src/cast/bolts.rs` lands it.
  The game (`mw_rpg_bevy/src/cast/world.rs`): a bolt that strikes tells its effects' tags, everyone alive with stats is `body.living`; `read_words` reads the rules;
  level objects by their `tags` and the rain: `mw_exterior_bevy/src/reacts.rs`.
- **The effect tick** (`sf_effects_bevy/src/lib.rs` `tick_sets`) goes over the characters listed in `TimedEffects` only, and not at all while
  there is none. At rest only two empty loops of the effect step run (`end_failed_holds`, `publish_requests`); the others wait for their cause. A set reaches a character by `EffectCommand` or by inserting `Effects`; written into the component otherwise it is not ticked.
- **Worn enchantments** (`mw_rpg_bevy/src/worn.rs`, switch `magic.worn.enabled`, off): each fixed tick `feed_worn` lists the
  player's equipped constant enchantments as `WornSources`; `sf_effects::worn_ops` starts and ends the difference when either side changed, so
  every way to lose an item and every load is covered. All ENCH types are mapped (`mw_effects/src/enchant.rs`), those made
  in play too (`worn::follow_records`, called by `created.rs`); living NPCs' worn items do nothing yet.
- **The dead stay dead**: an op with cause `Effect` never raises a health pool depleted before the tick's commands, or by another cause
  (`sf_stats/src/ops.rs` `apply_within`, `Life`). Death by effects is the health after all of them (`sf_stats_bevy` `apply_commands`): a fortify that ends and starts again in one tick kills nobody.
- **God mode**: console `god [on|off]` (`tgm`) keeps the player's health from falling: `KeepHealth` message, turned on the fixed tick, held by owner,
  not saved (`sf_stats_bevy/src/keep_health.rs`; `Sheet::set_keeps_health`, checked in `apply_within` and `tick`; causes `Load` and `Debug` still set it). Combat's own flag: locomotion-and-action.md.
- **Items cast by hand** (`mw_rpg_bevy/src/cast/items.rs`, switch `magic.items.enabled`, off): `PickItem` or the next-spell
  key puts a cast-on-use item (worn first) or a scroll in `Readied.item`; the cast move sends `EffectOp::UseItem`, and its
  `ItemUsed` event spends `mw.charge` on the stack or the scroll. `refill` gives charge back by the game clock. The magic
  window lists them ([ui-and-menus](ui-and-menus.md)).
- **Soul Trap** (`mw_rpg_bevy/src/cast/souls.rs`, off: `magic.souls.enabled`): a creature that dies trapped fills the smallest empty gem of the caster that is large enough (`mw_rpg/src/souls.rs`; `mw.soul` on that one piece).
- **Recharging** (`mw_rpg_bevy/src/recharge.rs`, same switch): Use on a filled gem (`item_use.rs` asks `RechargeDoor`) opens the list
  `recharge` over the bag. A chosen row is a `RechargeRequest`; the host rolls (`mw_effects::recharged`), spends the gem
  (`mw_rpg::spend_gem`), trains Enchant and answers `Recharged`. Kept gems and sounds: `base/records/soul_gems.ron`.
- **Weapons that cast when they strike** (`mw_rpg_bevy/src/cast/strikes.rs`, switch `magic.strikes.enabled`, off): each
  `HitLanded` pays the weapon's charge and lands its entries on attacker and victim one tick later (`lands`, also the door for
  arrows). A living NPC's charge is a `StrikeCharge` on its body until its corpse is searched, not saved.
- **MWScript** (`mw_script`): lexer, lenient parser, resolver; each leniency is a named `Rule`, a script with an
  Error is inert. Native interpreter `interp.rs` walks the AST over a `Host`; step-limited. A Luau emitter (`emit.rs`)
  exists, superseded (DQ-1 2026-11-25: interpreter + one game API; deletion is its own slice).
- **Uses of scripted objects** (DQ-6, 2026-12-22): `mw_rpg_bevy/src/dialogue/script_uses.rs`. A script that read
  `OnActivate` takes its object's uses over (`mw_rpg::ActivationFlags`, owned by `GlobalScripts`, not saved): the player's
  use leaves the pipeline in `ActivationSystems::Handlers`, the next fixed tick's script reads 1 once, its `Activate`
  (`GameOp::Activate`) comes back as a `ScriptActivate` before `Collect`, so locks judge it then. `ShowRestMenu` opens the
  rest screen (`rest.rs` `ask_rest`). A script outside `ACTI` with an unbound call (`mw_script::first_unbound`) keeps the
  default and is logged once; a failed script loses its flags at the end of the tick; load and restart clear everything.
- **`ForceGreeting`** (DQ-9, 2026-12-23): `Host::force_greeting` -> `GameOp::ForceGreeting` -> `ScriptUses::greetings`
  (each person once) -> `dialogue/talk_requests.rs` `greet_for_scripts`: the talk opens on the first frame without a fade,
  talk, menu or message box, at any distance, `TalkCause::Script`. One without a body whose place is in the script region
  (`ObjectLocals::in_region`) is waited for, `mw.dialogue.greeting_wait_s` at most, and holds nobody up. Dead, hidden, out
  of the region, creatures: dropped. The end of a talk drops its speaker's own entry (`end_closed_talk`): a script that
  still wants one asks again. Saved as `mw/greetings`, who is talking for a script included (saves.md). It ends when the
  two are the leave range farther apart than at its start (`walk_away.rs`). A result's own speaker greets again at once in
  the open window (`dialogue.rs` `Rpg::greet_again`); a greeting that forces itself does so once.
- **Turning and sliding objects** (DQ-7, 2026-12-23; nothing moves in the game yet): `Rotate`, `RotateWorld`, `Move`,
  `MoveWorld`, `SetAngle`, `SetAtStart` -> `Host::move_object` (`MoveCall`) -> `GameRun::move_object` -> `ScriptPose::change`
  (`mw_rpg/src/script_pose.rs`: units and unwrapped degrees, `f64`) -> `GameOp::MoveObject` with the absolute pose, only when it
  changed. `GetAngle`, `GetPos` and the starting ones -> `Host::placed`. `MwWorld::script_pose` says what scripts can move
  (`None`, the default: logged once as not implemented). `first_unbound` still names these calls, so an object whose script
  uses them keeps its default use (activators have none).
- **`Position`, `PositionCell`** (2026-12-25): `Host::place` -> `GameOp::Place` -> `Rpg::place`
  (`mw_rpg_bevy/src/dialogue/script_places.rs`): the player by the door fade (`StartTravel`), anybody else through
  `Moved` (`mw_walkers_bevy/src/hidden.rs`): out of the loaded cell, into the overlay at the new place, in there.
- **`Disable`, `Enable`, `GetDisabled`** (DQ-7, 2026-12-23): `Host::set_enabled` / `disabled` -> `GameRun::set_enabled`
  (`mw_rpg/src/api.rs`: the run reads its own writes, keyed by actor or placement, so an object and its name agree; no op
  when nothing changes; never the player or a carried item) -> `GameOp::SetEnabled` -> `Rpg::apply` sets
  `PlacementOverlay::set_disabled` at once (`Content::overlay`, the world's own through `sync_overlay`). The object's script
  runs on. A name nothing answers to is logged once: scripted references, people, creatures, containers and every base
  that a script or a line's result calls something on have one (`ScriptRefs::build`, `ObjectLocals::resolve`). A new game without character generation keeps those of its last lines and applies them once, when
  the world's overlay is there (`Rpg::skip_chargen` -> `sync_overlay`); a load before that voids them. The main menu runs that sync
  before it captures its new-game baseline (`main_menu.rs`), so New Game has them too.
  - **Live, people and things:** `Rpg::toggled` -> `mw_rpg_bevy/src/hidden.rs` -> `Toggled` of `mw_walkers_bevy/src/hidden.rs`, whose
    `settle_toggled` (`FixedLast`) makes the body agree with the overlay and keeps the id until it does. Out: fights end
    once (`ScriptFight::Stop`), `Streaming::despawn_from`, `forget_hidden` (tier 0). In: `spawn_when_ready` at the overlay's
    pose. Both wait while the cell is `in_flight`; a speaker stays until the talk is over (`HideWaits`). A forced greeting of
    a hidden person is dropped (`talk_requests.rs`). A load clears `Toggled`.
  - **Things** (`THINGS` in `mw_rpg_bevy/src/hidden.rs`, found by): items `ItemPivot`; containers and listed breakables
    `LiveRoot`; doors, lights and activators a `PlacementRoot` at identity from `RootHook` (a carried light its `ItemPivot`
    first: carried into another cell, it leaves the root behind). An open container window reads the store and stays open;
    a carried item ends the carry (`Lost`), one in flight keeps its motion in the overlay; a door returns open or shut as
    last toggled.
  - **Limits:** what is in a cell that is only Near stays in sight until it is Active (or unloads). A static the scene draws
    (a listed breakable too) goes and comes with the next load of its cell. One more class is one entry in `HiddenClasses`.
    Tests: `mw_walkers_bevy` and `mw_rpg_bevy` `src/hidden_tests.rs`.
- **Who fights the player does not chat** (BG-377, 2026-12-23): `dialogue/in_combat.rs`, a gate in `ActivationSystems::Gates`,
  refuses the player's talk use of a hostile person (`AiHostilities`; a script's `Activate` too) and shows
  `sActorInCombat`. A fight with somebody else, a pursuing guard and `ForceGreeting` pass.
- **Questions with buttons** (`MessageBox "Pull it?" "Yes" "No"`, `GetButtonPressed`; 2026-12-24): rules and state in
  `bevyrrowind/crates/mw_rpg/src/questions.rs` (`ScriptQuestions`, owned by `GlobalScripts`), the screen's side in
  `mw_rpg_bevy/src/dialogue/questions.rs`. Each asker (global, placed object, carried stack) reads the button of its own box, once;
  every other read is -1. One box per asker: the same question keeps it, another replaces it. A script that only reads hears
  the answers to dialogue results' and the console's boxes. A script with another call that does not run yet always reads -1:
  its answer is thrown away, its question kept (`ScriptQuestions::kept`) and saved, and the first tick after a load asks it again
  if the script runs whole by then (`ask_kept`). While such a script asks in every tick, its box does not come back.
  The answer moves the scripts' version, so a sleeping asker hears it in the next tick. A stopped asker's box stays, unheard.
  A load and leaving the world drop questions and boxes (`MessageBoxes::clear`); a save keeps the unanswered questions, the
  unread answers and the kept questions (`mw/questions`, saves.md), and `GlobalScripts::restore_questions` asks again after the load.
- **Global MWScripts** (DQ-4, 2026-11-25): `mw_rpg_bevy/src/dialogue/global_scripts.rs` `GlobalScripts` parses every
  SCPT once at new game, starts `main` then SSCR in record order, ticks every `FixedUpdate` through `mw_rpg::ScriptHost`
  (`script_host.rs`), applies ops with `Rpg::apply`. Saved as `mw/scripts` (`mw_saves_bevy`). `scriptid.var` reads and
  writes go through a copy in `Rpg` (`ScriptLocals`): a script id wins over an actor id (OpenMW `getMemberType`).
- **What a script tick marks as changed**: `Rpg` counts as changed after it only when an op changed what its followers read
  (`only_queued` in `dialogue/global_scripts.rs`): a new op that a screen, the bag or the gear must follow stays out of that
  list.
- **What a script tick may cost**: a run that only reads copies nothing. `GameRun::checkpoint` shares the tick's writes until one
  follows (`mw_rpg/src/api.rs`), and the bag's scripts are looked up only when a stack
  came or went (`LocalScripts::sync_stacks`). Still paid in every tick: an id copied per variable read, all loaded actors' places.
- **A script sleeps** when its last run asked for nothing, left its variables alone and read only what the version covers
  (`mw_rpg/src/script_host.rs`, "Rest"; `mw_script::InstanceHost::version`), until that version moves. `tick_global_scripts` moves it when
  somebody else changed `Rpg`; whatever writes what sleeping scripts read must mark `Rpg` (the clock's `gamehour` does not: its readers never
  sleep). A new `Host` method calls `restless`. Switch: `mw.script.rest` (on). Gauges of the
  frame's last tick: `mwscript/ran`, `mwscript/slept`. Proof: `dialogue/script_rest_tests.rs` plays both ways.
  Nobody may mark `Rpg` without a real change (`&self` where nothing is written: a `&mut self` call through `ResMut` marks it):
  `closed_windows_tests.rs`, and the whole game over a made-up install, `bevyrrowind/apps/bevyrrowind/src/quiet_scripts_tests.rs` (`--ignored`).
- **Prices in an open trade window**, the staged deal's too, follow both sheets, which do not mark `Rpg`: `host_trade` compares
  `BarterTerms` each frame and quotes again (`Rpg::requote_trade`: `TradeQuoted`, a haggled margin stays).
- **Dispositions for the Fight check** (`dialogue/fight_disposition.rs`) rest until `Rpg` or the player's standing changed; whoever was
  parked with the exterior then (`Disabled`) catches up on the first tick back.
- **Script sounds** (DQ-14): `PlaySound` plays its SOUN cue at the listener; `Say` and `StreamMusic` leave `Rpg` as
  `ScriptSay` (speaker, `sound/` path, subtitle, also a toast) and `ScriptMusic` (`music/` path) messages
  (`dialogue/script_audio.rs`); `mw_audio_bevy/src/script_sound.rs` plays them, off in the game (`audio.script.enabled`).
  `SayDone` (`dialogue/script_lines.rs`): 0 while a line of the speaker waits to be sent or audio's `ScriptLines` holds the
  speaker, else 1. OpenMW does not count a line whose file still loads; we do, or a speech would cut its own line.
- **Script messages and book texts** (OpenMW `5ce1fd46` `components/interpreter/defines.cpp`): nobody says them, so
  `^Name`, `^Race`, `^Class` are the player's and factions and ranks empty (`mw_rpg` `text.rs` `Macro::unspoken`, through
  `Rpg::text_for`). `Rpg::apply` expands a `MessageBox` when it queues it (its globals are that moment's); a book's text at
  opening (`reading.rs`). The key words (`^ActionJump`) last, from the keymap in use (`dialogue/key_words.rs`; one more word:
  a line there). Not done: key words in what people say.
- **What a script gives** (`bevyrrowind/crates/mw_rpg_bevy/src/dialogue/script_items.rs`, OpenMW `5ce1fd46`): `AddItem` of a levelled list
  adds what the list rolls at the player's level, on the player, an NPC or a chest; two in one minute roll apart. A gold pile is one coin a
  piece in `AddItem`, `RemoveItem` and `GetItemCount` (`mw_rpg::gold_as_001`), also in a fresh chest. A dialogue `Item` filter counts the id as
  written. Not seen in the same run: the count of what a list gave.
- **What a used thing's script hears** (`bevyrrowind/crates/mw_rpg_bevy/src/dialogue/item_flags.rs`, OpenMW `5ce1fd46`; every use goes through
  `item_use.rs` `apply_item_use`): the game writes two locals the script declares itself. `OnPCEquip` is 1 once the thing is put on, drunk or
  used, 0 when it comes off or makes room; a book sets `PCSkipEquip` instead, so a note's script journals on that one. A script that
  sets `PCSkipEquip` keeps the use: only `OnPCEquip` is set. The script runs at the next tick, so after a menu that stops the clock. Not heard:
  a use in the world, the last drink of a potion (gone before its script runs, as OpenMW).
  The 1 a reading sets is not the script's wish until the script has cleared it, so a note opens again in the same open bag.
- **What a dropped thing's script remembers** (`bevyrrowind/crates/mw_rpg_bevy/src/dialogue/item_memory.rs`): its locals that are not 0
  lie in the world with it, by name, as the overlay blob `mw.script_locals` of its placement, and go back into the stack the take
  makes (its own; taking a worn one off can still merge it into a like one, and a split starts at 0). A thing the world was built with hands over its placed script's locals. Lost
  still: what goes into a chest or is sold.
- **What a quest did, told** (`dialogue/notices.rs`, OpenMW `5ce1fd46`; tunable `mw.quest.notices`, off until the owner's
  look): `Rpg::apply` returns the events of a step; in a talk `Rpg::tell` writes its journal entries, then the player's items
  (what was really taken) into the log. A journal entry through `apply(None, …)` (scripts, barks, console) waits in
  `Rpg::journal_added` for `show_events`: a toast, or the log of a talk in front; a button-less `MessageBox` goes the same way. Words: `sJournalEntry`,
  `sNotifyMessage60`-`63`, else Fluent (`dialogue-item-*`, `DialogueWords::items`). Silent: a load, the new game's hand-off
  (`skip_chargen`), items moved outside a talk, a bribe, a nameless item. Off: a message is always a toast.
- **Luau** (`sf_script`, `sf_script_bevy`): one sandboxed state per mod, memory/CPU limits, fault isolation,
  timers, snapshots; `ScriptSlot` systems `Input`/`Update`/`Ui` (`sf_script_bevy/src/lib.rs`). `mw_scripts_bevy::add`
  (`exterior.rs:551`) creates contexts per mod, script handles for placements (`HANDLE_CLASSES`: statics, items, doors, lights, actors, containers, activators), and door activation.

**Repairing one's own gear** (`mw_rpg_bevy/src/self_repair.rs`; off, `self_repair.enabled`, on in scene `level-self-repair`; screen
`self_repair_screen.rs`, [ui-and-menus](ui-and-menus.md)): Use on a hammer in the bag opens a `RepairSession`; `RepairRequest` in, `RepairEvent` out, `bench` tells the tool and the damaged pieces. Rules:
`mw_rpg/src/self_repair.rs`; sounds: `base/records/self_repair.ron`. A tool's uses and a piece's condition are the same attribute,
`mw_rpg::ATTR_HEALTH`; none means whole. `Rpg::set_carried_local` tells a carried item's script what happened to it.

**Brewing** (`mw_rpg_bevy/src/alchemy.rs`; off, `alchemy.enabled`, on in scene `level-alchemy`; screen `alchemy_screen.rs`, [ui-and-menus](ui-and-menus.md)): Use on a tool in the bag (`item_use.rs`, `AlchemyDoor`)
opens an `AlchemySession`; `AlchemyRequest` in, `AlchemyEvent` out, `Brewer::plan` tells what the staged stacks would make. Staging is the engine's (`sf_crafting/src/session.rs`
`Staged`; how many go in: `sf.craft.way` `mw.alchemy` in `brewing.ron`). Rules:
`mw_crafting/src/alchemy.rs`; looks and sounds: `mw.brewing` in `base/records/brewing.ron`. An open screen stops the fixed tick, so a
roll must not be seeded by the tick alone. Skill gain lands when the tick runs again.

**Spellmaking** (`mw_rpg_bevy/src/dialogue/spellmaking.rs`; off, `spellmaking.enabled`, on in scene `level-spellmaking`; screen `dialogue/spellmaking_screen.rs`, ui-and-menus.md): the service's button (`Rpg::service_offers` hides it while off, enchanting's always) opens a session in `Rpg` (`Rpg::making`), dropped wherever the service lists are and in a fight. `SpellmakingRequest` in, `SpellmakingEvent` out; `model` and `asks` are the two ends for a screen (`sf_ui_screens::compose_screen`). Buying: refusals, record, known already, gold, then `PaidSpell` as a bought spell. Rules: `mw_crafting/src/spellmaking.rs`.

**Records made in play** (`mw_rpg_bevy/src/created.rs`): `get_or_create(world, kind, stem, &value)` returns the id of an equal record made in play, or makes `save:<stem>.<n>`; content records are never reused. They lie in a layer over the shared content (`RecordDb::over`, `superfargoth/crates/sf_records/src/lib.rs`), built again and handed out whole by `publish`: `ItemRecords`, `Rpg::records`, the focus prompt's records (`mw_player_bevy` `set_focus_records`), a fighter's weapon and armour (`set_item_records`; whoever wears an id that is another armour after a load is dressed anew), what is held and worn on the body (`mw_actors_bevy/src/held.rs` `set_items`: `MwActors::items` is replaced, its tables stay the content's and a made item's look is built from its record when asked; whoever wears or holds an id that is another item after a load is rebuilt), `LiveRecords`. A record's own `id` field is empty in the save and filled in the layer. the physics' weights (`mw_walkers_bevy` `physics::set_item_records`) too. The footsteps do not see them yet. Only `Rpg` counts as changed. A system that keeps the start's `Arc<RecordDb>` does not see them: read `ItemRecords`. A made spell (kind `created::SPELL`) is an effect source too, under its `save:` id: `effects.rs` `show_made_spells` builds `SourceTableRes` anew from the content's sources and every made spell, in the call that hands out the records, so it can be learned at once and a load has it before the characters, whose book drops a spell without a source (`sf_effects/src/save.rs`).

**Closed windows** (2026-12-24, `mw_rpg_bevy/src/window_work.rs`): the systems of recharge, brewing, self-repair, trade, the service list,
spellmaking, level up, rest and reading stand in the sets of `WindowWork`, each behind one run condition (`at_work`, `asked` or `answered` in the
window's file): session or screen there, or a message came that any of them reads (for rest also a script's `ShowRestMenu`). The module doc has the
rules for the next window. `dialogue/closed_windows_tests.rs` runs the whole crate and counts, by Bevy's last run of each system: 104 systems of the
crate run in an idle frame of `Update` (140 before), none of these 36. `reading::teach` (`FixedUpdate`) runs only while a `BookOpened` is in its
buffer. The level-up's ready check and HUD mark, `apply_pending_rest`, the dialogue chain and the shared answers still run each frame:
`docs/briefs/lane-answers/D-closed-windows.md`.

## Bevy features used
Resources, events, exclusive systems for script slots. No Bevy scripting crate.

**Gear wear (BG-395, off by default: `mw.rules.item_wear`)**: `bevyrrowind/crates/mw_rpg_bevy/src/wear.rs` `player_wear` (FixedUpdate, after
`CombatSystems::Apply`), the host player only: a landed hit costs the weapon in the hand slot `raw x fWeaponDamageMult` (at least 1), a held
blow the shield `raw`, a hurt the worn piece at the struck place `absorbed` rounded up (no creature's blow). Condition = stack attribute
`mw.health`, absent = whole. `Piece::wear` is the one place gear breaks (bashing uses it too): at 0 the piece comes off, stays in the bag,
`ItemBroke` -> toast; `item_use` refuses a broken piece until repaired. A worn piece works as well as a new one until then.
Test scene: `level-gear-wear` (WR-1).

**Skill use (S9)**: `mw_player_bevy/src/skill_use.rs` (`combat_uses`, `movement_uses`, `raise_toasts`, FixedUpdate): the player's hits, held blows, blows taken, run/swim seconds and jumps push `StatOp::UseSkill` (a blow taken trains armour only when it dealt damage); `mw_stats::OpenMwSkillUse` does progress, raise and the level tally; a raise pushes the `skill-raised` toast. Elsewhere: falls (`mw_rpg_bevy/src/fall.rs` `player_falls`: on the player body's `Land`, `sf_action` `BodyMemory::fall_height` in units into `mw_stats::fall_outcome`, OpenMW's GMST rule: health `PoolAdjust` and `Acrobatics_Fall` 1 when within acrobatics x fatigue term; knockdown not built, BG-345), spell casts (`mw_rpg_bevy::cast::spell_skill_uses`), Security from the crime host's `LockSkillUsed` (`mw_crime_bevy::security_uses`), Sneak (`mw_player_bevy/src/sneak_use.rs` `sneak_uses`, after the AI sight: OpenMW's `fSneakUseDelay` timer over observers within `fSneakUseDist`; an observer's `sf_ai` meter says noticed (band Alerted, or any recent contact of an unconcerned observer) or avoided (a contact within `skill_use.sneak_contact_s` of a concerned one below Alerted); `mw_ai::awareness_check` is not called). 

**A job played through** (`bevyrrowind/crates/mw_saves_bevy/src/job_tests.rs`): a made-up one from the first word to the pay, a save and a load into a fresh app in the middle; a second job is its records and its story over `job_tests/game.rs`.

**Who the player is**: `PlayerIdentity` (`mw_rpg_bevy/src/chargen.rs`: name, race, sex, class, birthsign, head, hair), saved with the character (`PlayerExt`, head and hair since v5). A new game takes the defaults of the flow record `sf.chargen.flow` `new_game` (`base/records/chargen.ron`, the quick start; framework half `sf_rpg/src/chargen.rs`) and builds sheet and book from them (`mw_stats::chargen_ops`, `stats.rs` `new_player`); `apply_identity` replaces the living character; console `chargen [field value]`. New Game asks first: `mw_rpg_bevy/src/chargen_screen.rs` hosts the flow on `sf_ui_screens/src/chargen_screen.rs` (`OpenChargen` → `ChargenConfirmed`; the preview is `stats::preview`, the same start code; the flow's `skip` turns it off). No flow, an unknown id, or an older save: the `player` record. The body and the talk follow it: `chargen.rs` `show_identity` writes `CharacterState::person` on the avatar (`mw_actors` `person`: that race and sex with the picked head and hair, one it does not have being the first of `mw_actors::looks`; the open screen shows its picks on a figure of its own, `mw_rpg_bevy/src/chargen_figure.rs`: a recipe on a `sf_stage_bevy` stage, framed by the `inv.framing` slots `chargen_<step>` and `chargen`, gone with the screen; the living body changes on confirm; skeleton, first-person arms and height come from the race) and `Rpg::set_player_identity` gives dialogue the name, race, class and sex.
A class of the player's own is a `CLAS` record made in play: `mw_rpg_bevy/src/chargen_made.rs` `become_new` makes it when the character is taken; before that it is the pick `draft:class`, seen
only through `with_class`. The save loads it (`sf/records`) before the player who names it. Its id starts again with each game, so `created.rs` `show` also writes the talk's copy of the player again.

**Level-up (BG-340)**: `mw_rpg_bevy/src/level_up.rs`. `LevelUpState` reads ready from the player's sheet each frame (`LevelingModel::ready`); the offer rule `sf_rpg::level_up` (`LevelOfferRule`) says where it is taken: tunables `level.offer.menu` (on), `level.offer.sleep`, `level.offer.wait` (off; sleep on + menu off = OpenMW) and `level.cue` (quiet mark + one toast), base mod values in `base/records/tunables.ron`. `LevelUpAsk` (menu, `RestEnded` Slept/Waited, `OfferTrigger::Asked` from any system) becomes `LevelUpOffered` when the rule allows; the screen's Confirm sends `LevelUpChosen` -> `StatOp::LevelUp` (Morrowind's 3 picks, x2-x5 by tally). `fill_tally` is the scene panel's debug fill. Spec `superfargoth/docs/specs/stats.md` "Level-up offer".

## Switches and counters
No `--off` part. Unknown MWScript functions are reported once per session by `MwResults`.

## Known limits
Global and object (local) scripts run on `FixedUpdate` (`dialogue/global_scripts.rs`); unbound functions are reported
once and read 0. Deaths (DQ-12): `mw_walkers_bevy/src/deaths.rs` sends `sf_character_bevy::death::CharacterDied` once per
kept death, `count_deaths` (`dialogue.rs`) fills `RpgState::deaths`, read by the `Dead` filter, `GetDeadCount` and
`OnDeath` (1 on its first read, then 0), saved as `mw/deaths`; `OnMurder` and `OnKnockout` are not bound. `TalkedToPc` reads `RpgState::talked` (`mw/talked`): 0 through
the first talk, 1 from its end or a second greeting on. Moment and
place (`mw_script` `WorldRead`): `MenuMode` (a talk or message box; pausing screens stop the scripts), `GetSecondsPassed` (the fixed step), `CellChanged`,
`GetPCCell`, `GetDistance` (actors where they stand now, `set_actor_places`). Step limit is the tunable's default, not the store's. The guards' `PayFine`/`PayFineThief`/`GoToJail`
and `ShowMap` leave the RPG host as messages (`dialogue/crime_hooks.rs`, DQ-15b: `MwCrimeScriptCall`, `JailDue` once
the player closes the window after `GoToJail`, `ShowMapRequest`; `JailStatus` in); `mw_crime_bevy` settles the
crime calls (`arrest.rs`) and the map marks the places (`map_ui.rs`). The arrest globals (`PCHasCrimeGold`...) are written before each greeting and after each step.
The window's life is the engine's (`sf_ui_screens/src/talk_host.rs`): `OpenTalk` (the game's `ActiveTalk`), `TalkWindow::answer` (in `host_dialogue`), `TalkEnd::settle` (in `end_closed_talk`: once, whoever closed it),
`OptionSettings` and `MemorySettings` (the live `dialogue.options.max`, `dialogue.passive.max`, `dialogue.memory.*`, `dialogue.recency_window_s`). The sample uses the same (`sf_sample/src/talk.rs`).
Other systems open a conversation with `sf_rpg::talk::TalkRequest` (DQ-15c, `dialogue/talk_requests.rs`: crime's arrest
uses `TalkCause::Arrest`; the guard's ordinary greeting selection is the arrest screen) and hear its end, or an at-once
refusal, as `TalkClosed`; crime sends one for every arrest that opens (LW14c, `mw_crime_bevy` `arrest_talks`). The speaker of an arrest talk reads the `Alarmed`
filter as 1 (the guards' pursuit lines, full fine); elsewhere `Alarmed` is still unhandled (neutral 0). Luau beyond L3 is `[p]` (ROADMAP). Crime, crafting and services have adapter
specs; check each ROADMAP line for status before relying on them.

## Crime host (`sf_crime_bevy`)
At rest neither half runs: one condition per stage (`sf_crime_bevy/src/rest.rs`) and per adapter group
(`mw_crime_bevy/src/rest.rs`). A new system goes in the group whose condition is true whenever it has work.
`CrimeHostPlugin` (`superfargoth/crates/sf_crime_bevy/src/host.rs`, LW6) holds lock and trap state per placement
(`ObjectLaws`: adapter base + changed overlay) and each player's `StolenLedger`. Its `lock_gate` runs in
`ActivationSystems::Gates`: a held key opens and disarms, a locked object refuses `locked`, a trap refuses `trap_sprung`
and fires once. On the fixed tick it applies the gate's changes, `Bashed` blows as force, `LockRequest` (force, Open and
Lock spells), script and scheduled `CrimeCommand::{Lock, Unlock}` (a level-less Lock: the adapter's `script_lock_level`,
Morrowind 100; shop night locks are edges of these, crime-locks.md "Scheduled locks"), and the game's `ItemTaken` / `HeldChanged` / `StolenConfiscated`,
and files trespass, vandalism and theft as `OffenceAttempted` (judged by the game: "Witnesses" below). It mirrors `locked` and
`trapped` into `InteractionStateTags`. Saves: `sf/crime` (`crime_save`/`crime_load`, LW7) holds each player's law, who
fights them for its sake (v2, `CrimePursuits`: a pardon ends those fights after a load too) and the sparse overlay of changed locks, traps and ownership (an entry without a content base, a spilled piece, stands on its own after a load). In the game (LW-WIRE, `mw_crime_bevy::add`, called from
`mw_exterior_bevy` after the inventory): every CELL ref's owner, lock and trap (`mw_crime::RefLaw`) fills `ObjectLaws` at
load; `sync_view` keeps `CrimeView` current (the host player from `PlayerCharacter` + its `ActionBody`, held keys, ranks in
owning factions, nonzero lifting globals, `stolen_goods` chests, the day from `Rpg::game_time`); `mw_rpg_bevy`'s take paths
(`apply_takes`, the container window's moves and Take all; one `take_verdict` decides the theft and says it before: the prompt, the
window through `mw_crime_bevy` `say_owned`, a book page's Take) write `inventory::ItemsTaken`, forwarded as `ItemTaken` (a container's
contents come from its placement, `TakenSource::of_store`: no owner on record = free; a searched body's from its actor); and
the barter trade path asks `Rpg::stolen_vet` (`mw_rpg::StolenVet`, a ledger snapshot published on change) at Accept. A refusal keeps the window and its offer, a confiscation closes it (`DealVeto::closes`); `tell_vetoes` (`trade_screen.rs`) shows the reason (`crime-stolen-*` in the .ftl). A fence is an `sf.crime.fence` record (`sf_crime/src/stolen.rs`; `npc:`, `class:` or `faction:` id, the first with a row decides; shipped suggestion `fences.ron`) and counts only while `crime.fence.enabled` is on (default off): it buys hot pieces at the row's `price`, else `crime.fence.fresh_price_mult`, honest copies first at the full price. Quote and veto count the same pieces (`hot_pieces`, `sale_price`; seam `StolenVet::price`). The robbed one still takes its own back.
`mw_saves_bevy` registers `sf/crime`. A vetoed Accept writes `dialogue::SaleVetoed`; on the confiscation label
`mw_crime_bevy::confiscate_vetoed` moves the victim's pieces to the merchant's store and writes `StolenConfiscated` (theft
against the merchant). A settled deal writes `dialogue::GoodsSold` (each item sold, held before): Modern only, `forget_sold` takes the hot ones out of the ledger, so an honest piece bought in the same deal is not stolen. Modern only, `reconcile_held` writes `HeldChanged` each tick for any ledger item the inventory holds
fewer of (sale, drop, use, script removal alike; LW-WIRE2). Morrowind's pick and probe rules are `mw_crime::MwLockRules`
(`locks.rs`, A5: `pickLock`/`probeTrap` terms and chances over the Security stats, the framework's tiers and hp); the game does not plug them in yet (LW11a part 3).
Pick and probe sessions (`sf_crime_bevy/src/challenge.rs`, LW11a): a `LockRequest` `Pick`/`Probe` opens one session per
object (another player: `Busy`; `impossible`: `Impossible`; no lock or trap: `Failed`; all free) with the tool and stats in
`CrimeView::tools`, files trespass once, picks the slot's kind from `ChallengeKinds` (a kind whose solver or view is
missing falls back, ending in `roll`), and steps it once per fixed tick from `ChallengeInputSent`; `ChallengeLeave`
aborts free. Wear and jams go out as `ToolWorn` for the game to apply; success unlocks or disarms with `LockSkillUsed`.
The roll's chance is the rules' under `RollMode::Auto` (`lock.auto_min_chance`); seed per (object, level).

Reports and bounty (`sf_crime_bevy/src/reports.rs`, LW9a): the game assesses each `OffenceAttempted` in
`CrimeHostSystems::Assess` (its `WitnessQuery` and rules) into `OffenceAssessed`; the host opens a `CrimeId` in the crime's
jurisdiction, files one `Report` per reporter (`ReportFiled`, for AI22's walk), advances them on `ReportUpdate` (walk
started/arrived, reporter died/downed), `LawCommand::StopReport` and the `crime.report.timeout_s` tick (Modern cancels,
Classic delivers), and on delivery charges once per crime in the report's jurisdiction from `CrimeView::bounties`:
`LawEffect(SetBounty)` for the game's stat, `OffenceCommitted` the first time; `Description` reports hold their sum until
`LawCommand::Identify`, `LawCommand::Pardon` pardons every id so far. Ledgers and open reports are saved in `sf/crime`.

Witnesses in the game (`mw_crime_bevy/src/witness.rs`; switch `crime.witness.enabled`): `mark_people` puts `MwPerson` on spawned
NPCs and `LawEnforcer` on guards; `file_violence` files one assault per fight from `AiDamaged` (none when the NPC was hostile
first) and a murder at `Dead`; `assess_offences` (`AiWitnesses` + `mw_assess`) writes `OffenceAssessed` and a `crime: assessed`
line; `tell_bounty` toasts. The framework acts on it (`sf_crime_bevy/src/pursuit.rs`): `Fight` = an `AiHostilities` entry
(`Host`), `Pursue` or a wanted player in sight = a guard's chase (`Investigate` directive of origin `crime.pursuit`, `AiHurry` pace; not saved: a load drops the directive and the guard notices again). Within
`crime.pursuit.reach_m` (2) he stops and turns to the player (`AiStandBefore`, carried out by `sf_people_bevy` `directive_drive.rs`; followed again after `crime.pursuit.slack_m` 1 more), and once he
looks within `crime.pursuit.face_deg` (45) of them `Warn` or
`ArrestRequest::Confront` (it can notice whom its own law wants sooner: `seek_wanted` writes the AI's `AiSeeks`, BG-378; `ai.awareness.sought_alertness`, 1 in the game until its look, which also leaves nobody marked); a resisted arrest or kill on sight = the guards fight. A `Pardon`, and an arrest
for as long as it is open, calm everyone the crime made fight (BG-383); a dead player leaves `CrimeView`, so nobody charges or
arrests it and an open arrest is dismissed. A non-guard's
report arrives `crime.report.arrive_s` (20 s) after the crime unless it died, knocked down or not (scaffold, `pursuit.rs` `carry_reports`). With the
switch `crime.report.walk` (off until its look; on in `level-ai`) it walks its report (`sf_crime_bevy/src/walk_report.rs`, BG-381): one witness per crime, to the nearest awake guard in its worldspace, else
(indoors) to a door (`ReportExits`, from `NavWorldGraph` in `mirror_exits`); the next takes over when it is stopped; killed or
`KnockedDown` = no report; fighting, running away (`AiFlight`), `Held` or ordered by a script = later; the player gone = `crime.report.away_s`. Log:
`crime: report N is ...`. An NPC of Alarm 100 mostly attacks a thief instead (`fFightStealing` x value, OpenMW's rule). A witness whose `Response::say` names a
concept cues it at `Reaction` with `event.offence` (`sf_crime_bevy/src/say.rs`; Morrowind's are `bark.thief`, `bark.intruder`, the
ids its Voice topics compile to). Not applied: disposition.

The crime record (LW17, `sf_rpg_ui::crime_record`) turns a `PlayerLaw` and the game's bounty per jurisdiction into
`BountyRow`s and per-crime `CrimeRow`s (offence, item, place, reporters, charged/held/paid) for the stats screen and the
journal; no screen binds them yet.

Bounty in Bevyrrowind (`mw_crime_bevy/src/bounty.rs`, LW9b): Modern keeps one `bounty.<id>` counter per jurisdiction on the
player's sheet (appended to the stat table); `bounty`, which dialogue and scripts read (`PcCrimeLevel`), mirrors the current
jurisdiction's (the one at the player's place): a script's write lands in the current counter, a move shows the new place's.
`sync_bounties` fills `CrimeView::bounties` before the reports; `apply_law_effects` writes `LawEffect(SetBounty)` back as
`CounterSet` (log `crime: bounty <id> = <v>`). Classic: `bounty` only. Rules: `mw_offence_table`, Modern timeout cancels.

Concern (`sf_crime_bevy/src/concern.rs`, LW-AI1): after the reports the host marks a player as concerning every observer
while wanted in its current jurisdiction (`crime.concern.wanted_from`) or for `crime.concern.offending_s` after a seen
offence (`CrimeConcerns`, `ConcernChanged`, `JurisdictionEntered`). `mw_crime_bevy::concern::mirror_concern::<M>` puts the
AI's marker (`AiConcerning`) on `PlayerBody`; log `crime: concern ... on/off`.

Arrest (`sf_crime_bevy/src/arrest.rs`, LW14a): `CrimeHostSystems::Arrest` after the reports. `LawQuery::stance(player,
guard, jurisdiction, wanted_known)` is AI29's read: the ladder over the guard's own jurisdiction's bounty (a record in
`CrimeJurisdictions`, else the default from `crime.law.*`), kill on sight only with a murder on that ledger, then the guard's
warning (`crime.law.warn_window_s`, then `Arrest`). The game has no warning step: `crime.law.arrest_from` is 1 in `base/records/tunables.ron` (engine 40, BG-624). `ArrestRequest::{Warn, Confront, Surrender, Choose, Dismiss}` drive one
session per player, and a session claims its guard (another player's request to it is `Busy`, LW-COOP); `ArrestEvent` reports each step, and a settled option's effects (gold, bounty 0, confiscation, pardon,
holster, heat, the guard's fight, the sentence) go out as `LawEffect`. In Bevyrrowind (`mw_crime_bevy/src/arrest.rs`, LW14b)
the jurisdictions are Morrowind's records, the guards' `PayFine` / `PayFineThief` / `GoToJail` (`MwCrimeScriptCall`) settle
the open arrest, `TakeGold` removes `gold_001` and `Confiscate` moves the stolen pieces into the prison's `stolen_goods`
chest (locked at 50); holster, heat and the fight are logged (`crime: arrest ...`) until their rows. The jail
(`mw_crime_bevy/src/jail.rs`): the marker, a scene of `crime.jail.scene_s`, then the days pass; a sentence in a save begins again at every load of it,
also in the middle of another stay, and a load without one ends the stay. An opened
arrest asks the dialogue for the guard's talk; closing it unsettled resists, a talk that could not open dismisses (LW14c).
Nothing sends `Confront`/`Warn` yet: AI29 does, after the AI merge.

Bounty decay (`sf_crime_bevy/src/decay.rs`, LW5d): after the arrests, each game day passed (`CrimeView::day`) lowers every
bounty by its jurisdiction's `decay_per_day`, never under `murder_floor` with a murder on that ledger, as `LawEffect(SetBounty)`.
The default jurisdiction and Morrowind's Modern ones read `crime.law.decay_per_day` (10) and `murder_floor` (1000); Classic has
none. The clock is not saved: the first day seen, an earlier day or a load only restart it.

Jail (`sf_crime_bevy/src/jail.rs`, LW15a): `CrimeSentences` holds each started sentence (`in_jail`) until the game sends
`JailRequest::Begin { player, place }`; after `crime.jail.scene_s` (12 s, fixed ticks) the sentence is served: the days pass
(`AdvanceTime`, solo) or are credited (`CreditDays`, co-op), `CrimeJurisdictions::jail` rules apply (default a `Jailed` fact),
`MoveTo` the release place, `SentenceServed`. An unserved sentence is saved and waits for a new `Begin` after a load.
In Bevyrrowind (`mw_crime_bevy/src/jail.rs`, LW15b) the guard's `GoToJail` closes its window (`JailDue`), the door fade takes the
player to the jurisdiction's closest `prisonmarker` (jail and release), the days pass as a sleep (`StatOp::Rest` +
`Rpg::pass_time`; Classic loses one random skill level a day) and `GetPCInJail` clears; a loaded sentence begins again at once.

## Specs
`superfargoth/docs/specs/rpg.md`, `stats.md`, `scripting.md`, `rule-hooks.md`, `services.md`, `crime.md`;
`bevyrrowind/docs/specs/rpg-adapter.md`, `stats-adapter.md`, `scripting-adapter.md`, `services-adapter.md`.

**Locks (LW11a, 2026-12-22):** hold a pick or probe, use the `pick` / `probe` verb (`bevyrrowind/base/records/interaction.ron`): `UseApproved` -> `LockRequest` (`superfargoth/crates/sf_crime_bevy/src/challenge.rs`) -> a session of the slot's challenge kind (`roll`; with `lock.by_hand` on, `sweet_spot`) -> `LockChanged`, `ToolWorn`, `LockSkillUsed`. The held tool, the stats and the wear: `bevyrrowind/crates/mw_crime_bevy/src/locks.rs`.

**Picking by hand (LW11b, 2026-12-22, off by default: `lock.by_hand`):** solver `superfargoth/crates/sf_crime/src/sweet_spot.rs` (whole numbers, its state read through `SweetSpotSolver::view`); the drawn lock `superfargoth/crates/sf_ui_screens/src/sweet_spot_screen.rs` (model in, `SweetSpotEvent` out); the game joins them in `bevyrrowind/crates/mw_crime_bevy/src/lock_view.rs` (opens the screen `lockpick` on a session, one input a tick, leaves on Back, another menu or lost health). A used-up or snapped tool: the host takes the next piece of the same item from `CrimeView::tools` on the next step; the game readies it (`locks.rs` `apply_tool_wear`).
