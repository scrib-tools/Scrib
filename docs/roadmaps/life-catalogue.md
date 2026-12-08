# Life catalogue: what the first living world needs (input to LF-4 and the wanted clip list)

Date 2026-12-08. Format-neutral tables, no record syntax (the format is being built). Read with `docs/roadmaps/life.md` (model: occasion -> place offer -> activity -> moves). Names are made up and generic, dotted. "Exists" is claimed only with the file seen in this pass. Where a row is inferred from general knowledge of the setting (not from a file) it says "inferred".

What exists today, seen in this pass (so the "exists" columns below can be checked):

- Clip slots in `bevyrrowind/base/animation/sources.ron`: `loco.{walk,jog,sprint,stand}.cycle`, `loco.turn.*`, `idle.fidget.2..9`; seats `seat.{chair,chair.old,bench,stool,floor}.<body>.{enter.front/left/right,loop,loop.fidget,exit.*}`, `seat.bed_edge.b52.*`; `bed.lie.b52.*`; `counter.bar.{enter,loop,exit}`; `lean.wall.{enter,loop,exit}`; `life.*` (beckon, bow, cross_arms, drunk_sway, flinch, hands_hips, kneel_inspect, look_around, look_sky, nod_off, point, rub_neck, scratch_head, shiver, startle, stretch, talk.explain, talk.listen, warm_hands, wave, wipe_brow, yawn); `use.{carry.book,bottle,broom,bucket,cup,hammer,stool}`, `use.drink.cup`, `use.drink`, `use.pick_up.cup`, `use.put_down.cup`, `use.pull_out.chair`, `use.push_in.chair`; `traverse.*`, `getup.*`, `react.*`, combat clips.
- Uses named in `bevyrrowind/base/records/object_use.ron` with **no slot row found** in `sources.ron` (grep of the exact id, 0 hits): `use.carry.chair`, `use.sweep.broom`, `use.read.book`, `use.strike.hammer`, `use.drink.bottle`. Their records exist; their clips do not.
- Prop classes in `object_use.ron`: cup, tankard, bottle, chair, stool, broom, book, hammer, bucket. Carry classes: one_hand, pole, two_hand. Bound Morrowind records by prefix: redware and silverware cups, tankards, bottles, `furn_com_r_chair`, `furn_com_rm_chair`, `furn_de_p_chair`, stools (`furn_de_p`, `furn_de_ex`, `furn_com_rm`, `furn_com_pm`), `misc_com_broom`, any `book`-class record, `hammer_repair`, `misc_com_bucket`.
- Smart-object kinds from `bevyrrowind/crates/mw_interaction/src/defs.rs` (`Kind::Seat, Bed, Table, Counter, Shelf`; doors as `pass` slots; Shelf gives no slot). Clip families in use: `seat.floor/bench/chair/stool`, `seat.bed_edge`, `bed.lie`, `counter.table`, `counter.bar`, `lean.wall` (a def `mw/lean_wall` in `interaction.ron`; nothing binds it, "Morrowind has no lean markers").
- `activities.ron`: one activity, `tavern.drink_and_sit` (take, drink, put back, sit 8 s). `schedules.ron`: three patterns (shop, tavern, commoner), only Stay and Use bed. `mannerisms.ron`: 22 gestures by weather, hour, fire landmark (about 22 fire records), work done, glance. `reactions.ron`: concern rungs (Glance, Investigate, Confront, Tidy, report).
- NPC classes seen in `temperaments.ron` (`class:<id>`): guard, ordinator, ordinator guard, buoyant armiger, warrior, barbarian, knight, crusader, champion, archer, scout, assassin, battlemage, spellsword, nightblade, mabrigash, master-at-arms, drillmaster, enforcer, witchhunter, sharpshooter, rogue, thief, agent, acrobat, smuggler, monk, hunter, dreamers, trader, merchant, pawnbroker, smith, clothier, bookseller, publican, caravaner, shipmaster, gondolier, noble, king, queen mother, mage, sorcerer, alchemist, apothecary, enchanter, healer, priest, savant, wise woman, guild guide, witch, warlock, necromancer, shaman, commoner, farmer, herder, miner, bard, journalist, pilgrim, caretaker, gardener, pauper, slave. The `who` columns use these.

Codes used below. Base codes: `st` stand at a spot, `wk` walk, `wl` walk with load, `sc` seat chair, `so` stool, `sb` bench, `sf` floor sit, `se` bed edge, `bd` bed, `lw` lean wall, `lr` lean rail, `cf` at the front of a counter, `cb` behind a counter, `wb` at a workbench or table station, `kn` kneel, `cr` crouch, `lg` lie on ground, `post` stand at post. `seat` = any of sc, so, sb. Body parts: P posture, H hands, M mouth, E eyes. Flag: **E** = only moves that exist today, **N** = needs new moves.

## 1. Bases

| Base | Needed as parts | Exists today | Notes |
|---|---|---|---|
| st stand at a spot | loop (+ fidget list) | yes: `loco.stand.cycle`, `idle.fidget.2..9`, `life.*` (sources.ron, mannerisms.ron) | the default; facing is data |
| wk walk | loop; start, stop, turn optional | yes: `loco.walk/jog/sprint.cycle`, `loco.turn.*` | slow, hurry, stroll, drunk are variants (loops by pace) |
| wl walk with a load | loop per carry class | partly: `use.carry.{cup,bottle,book,broom,bucket,hammer,stool}` (object_use.ron); chair carry has a use, no clip row | needs carry classes: tray, crate, basket, sack, parcel, firewood armful, bundle, pole/yoke |
| sc seat chair | loop; enter, exit | yes: `seat.chair.b48/b54/old.*` | back-to-wall and at-table facings are data |
| so stool | loop; enter, exit | yes: `seat.stool.b64.*` | |
| sb bench | loop; enter, exit | yes: `seat.bench.b48.*` | shared by several sitters |
| sf floor sit | loop; enter, exit | yes: `seat.floor.b14.*` | cross-legged only; no sit with legs dangling (dock, shore) |
| se bed edge | loop; enter, exit | yes: `seat.bed_edge.b52.*` | |
| bd lie in bed | loop; enter, exit | yes: `bed.lie.b52.*` | on back; side and curled variants wanted |
| lw lean on wall | loop; enter, exit | clips yes (`lean.wall.*`), **no placed spots** (interaction.ron comment) | needs the free-standing spot (section 7) |
| lr lean on rail or ledge | loop | no | elbows or forearms on a rail; dock, bridge, balcony |
| cf at front of a counter | loop; enter, exit | yes: `counter.bar.*` | customer side, one or two elbows |
| cb behind a counter | loop | no (counter kinds give only the front slots, `defs.rs` `station_slots`) | needs a keeper slot behind |
| wb at a workbench or table station | loop | partly: `counter.table` family (defs.rs); no clips named | tool use is a rider over this |
| kn kneel | loop; enter, exit | no (`life.kneel_inspect` is a gesture) | scrub, pray, wash, tend |
| cr crouch or squat | loop | no | pick, plant, warm hands low |
| lg lie on the ground, on the back | loop; enter, exit | no (`getup.*` exist, so the rise is half there) | rest, drunk, sunbathe |
| post stand at a post | loop | as `st`, plus a hands-ready variant | spear or hands behind back; guard bearing |
| sd sit with legs over an edge | loop; enter, exit | no | dock, well rim, wall top |
| climb | loop | partly: `traverse.climb.up/mantle/vault` | ladders to roofs for upkeep; low priority |

Rule of thumb: a base is playable with its loop alone (life.md rule 9). 20 bases, 9 exist (seat x5, bed, bed edge, counter front, walk, stand) plus lean clips without spots.

## 2. Activities

Roles: S = slot (smart object), W = world prop, O = own prop (the actor brings it), by class. "Goal" is what the world says is finished. Moves are verb.prop; section 3 gives the full name per base. Places are kinds from section 6.

### Work

| # | Name | Family | Base | Roles | Goal | Moves | Parts | Who | Places | |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | bench.knead | work | wb | W flour sack, O dough | dough kneaded: 3 portions | push.dough, fold.dough, flour.board, wipe.brow, rest.hands | P H E | commoner, trader, publican | bakery, inn kitchen, home | N |
| 2 | oven.bake | work | st | S oven, O tray | batch baked (timer on oven) | load.tray, poke.fire, unload.tray, wipe.brow | P H E | as 1 | bakery, inn kitchen, home | N |
| 3 | anvil.hammer | work | st | S anvil, O hammer, O tongs | piece worked: N strikes | strike.hammer, turn.piece, check.piece, quench.piece, wipe.brow | P H E | smith | smithy | N |
| 4 | forge.stoke | work | st | S forge, W bellows | forge heat reached | pump.bellows, poke.fire, stare.fire, wipe.brow | P H E | smith | smithy | N |
| 5 | wheel.grind | work | st | S grindstone, O blade | edge done: N passes | sharpen.blade, blow.dust, test.edge | H E | smith, guard | smithy, guard post | N |
| 6 | board.saw | work | wb | S bench, O saw, W board | board cut | saw.board, plane.board, brush.sawdust, mark.line | P H E | commoner, miner | carpenter yard, farm | N |
| 7 | log.chop | work | st | S block, O axe, W log pile | log pile count | set.log, chop.log, stack.log, wipe.brow | P H | commoner, farmer, herder | farm, camp, street | N |
| 8 | floor.sweep | work | st | O broom, W dirt patch | patch swept | sweep.broom, push.pile, lean.broom, glance.up | P H E | commoner, caretaker, pauper | inn, shop, temple, street | N (use exists, no clip) |
| 9 | floor.scrub | work | kn | O brush, S bucket | floor patch clean | scrub.brush, dip.brush, wring.rag, sit.back | P H | commoner, slave, caretaker | inn, temple, home | N |
| 10 | table.wipe | work | st | W table, O rag, W cups | table cleared and clean | collect.cup, wipe.table, flick.crumbs, stack.bowl | H E | publican, commoner | inn, tavern | N |
| 11 | dishes.wash | work | st | S basin, W bowls | stack washed | wash.bowl, rinse.bowl, dry.bowl, stack.bowl | H | publican, commoner | inn kitchen, home | N |
| 12 | pot.stir | work | st | S pot over fire, O ladle | pot cooked (timer) | stir.pot, taste.ladle, add.pinch, fan.steam, wipe.brow | H M E | commoner, publican | inn kitchen, camp, home | N |
| 13 | food.chop | work | wb | S table, O knife, W food | food chopped | chop.board, scrape.pot, wipe.knife | H E | commoner, publican | inn kitchen, home | N |
| 14 | desk.write | work | sc | S desk, O quill, W ledger | page written (timer) | write.quill, dip.quill, turn.page, blot.page, ponder | H E | bookseller, savant, noble, journalist | office, shop floor, temple | N |
| 15 | stock.sort | work | st | S shelf, W goods | shelf order: N items placed | take.item, inspect.item, place.item, tally.fingers | H E | trader, merchant, pawnbroker | shop floor | N |
| 16 | shelf.stock | work | wl | W crate, S shelf | crate emptied onto shelf | lift.crate, carry.crate, place.item, straighten.item, dust.shelf | P H | trader, commoner | shop floor, store room | N |
| 17 | goods.weigh | work | cb | S scale, W goods | lot weighed | weigh.item, adjust.weight, note.tally, wrap.goods | H E | trader, merchant, apothecary | shop floor, market stall | N |
| 18 | coin.count | work | cb | S till, W coins | count done | count.coin, stack.coin, pocket.coin, lock.till | H E | trader, pawnbroker, publican | shop floor, inn | N |
| 19 | shop.mind | work | cb | S counter | shift end | idle.counter, arrange.goods, polish.item, look.door, lean.counter | P H E | trader, publican, smith, clothier | shop floor, inn, smithy | N (E except base cb) |
| 20 | stall.call | work | st | S stall, W goods | market day end | call.wares, offer.goods, arrange.stall, wave.passer | P H M E | trader, commoner | market stall | N |
| 21 | plot.tend | work | cr | S plot, O water can or hoe | plot state: watered, weeded | hoe.soil, pull.weed, water.plant, rake.soil | P H | farmer, gardener, commoner | farm plot, garden | N |
| 22 | crop.harvest | work | cr | S plot, O basket | basket full | cut.stalk, gather.sheaf, fill.basket, rise.stretch | P H | farmer, gardener | farm plot | N |
| 23 | animal.feed | work | st | W trough, O feed, W animal | trough full | scatter.feed, fill.trough, pat.animal, lean.fence | P H E | farmer, herder | farm, camp | N |
| 24 | herd.walk | work | wk | W flock | route end | walk.herd, wave.stick, whistle, look.back | P H M E | herder | outskirts | N |
| 25 | fish.line | work | sd | S dock edge, O rod, O basket | catch count | cast.rod, wait.rod, reel.rod, unhook.fish, rebait.hook | P H E | commoner, shipmaster, hunter | dock, shore | N |
| 26 | net.mend | work | sf | O net | net mended (portion) | knot.net, pull.net, tie.cord, look.over | H E | commoner | dock | N |
| 27 | fish.clean | work | wb | S table, W fish | fish cleaned | gut.fish, scrape.scale, rinse.fish, toss.offal | H | commoner | dock, camp | N |
| 28 | crate.haul | work | wl | W crate, S stack | crates moved: N | lift.crate, carry.crate, set.crate, stack.crate, wipe.brow | P H | commoner, slave, shipmaster | dock, store room | N |
| 29 | ore.mine | work | st | S rock face, O pick, S cart | cart full | swing.pick, pry.rock, shovel.ore, load.cart, wipe.brow | P H E | miner, slave | mine | N |
| 30 | post.guard | duty | post | S post | shift end | stand.post, look.around, shift.weight, scan.far, adjust.belt | P E | guard, ordinator guard, enforcer | guard post, gate, street | E (stand and gestures) |
| 31 | route.patrol | duty | wk | route of places | route end | walk.patrol, check.door, peer.alley, look.around.walk | P E | guard, ordinator | street, market | N |
| 32 | lamp.round | upkeep | wk | W lamps | every lamp in state | reach.light.lamp, reach.snuff.lamp | P H | caretaker, guard, commoner | street, inn | exists as a code host; moves N |
| 33 | hide.tan | work | st | S rack, W hide | hide scraped | scrape.hide, stretch.hide, rub.salt | H | hunter, commoner | camp, outskirts | N |
| 34 | potion.brew | work | wb | S table, W flasks | brew done (timer) | grind.mortar, pour.flask, stir.flask, hold.flask.up, sniff.flask | H E | alchemist, apothecary, wise woman | alchemist shop | N |
| 35 | cloth.sew | work | sc | O needle, W cloth | seam done | sew.needle, pull.thread, bite.thread, hold.cloth.up | H M E | clothier, commoner | shop floor, home | N |
| 36 | cloth.wash | work | kn | S water edge, W laundry | pile washed | scrub.cloth, wring.cloth, slap.cloth, hang.cloth | P H | commoner, slave | shore, well, home | N |
| 37 | water.draw | work | st | S well, O bucket | bucket full and carried | lower.bucket, crank.rope, lift.bucket, pour.bucket | P H | commoner, slave | well, farm, home | N |
| 38 | table.serve | work | wl | O tray, W cups, S seated customer | tray empty | carry.tray, set.cup, collect.cup, wipe.hands | P H E | publican, commoner | inn | N |
| 39 | drinks.pour | work | cb | S counter, W bottles, W cups | order filled | pour.bottle, slide.cup, wipe.counter, polish.cup | H E | publican | inn, tavern | N |
| 40 | parcel.deliver | errand | wl | O parcel, S door | parcel handed over | carry.parcel, knock.door, hand.parcel, check.paper | H E | commoner, agent, trader | street, any door | N |
| 41 | armor.polish | upkeep | sb | W armor, O cloth | piece polished | polish.armor, inspect.blade, oil.blade | H E | guard, warrior, knight | guard post, barracks | N |
| 42 | ash.shovel | upkeep | st | O shovel, W ash drift | drift cleared | shovel.ash, dump.ash, shake.dust, wipe.brow | P H | commoner, slave, caretaker | street, farm (ash country, inferred) | N |
| 43 | book.shelve | work | st | S shelf, W books | cart emptied | take.book, read.spine, place.book | H E | bookseller, savant | library, shop floor | N |
| 44 | dummy.train | duty | st | S dummy, O weapon | N strikes | practise.swing, practise.block, step.reset | P H | warrior, guard, drillmaster | guard post, barracks | N |
| 45 | coin.beg | work | sf | W cup | occasion end | hold.out.hand, bow.head, watch.passers, rattle.cup | P H E M | pauper | street, temple steps | N |

### Rest and leisure

| # | Name | Family | Base | Roles | Goal | Moves | Parts | Who | Places | |
|---|---|---|---|---|---|---|---|---|---|---|
| 46 | seat.rest | rest | seat | S seat | occasion end | rest.hands, lean.back, look.around, shift.seat, cross.legs | P H E | anyone | any seat | E |
| 47 | seat.drink | meal | seat | S seat, W tankard | tankard portion 0 | take.tankard, drink.tankard, set.tankard, wipe.mouth | H M | anyone | inn, home | E (tavern.drink_and_sit, clips use.drink.cup) |
| 48 | seat.eat | meal | seat, wb | S seat, W bowl or bread | portion left 0 | take.spoon, raise.spoon, tear.bread, chew.look, wipe.mouth | H M E | anyone | inn, home, camp | N |
| 49 | snack.stand | meal | st, wk | O fruit or bread | portion left 0 | eat.fruit, wipe.hand, glance.around | H M | commoner | market, street | N |
| 50 | lean.wall.idle | rest | lw | S lean spot | occasion end | lean.wall, cross.arms, scratch.head, kick.heel, look.passers | P H E | anyone | street, inn front | E (needs spots) |
| 51 | lean.rail.look | rest | lr | S rail or ledge | occasion end | rest.forearms, look.far, point.far, shade.eyes | P E | anyone | dock, bridge, balcony | N |
| 52 | pipe.smoke | rest | st, lw | O pipe | pipe burned (timer) | draw.pipe, exhale.smoke, tap.pipe, relight.pipe | H M | commoner, smuggler, pauper (inferred) | street, inn, dock | N |
| 53 | board.read | rest | st | S notice board | read (timer) | read.board, step.back, tilt.head, tap.board | E H | anyone | street, guild hall | N |
| 54 | fire.warm | rest | st | W fire | occasion end or warm | warm.hands, rub.hands, turn.back, add.log | P H | anyone | street, camp, inn | E (warm_hands; fire landmarks) |
| 55 | fire.sit | rest | sf | W fire | occasion end | poke.fire, eat.skewer, stare.fire, pass.flask | H M E | hunter, scout, pilgrim | camp | N |
| 56 | chair.doze | rest | seat | S seat | wake (hour or noise) | nod.off, droop.head, jerk.awake | P | anyone | inn, home | E (life.nod_off, partial) |
| 57 | bed.sleep | rest | bd | S bed | hour end | roll.over, pull.blanket, sigh.lie | P | anyone | home, inn room | E (loop exists) |
| 58 | bed.sit | rest | se | S bed | occasion end | pull.boots, rub.face, rest.hands | P H | anyone | home, inn room | N |
| 59 | dice.play | leisure | seat | S table, W dice, W coins | N rounds | shake.dice, throw.dice, collect.coin, groan.lose, cheer.win | H M E | rogue, thief, commoner, smuggler | inn | N |
| 60 | board.game | leisure | seat | S table, W pieces | game end | place.piece, ponder.chin, slide.piece, slap.table | H E | noble, savant, commoner | inn, noble house | N |
| 61 | lute.play | leisure | seat, st | O lute | occasion end | strum.lute, tap.foot, nod.beat, hum.tune | P H M | bard | inn, street | N |
| 62 | song.sing | leisure | st | none | occasion end | sing.stand, gesture.arms, bow.crowd, sip.pause | P H M E | bard, commoner | inn, market, festival | N |
| 63 | dance.solo | leisure | st | none | occasion end | sway.dance, spin.dance, clap.beat, step.dance | P H | commoner, bard | festival, inn | N |
| 64 | face.wash | upkeep | st | S basin | done (timer) | wash.face, dry.face, comb.hair | H | anyone | home, inn room | N |
| 65 | bar.drink | meal | cf | S counter, W tankard | tankard portion 0 | signal.keeper, set.tankard, drink.tankard, rest.elbow | P H M E | anyone | inn, tavern | N (counter clips exist) |
| 66 | drunk.sway | leisure | st, wk | none | sober (timer) | sway.drunk, hiccup, stumble.step, lean.on.wall | P | anyone (inn at night) | inn, street | E (life.drunk_sway) |
| 67 | shore.sit | rest | sd | S edge | occasion end | dangle.feet, look.far, throw.stone, skip.stone | P H E | anyone | dock, shore | N |
| 68 | ground.lie | rest | lg | none | occasion end | stretch.lie, shade.eyes.lie, roll.over.lie | P | pilgrim, pauper, drunk | camp, shore, street | N |
| 69 | read.seat | leisure | seat | S seat, O book | pages read (timer) | read.book, turn.page, rub.eyes, look.up | H E | savant, noble, bookseller, mage | home, library, temple | N (use exists, no clip) |

### Devotion

| # | Name | Family | Base | Roles | Goal | Moves | Parts | Who | Places | |
|---|---|---|---|---|---|---|---|---|---|---|
| 70 | shrine.pray | devotion | st | S shrine | occasion end | bow.head, hands.together, murmur.prayer, bow.deep | P H M E | priest, monk, pilgrim, commoner | temple, shrine | N |
| 71 | shrine.kneel | devotion | kn | S shrine | occasion end | kneel.down, bow.head.kneel, offer.coin, light.candle, touch.statue | P H M | pilgrim, commoner, priest | temple, shrine | N |
| 72 | grave.tend | devotion | kn | S tomb or grave | offering placed | brush.stone, place.offering, bow.head.kneel (ancestor tombs, inferred) | P H | commoner, priest, caretaker | tomb, home | N |
| 73 | meditate.sit | devotion | sf | none | occasion end | breathe.deep, hands.knees, sway.slow | P | monk, mage, priest | temple, camp | N |
| 74 | sermon.preach | devotion | st | W lectern or book | occasion end | gesture.explain, raise.hands, point.book, read.aloud | P H M E | priest | temple | N (life.talk.explain exists) |
| 75 | altar.tend | upkeep | st | S altar, W candles | candles lit | light.candle, snuff.candle, straighten.cloth, wipe.altar | H E | priest, caretaker | temple | N |

### On the move

| # | Name | Family | Base | Roles | Goal | Moves | Parts | Who | Places | |
|---|---|---|---|---|---|---|---|---|---|---|
| 76 | walk.carry | move | wl | O load | route end | carry.sack, carry.basket, carry.firewood, carry.bundle | P H | anyone | everywhere | E for cup, bottle, book, broom, bucket, hammer, stool; N for the rest |
| 77 | walk.eat | move | wk | O food | portion 0 | bite.walk, chew.walk | H M | commoner | market | N |
| 78 | walk.hurry | move | wk | none | route end | hurry.walk, glance.back, check.sky | P E | anyone | street | N (run loops exist) |
| 79 | walk.browse | move | wk | S stall | occasion end | slow.walk, stop.look, pick.item, inspect.item, put.back | P H E | anyone | market | N |
| 80 | walk.rain | move | wk | none | out of rain | hunch.walk, hand.over.head, hold.cloak | P H | anyone | street | N |
| 81 | wait.stop | move | st | S stop (boat, strider, gate) | vehicle comes | wait.impatient, tap.foot, check.sky, peer.road | P E | caravaner clients, pilgrim, commoner | dock, strider port | N |
| 82 | guide.show | move | wk | W person (follower) | arrived | walk.lead, glance.back, beckon, point.way | P H E | guild guide, guard, caravaner | street, guild hall | E (life.beckon, life.point) |
| 83 | sit.market | trade | st | S stall | market day end | arrange.goods, haggle.gesture, call.wares | H M E | trader | market stall | N |

83 rows. Rows marked E or E-ish use only moves with a clip today: 30, 46, 47, 50, 54, 56, 57, 66, 82 (and 32 and 76 in part). Everything else needs new moves.

## 3. Moves (the future clip wanted list)

Name pattern `<verb>.<prop or target>.<base code>`. Hands: 0 none, 1 one, 2 both. Clip: Y = a slot row exists in sources.ron (id given), N = none, N* = the use record exists in object_use.ron but no slot row. Seat family `seat` covers sc, so, sb (the clip folder picks per seat).

### Stand, `st` and `post`
| Move | H | Prop | Clip |
|---|---|---|---|
| idle.fidget.st | 0 | none | Y idle.fidget.2..9 |
| cross.arms.st | 0 | none | Y life.cross_arms |
| hands.hips.st | 0 | none | Y life.hands_hips |
| look.around.st | 0 | none | Y life.look_around |
| scratch.head.st | 1 | none | Y life.scratch_head |
| rub.neck.st | 1 | none | Y life.rub_neck |
| wipe.brow.st | 1 | none | Y life.wipe_brow |
| stretch.st | 2 | none | Y life.stretch |
| yawn.st | 1 | none | Y life.yawn |
| warm.hands.st | 2 | fire | Y life.warm_hands |
| shiver.st | 2 | none | Y life.shiver |
| look.sky.st | 0 | none | Y life.look_sky |
| wave.st | 1 | none | Y life.wave |
| bow.st | 0 | none | Y life.bow |
| beckon.st | 1 | none | Y life.beckon |
| point.st | 1 | none | Y life.point |
| talk.explain.st | 1 | none | Y life.talk.explain |
| talk.listen.st | 0 | none | Y life.talk.listen |
| flinch.st | 2 | none | Y life.flinch |
| startle.st | 0 | none | Y life.startle |
| sway.drunk.st | 0 | none | Y life.drunk_sway |
| stand.post.post | 0 | none | Y loco.stand.cycle (hands-ready variant N) |
| shift.weight.post | 0 | none | N |
| scan.far.post | 0 | none | N |
| adjust.belt.post | 1 | none | N |
| rub.hands.st | 2 | none | N |
| add.log.st | 1 | log, fire | N |
| poke.fire.st | 1 | poker, fire | N |
| rub.eyes.st | 1 | none | N |
| hiccup.st | 1 | none | N |
| read.board.st | 0 | board | N |
| step.back.st | 0 | none | N |
| tilt.head.st | 0 | none | N |
| tap.board.st | 1 | board | N |
| tap.foot.st | 0 | none | N |
| wait.impatient.st | 0 | none | N |
| check.sky.st | 0 | none | N |
| peer.road.st | 0 | none | N |
| look.far.st | 0 | none | N |
| shade.eyes.st | 1 | none | N |
| point.far.st | 1 | none | N |
| call.wares.st | 1 | none | N |
| offer.goods.st | 1 | goods | N |
| arrange.stall.st | 2 | goods | N |
| wave.passer.st | 1 | none | N |
| haggle.gesture.st | 2 | none | N |
| sing.stand.st | 0 | none | N |
| gesture.arms.st | 2 | none | N |
| bow.crowd.st | 0 | none | N |
| sip.pause.st | 1 | tankard | N |
| sway.dance.st | 0 | none | N |
| spin.dance.st | 0 | none | N |
| clap.beat.st | 2 | none | N |
| step.dance.st | 0 | none | N |
| wash.face.st | 2 | basin | N |
| dry.face.st | 1 | cloth | N |
| comb.hair.st | 1 | comb | N |
| bow.head.st | 0 | none | N |
| hands.together.st | 2 | none | N |
| murmur.prayer.st | 0 | none | N |
| bow.deep.st | 0 | none | N |
| raise.hands.st | 2 | none | N |
| point.book.st | 1 | book | N |
| read.aloud.st | 2 | book | N* (read.book) |
| light.candle.st | 1 | candle | N |
| snuff.candle.st | 1 | candle | N |
| straighten.cloth.st | 2 | altar cloth | N |
| wipe.altar.st | 1 | rag | N |
| swing.censer.st | 1 | censer | N |

### Stand with a tool or work at a spot, `st`
| Move | H | Prop | Clip |
|---|---|---|---|
| strike.hammer.st | 1 | hammer | N* use.strike.hammer |
| turn.piece.st | 1 | tongs | N |
| check.piece.st | 1 | tongs | N |
| quench.piece.st | 1 | tongs, trough | N |
| pump.bellows.st | 2 | bellows | N |
| sharpen.blade.st | 2 | blade, wheel | N |
| blow.dust.st | 0 | none | N |
| test.edge.st | 1 | blade | N |
| set.log.st | 1 | log | N |
| chop.log.st | 2 | axe | N |
| stack.log.st | 2 | log | N |
| sweep.broom.st | 2 | broom | N* use.sweep.broom |
| push.pile.st | 2 | broom | N |
| lean.broom.st | 1 | broom | N |
| stir.pot.st | 1 | ladle | N |
| taste.ladle.st | 1 | ladle | N |
| add.pinch.st | 1 | none | N |
| fan.steam.st | 1 | none | N |
| load.tray.st | 2 | tray, oven | N |
| unload.tray.st | 2 | tray, oven | N |
| wash.bowl.st | 2 | bowl, basin | N |
| rinse.bowl.st | 2 | bowl | N |
| dry.bowl.st | 2 | bowl, cloth | N |
| stack.bowl.st | 1 | bowl | N |
| wipe.table.st | 1 | rag | N |
| collect.cup.st | 1 | cup | N |
| flick.crumbs.st | 1 | none | N |
| take.item.st | 1 | item | N |
| inspect.item.st | 1 | item | N |
| place.item.st | 1 | item | N |
| straighten.item.st | 1 | item | N |
| dust.shelf.st | 1 | rag | N |
| tally.fingers.st | 1 | none | N |
| take.book.st | 1 | book | N |
| read.spine.st | 0 | book | N |
| place.book.st | 1 | book | N |
| swing.pick.st | 2 | pick | N |
| pry.rock.st | 2 | bar | N |
| shovel.ore.st | 2 | shovel | N |
| load.cart.st | 2 | shovel | N |
| shovel.ash.st | 2 | shovel | N |
| dump.ash.st | 2 | shovel | N |
| shake.dust.st | 1 | none | N |
| scrape.hide.st | 2 | scraper | N |
| stretch.hide.st | 2 | hide | N |
| rub.salt.st | 1 | hide | N |
| lower.bucket.st | 1 | bucket, well | N |
| crank.rope.st | 2 | crank | N |
| lift.bucket.st | 2 | bucket | N |
| pour.bucket.st | 2 | bucket | N |
| scatter.feed.st | 1 | feed | N |
| fill.trough.st | 2 | trough | N |
| pat.animal.st | 1 | animal | N |
| lean.fence.st | 0 | fence | N |
| practise.swing.st | 1 | weapon | N |
| practise.block.st | 1 | shield | N |
| step.reset.st | 0 | none | N |
| polish.item.st | 1 | item | N |
| arrange.goods.st | 2 | goods | N |
| eat.fruit.st | 1 | fruit | N |
| wipe.hand.st | 1 | none | N |
| draw.pipe.st | 1 | pipe | N |
| exhale.smoke.st | 0 | none | N |
| tap.pipe.st | 1 | pipe | N |
| relight.pipe.st | 1 | pipe | N |
| take.tankard.st | 1 | tankard | Y use.pick_up.cup (tankard bound) |
| drink.tankard.st | 1 | tankard | Y use.drink.cup |
| set.tankard.st | 1 | tankard | Y use.put_down.cup |
| wipe.mouth.st | 1 | none | N |
| drink.bottle.st | 1 | bottle | N* use.drink.bottle |

### Crouch, kneel, lie, ground
| Move | H | Prop | Clip |
|---|---|---|---|
| hoe.soil.cr | 2 | hoe | N |
| pull.weed.cr | 1 | none | N |
| water.plant.cr | 1 | can | N |
| rake.soil.cr | 2 | rake | N |
| cut.stalk.cr | 2 | sickle | N |
| gather.sheaf.cr | 2 | none | N |
| fill.basket.cr | 1 | basket | N |
| rise.stretch.cr | 2 | none | N |
| kneel.inspect.kn | 1 | none | Y life.kneel_inspect (gesture, not a base) |
| scrub.brush.kn | 2 | brush | N |
| dip.brush.kn | 1 | brush, bucket | N |
| wring.rag.kn | 2 | rag | N |
| sit.back.kn | 0 | none | N |
| scrub.cloth.kn | 2 | cloth | N |
| wring.cloth.kn | 2 | cloth | N |
| slap.cloth.kn | 1 | cloth | N |
| hang.cloth.st | 2 | cloth, line | N |
| kneel.down.kn | 0 | none | N |
| bow.head.kn | 0 | none | N |
| offer.coin.kn | 1 | coin | N |
| touch.statue.kn | 1 | statue | N |
| brush.stone.kn | 1 | grave | N |
| place.offering.kn | 1 | offering | N |
| stretch.lie.lg | 0 | none | N |
| shade.eyes.lg | 1 | none | N |
| roll.over.lg | 0 | none | N |

### Seated (`seat`, `sf`, `sd`, `se`)
| Move | H | Prop | Clip |
|---|---|---|---|
| sit.loop.seat | 0 | none | Y seat.*.loop and loop.fidget |
| enter.seat, exit.seat | 0 | none | Y seat.*.enter/exit |
| pull.out.chair.seat | 2 | chair | Y use.pull_out.chair |
| push.in.chair.seat | 2 | chair | Y use.push_in.chair |
| rest.hands.seat | 0 | none | N |
| lean.back.seat | 0 | none | N |
| shift.seat.seat | 0 | none | N |
| cross.legs.seat | 0 | none | N |
| look.around.seat | 0 | none | N |
| nod.off.seat | 0 | none | Y life.nod_off (standing pose; seated N) |
| droop.head.seat | 0 | none | N |
| jerk.awake.seat | 0 | none | N |
| take.spoon.seat | 1 | spoon | N |
| raise.spoon.seat | 1 | spoon | N |
| tear.bread.seat | 2 | bread | N |
| chew.look.seat | 0 | none | N |
| wipe.mouth.seat | 1 | none | N |
| take.tankard.seat | 1 | tankard | Y use.pick_up.cup |
| drink.tankard.seat | 1 | tankard | Y use.drink.cup |
| set.tankard.seat | 1 | tankard | Y use.put_down.cup |
| write.quill.sc | 1 | quill | N |
| dip.quill.sc | 1 | quill | N |
| blot.page.sc | 1 | page | N |
| ponder.sc | 0 | none | N |
| turn.page.seat | 1 | book | N |
| read.book.seat | 2 | book | N* use.read.book |
| rub.eyes.seat | 1 | none | N |
| look.up.seat | 0 | none | N |
| sew.needle.sc | 1 | needle | N |
| pull.thread.sc | 1 | thread | N |
| bite.thread.sc | 0 | thread | N |
| hold.cloth.up.sc | 2 | cloth | N |
| polish.armor.sb | 2 | armor, cloth | N |
| oil.blade.sb | 2 | blade | N |
| inspect.blade.sb | 1 | blade | N |
| shake.dice.seat | 1 | dice | N |
| throw.dice.seat | 1 | dice | N |
| collect.coin.seat | 1 | coin | N |
| groan.lose.seat | 0 | none | N |
| cheer.win.seat | 1 | none | N |
| place.piece.seat | 1 | piece | N |
| ponder.chin.seat | 1 | none | N |
| slide.piece.seat | 1 | piece | N |
| slap.table.seat | 1 | none | N |
| strum.lute.seat | 2 | lute | N |
| nod.beat.seat | 0 | none | N |
| hum.tune.seat | 0 | none | N |
| knot.net.sf | 2 | net | N |
| pull.net.sf | 2 | net | N |
| tie.cord.sf | 2 | cord | N |
| hold.out.hand.sf | 1 | none | N |
| rattle.cup.sf | 1 | cup | N |
| watch.passers.sf | 0 | none | N |
| poke.fire.sf | 1 | poker | N |
| eat.skewer.sf | 1 | skewer | N |
| stare.fire.sf | 0 | none | N |
| pass.flask.sf | 1 | flask | N |
| breathe.deep.sf | 0 | none | N |
| hands.knees.sf | 2 | none | N |
| sway.slow.sf | 0 | none | N |
| cast.rod.sd | 2 | rod | N |
| wait.rod.sd | 1 | rod | N |
| reel.rod.sd | 2 | rod | N |
| unhook.fish.sd | 2 | fish | N |
| rebait.hook.sd | 2 | rod | N |
| dangle.feet.sd | 0 | none | N |
| throw.stone.sd | 1 | stone | N |
| skip.stone.sd | 1 | stone | N |
| pull.boots.se | 2 | boots | N |
| rub.face.se | 1 | none | N |
| roll.over.bd | 0 | none | N |
| pull.blanket.bd | 1 | blanket | N |
| sigh.lie.bd | 0 | none | N |
| lie.loop.bd | 0 | none | Y bed.lie.b52.* |

### Lean and counter (`lw`, `lr`, `cf`, `cb`, `wb`)
| Move | H | Prop | Clip |
|---|---|---|---|
| lean.wall.lw | 0 | none | Y lean.wall.loop |
| kick.heel.lw | 0 | none | N |
| watch.passers.lw | 0 | none | N |
| rest.forearms.lr | 2 | rail | N |
| rest.chin.lr | 1 | rail | N |
| lean.counter.cb | 1 | counter | N |
| idle.counter.cf | 1 | counter | Y counter.bar.loop |
| signal.keeper.cf | 1 | none | N |
| rest.elbow.cf | 1 | counter | N |
| idle.counter.cb | 0 | none | N |
| look.door.cb | 0 | none | N |
| count.coin.cb | 1 | coin | N |
| stack.coin.cb | 1 | coin | N |
| pocket.coin.cb | 1 | coin | N |
| lock.till.cb | 1 | till | N |
| weigh.item.cb | 2 | scale | N |
| adjust.weight.cb | 1 | scale | N |
| note.tally.cb | 1 | quill | N |
| wrap.goods.cb | 2 | goods | N |
| pour.bottle.cb | 2 | bottle, cup | N |
| slide.cup.cb | 1 | cup | N |
| wipe.counter.cb | 1 | rag | N |
| polish.cup.cb | 2 | cup, cloth | N |
| push.dough.wb | 2 | dough | N |
| fold.dough.wb | 2 | dough | N |
| flour.board.wb | 1 | flour | N |
| rest.hands.wb | 0 | none | N |
| saw.board.wb | 2 | saw | N |
| plane.board.wb | 2 | plane | N |
| brush.sawdust.wb | 1 | none | N |
| mark.line.wb | 1 | pencil | N |
| chop.board.wb | 1 | knife | N |
| scrape.pot.wb | 1 | knife | N |
| wipe.knife.wb | 1 | cloth | N |
| gut.fish.wb | 2 | fish, knife | N |
| scrape.scale.wb | 1 | fish | N |
| rinse.fish.wb | 2 | fish | N |
| toss.offal.wb | 1 | none | N |
| grind.mortar.wb | 2 | mortar | N |
| pour.flask.wb | 1 | flask | N |
| stir.flask.wb | 1 | flask | N |
| hold.flask.up.wb | 1 | flask | N |
| sniff.flask.wb | 1 | flask | N |

### Walking and carrying (`wk`, `wl`)
| Move | H | Prop | Clip |
|---|---|---|---|
| walk.cycle.wk | 0 | none | Y loco.walk.cycle |
| hurry.walk.wk | 0 | none | Y loco.jog.cycle (hurry pose N) |
| slow.walk.wk | 0 | none | N |
| stroll.hands.behind.wk | 0 | none | N |
| hunch.walk.wk | 1 | none | N |
| hand.over.head.wk | 1 | none | N |
| hold.cloak.wk | 1 | cloak | N |
| glance.back.wk | 0 | none | N |
| bite.walk.wk | 1 | food | N |
| chew.walk.wk | 0 | none | N |
| stagger.walk.wk | 0 | none | Y life.drunk_sway (standing) |
| walk.patrol.wk | 0 | none | N |
| check.door.wk | 1 | door | N |
| peer.alley.wk | 0 | none | N |
| look.around.walk.wk | 0 | none | N |
| walk.herd.wk | 1 | stick | N |
| wave.stick.wk | 1 | stick | N |
| whistle.wk | 0 | none | N |
| walk.lead.wk | 0 | none | N |
| stop.look.wk | 0 | none | N |
| pick.item.wk | 1 | item | N |
| put.back.wk | 1 | item | N |
| reach.light.lamp.wk | 1 | lamp | N (host in code) |
| reach.snuff.lamp.wk | 1 | lamp | N (host in code) |
| knock.door.wl | 1 | door | N |
| hand.parcel.wl | 1 | parcel | N |
| check.paper.wl | 1 | paper | N |
| carry.cup.wl | 1 | cup | Y use.carry.cup |
| carry.bottle.wl | 1 | bottle | Y use.carry.bottle |
| carry.book.wl | 1 | book | Y use.carry.book |
| carry.broom.wl | 1 | broom | Y use.carry.broom |
| carry.bucket.wl | 2 | bucket | Y use.carry.bucket |
| carry.hammer.wl | 1 | hammer | Y use.carry.hammer |
| carry.stool.wl | 2 | stool | Y use.carry.stool |
| carry.chair.wl | 2 | chair | N* use.carry.chair |
| carry.tray.wl | 2 | tray | N |
| carry.crate.wl | 2 | crate | N |
| carry.sack.wl | 2 | sack | N |
| carry.basket.wl | 1 | basket | N |
| carry.firewood.wl | 2 | log | N |
| carry.bundle.wl | 2 | bundle | N |
| carry.parcel.wl | 1 | parcel | N |
| lift.crate.wl | 2 | crate | N |
| set.crate.wl | 2 | crate | N |
| stack.crate.wl | 2 | crate | N |
| set.cup.wl | 1 | cup | N |
| wipe.hands.wl | 2 | apron | N |

### Scene and response moves (two actors or a reaction; also wanted)
| Move | H | Prop | Clip |
|---|---|---|---|
| greet.nod.st | 0 | none | N (near: life.bow) |
| shake.head.st | 0 | none | N |
| argue.point.st | 1 | none | N (life.point) |
| laugh.st | 0 | none | N |
| shrug.st | 2 | none | N |
| whisper.lean.st | 0 | none | N |
| hand.item.st | 1 | item | N |
| take.item.hand.st | 1 | item | N |
| count.out.coin.st | 1 | coin | N |
| cower.st | 2 | none | N |
| back.away.st | 0 | none | N |
| shield.eyes.st | 1 | none | N |
| stare.st | 0 | none | N |
| step.aside.st | 0 | none | N |
| cringe.st | 2 | none | N |
| cover.mouth.st | 1 | none | N |
| cheer.st | 2 | none | N |
| clap.st | 2 | none | N |
| raise.fist.st | 1 | none | N |
| call.out.st | 0 | none | N |
| put.down.fast.st | 1 | any carried | N (fast exit) |
| kneel.check.body.kn | 2 | body | N |
| shake.fist.st | 1 | none | N |
| hold.arms.st | 2 | person | N |
| bind.hands.st | 2 | cord | N |
| spar.swing.st | 1 | weapon | N |
| spar.block.st | 1 | weapon | N |
| lift.end.wl | 2 | long load | N |
| pass.item.chain.st | 2 | item | N |

## 4. Scenes

| # | Name | Roles | Formation | Shared beats | Ends when | Proposed by |
|---|---|---|---|---|---|---|
| 1 | chat.pair | 2 talkers | facing pair, 1.2 m | explain, listen, laugh, nod, shrug | N exchanges, or one leaves | street, market, inn, shop floor |
| 2 | chat.group | 3-5 | ring around a point | one speaks, others listen, turn-taking | members drop below 2 | street, inn, temple steps, camp |
| 3 | greet.pass | 2 walkers | passing, side by side for 2 m | wave, nod, bow, brief word | they are past | any street stretch |
| 4 | walk.pair | 2 | side by side walking | glance, talk.explain on the move | route end | street, market |
| 5 | walk.lead | leader + follower | follower 1.5 m behind | beckon, glance back, wait at corners | arrived | guide, errand, guard escort |
| 6 | hand.over | giver, taker | facing pair | hand item, nod, check | item changes owner | shop, street, home door, post |
| 7 | trade.counter | keeper (cb), customer (cf) | across a surface | greet, goods shown, coin counted, goods wrapped | goods and coin exchanged | shop floor, market stall, inn |
| 8 | haggle | keeper, customer | across a surface | shake head, point, shrug, count out | deal or walk away | market stall |
| 9 | order.drink | keeper, customer | across a counter | signal, pour, slide, pay | cup served | inn, tavern |
| 10 | serve.table | waiter (wl), 1-4 seated | beside a table | set cup, collect, say a line | tray empty | inn |
| 11 | share.bench | 2-3 seated | side by side on a bench | talk, drink, silence | one leaves | inn, street bench, temple |
| 12 | table.meal | 2-6 seated | around a table | pass food, eat together, talk | portions 0 | inn, home, camp |
| 13 | gather.fire | 3-6 | ring around a fire | warm hands, talk, flask passed | fire out or hour | camp, street brazier, inn hearth |
| 14 | queue.counter | 2-5 | line facing a counter | step forward, shift, look ahead | line empty | shop floor, temple alms, ferry |
| 15 | argue.pair | 2 | facing pair, 1.0 m | point, shake fist, step back, shout | one walks off, or a guard arrives | street, inn, market |
| 16 | gossip.whisper | 2-3 | heads together, side by side | lean in, glance, cover mouth | a third approaches | street corner, inn |
| 17 | teach.show | master, pupil | side by side at a bench | demonstrate, pupil copies, correct | task done | smithy, alchemist, drill yard |
| 18 | spar.pair | 2 | facing, 2 m | swing, block, step | N rounds | guard post, barracks |
| 19 | game.table | 2-4 | around a table | dice, pieces, cheer, groan | game end | inn |
| 20 | audience.perform | performer, 3-8 listeners | arc facing the performer | listen, clap, toss coin | song or hour end | inn, market, festival |
| 21 | sermon | priest, 3-10 | rows facing the lectern | listen, bow, kneel together | sermon end | temple |
| 22 | escort.hold | guard, held person | guard behind, hand on arm | bind hands, walk to post | handed over | street, guard post |
| 23 | carry.pair | 2 | walking, long load between them | lift end, walk, set down | load placed | dock, farm, building site |
| 24 | crate.chain | 3+ | line from stack to shelf | pass crate along | stack moved | dock, store room |
| 25 | alms.give | giver, beggar | facing pair, giver standing, beggar on the floor | hold out, drop coin, nod | coin given | street, temple steps |

## 5. Responses

Persons: **Bold** (warrior, guard-minded, drunk fool), **Timid** (commoner, pauper, scholar), **Guard** (guard, ordinator, enforcer), **Owner** (shopkeeper, keeper, a person on their own property), **Bystander** (any other). Exit: L = lend eyes and mouth, go on (borrow); U = unwind politely, then react; D = drop everything (fast exit with an animated put-down, `put.down.fast.st`). All of it is an offer to the response record by who caused it (player, friend, threat, stranger), distance gates and a cooldown (RAGE capability list 31-34, research doc A).

| Event | Bold | Timid | Guard | Owner | Bystander |
|---|---|---|---|---|---|
| weapon drawn near | stare, hand to own weapon, call out (U) | cower, back away, then leave (D) | confront, order to sheathe (U) | step behind counter, call a guard (U) | shield eyes, back away (L then U) |
| crowding (too close) | stare, step forward (L) | step aside (L) | tell to move on (U) | tell to keep out of the shop (U) | step aside (L) |
| tailing (followed) | turn and confront (U) | speed up, glance back, go to a guard (L) | stop and challenge (U) | n/a | glance back, hurry (L) |
| staring | stare back (L) | look away, shift (L) | stare, hand on belt (L) | ask what they want (U) | look away (L) |
| theft seen | call out, chase (D) | call a guard, back off (U) | arrest (D) | shout, hold out hand, demand (D) | gasp, point, fetch a guard (U) |
| property taken from hands | grab it back (D) | let go, step back (D) | demand it back (D) | grab, shout (D) | n/a |
| seat taken | stare, stand over (U) | find another seat (U) | n/a | ask to leave (U) | shrug, find another (U) |
| fight nearby | join or watch, cheer (U) | flee, cower (D) | break it up (D) | hide goods, flee behind counter (D) | back away, ring around, watch (U) |
| a blow landed on them | hit back (D) | cringe, flee (D) | strike back, shout (D) | strike back or flee (D) | cringe, flee (D) |
| body found | kneel, check, call out (U) | cover mouth, flee, call a guard (D) | kneel, check, raise the alarm (D) | call a guard (D) | step back, gather in a ring, point (U) |
| loud crash | turn, walk over (L) | flinch, turn, glance (L) | walk over, hand on weapon (U) | look to goods, glance (L) | flinch, turn (L) |
| fire | fetch water or flee (D) | flee, call out (D) | order out, help (D) | save goods or flee (D) | flee (D) |
| rain starting | hunch on (L) | run for cover (U) | stay at post (L) | pull stall cloth, close shutter (U) | cover head, hurry, shelter (U) |
| a guard passing | straighten, nod (L) | step aside, nod (L) | nod (L) | nod (L) | nod, step aside (L) |
| player naked | stare, laugh (L) | cover mouth, look away (L) | warn the player (U) | refuse to serve (L) | stare, whisper (L) |
| player bloodied | step back, stare (L) | cower, back away (U) | confront, ask (U) | refuse to serve, wary (L) | step back, whisper (L) |
| a spell cast near | step back, ready (U) | cower, shield eyes (D) | confront if hostile (U) | step behind counter (U) | back away, watch (U) |

## 6. Places and occasions

Occasion kinds: W work, M meal, L leisure, D duty, R rest, E errand. Activity numbers refer to section 2, scenes to section 4. Place kinds are Morrowind-style (some inferred from general knowledge of the setting: baker, mine, ash-covered farms).

| Place | W | M | L | D | R | E |
|---|---|---|---|---|---|---|
| bakery (inferred; or inn kitchen) | 1, 2, 11, 12 | 48; scene 12 | 46; scene 1 | | 57 | 40 |
| smithy | 3, 4, 5, 19; scene 17 | 48 | 54 | | | 40 |
| inn common room | 8, 9, 10, 38, 39; scene 10 | 47, 48, 65; scene 9, 12 | 59, 60, 61, 62, 66; scenes 11, 19, 20 | | 56 | 40 |
| inn room and home | 11, 35 | 48; scene 12 | 69, 64 | | 57, 58 | 40 |
| shop floor | 15, 16, 17, 18, 19; scene 7 | 49 | 46 | | | scene 14 |
| market stall and market street | 20, 83; scenes 7, 8 | 49, 77 | 79, 53; scenes 1, 3 | 31 | | 76, 78 |
| street stretch | 32, 7 | 49 | 50, 52, 54, 66; scenes 2, 3, 4, 15, 16 | 30, 31 | 68 | 76, 78, 80; scene 5 |
| dock and shore | 25, 26, 27, 28 ; scenes 23, 24 | 48, 49 | 51, 67, 68 | 31 | | 81, 40 |
| temple | 8, 9, 75; scene 21 | | 69 | | | |
| temple, devotion corner | | | 70, 71, 73, 74; scenes 21, 25 | | | |
| tomb and grave plot | | | 72 | | | |
| home yard and garden | 6, 7, 21, 22, 37, 36 | 48 | 52 | | 57 | |
| farm plot and herd ground | 21, 22, 23, 24, 7 | 48 | 55 | | | 76 |
| guard post and gate | 5, 41 | 48 | 53 | 30, 31, 44; scene 18, 22 | 46 | |
| mine | 29, 28 | 48 | 46 | 30 | | |
| camp | 7, 12, 33, 27 | 48; scene 12 | 55, 61, 62; scene 13 | | 68 | |
| alchemist, enchanter, library | 34, 43, 14 | | 69 | | | |
| noble house | 14 | 48 | 60, 69, 61 | 30 | 57 | |
| strider port and stops | | 49 | 81 | | | 81 |

## 7. Counts and gaps

Counts (computed from the tables above):

- Bases: 20 listed; 9 playable today (stand, walk, chair, stool, bench, floor, bed edge, bed, counter front); lean has clips and no placed spots.
- Activities: 83 rows (section 2); 9 use only moves that exist today (E), the rest need new moves.
- Moves: 358 rows in section 3; 47 have a clip slot today (mostly `life.*`, seat, carry, drink), 6 are named by a use record with no slot row, the rest are the wanted list.
- Scenes: 25. Responses: 17 events x 5 persons = 85 cells. Places: 19 rows. The file runs about 47 KB (the move tables are most of it), over the 12-16 KB aim; breadth was asked first.

Thin families, by weight of the plan (life.md section 1):

1. **Together**: 25 scenes but every one needs new two-body moves (only talk.explain, talk.listen, bow, wave, point, beckon exist); no scene exists as a runner.
2. **Reacting**: response moves are all new (cower, back away, shield eyes, stare, step aside, put down fast); `life.flinch` and `life.startle` and the `react.*` combat hits are all there is.
3. **Devotion**: 6 activities, 0 clips; all kneel or bow poses are new, and kneel has no base.
4. **Play and music**: 5 activities (dice, board, lute, song, dance), 0 clips, props (dice, lute) need class records.
5. **Upkeep and outdoors**: lamps are a code host; door, shutter, lock, rope, ash drift are not objects with uses. Stock, farm and fish work have no bound object kinds at all (only 9 prop classes exist).

Also thin: the **lie/kneel/crouch/sit-on-edge** bases (none), and **carry classes** (3 today: one_hand, pole, two_hand; tray, crate, sack, basket, bundle needed as prop classes with grips).

What Morrowind's data gives nothing to act on (inferred from the record kinds in `defs.rs` and the binding list in `object_use.ron`; I could not read the ESM here, so each needs checking against the real object census):

- **Free-standing spots** (a place marker the level or a mod binds, as `mw/lean_wall` already is): lean on a wall, lean on a rail or ledge, look at the sea, sit on a dock edge or shore, stand at a post, stand in a queue, wait at a stop, stand at a notice board, stand at a market stall, ground lie, camp sit, meditate, pray when no shrine statue is present, dance floor.
- Likely no usable object but a class bind could find one by mesh prefix: well, anvil, grindstone, forge and bellows (smithy furniture exists as records but is not classed), loom or spinning wheel, cooking pot over fire (fire records are landmarks only), oven, cauldron, bellows, alchemy apparatus, scales (the class `apparatus` and tools exist as items, not as stations), shelf (the kind gives no slot), notice boards (inferred: none), rails, fences, troughs, crop plots (an object census is needed: Morrowind farms are plain meshes), animals to feed (creatures are parked), crates and sacks (`misc_com_*` containers exist as records, not as carry props).
- **Own props that must be created by the activity** (no record to take from): dough, tray, parcel, rag, fishing rod, net, basket, quill, lute, pipe, dice, coin pile, board-game pieces. They need prop records or a spawn-at-hand rule.

Unconfirmed: whether the object census has bakers' ovens, wells and rails; the real names of the NPC classes that bake or fish (no `baker` or `fisher` class appears in `temperaments.ron`, so those use commoner, trader or publican); the `counter.table` clip names (the family exists in `defs.rs`, no slot row in `sources.ron` by this grep).
