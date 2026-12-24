# m2.py: milestone 2, played with keys and mouse only: from New Game to a paid job and back to the same world after a restart.
# The job is Eydis' rat hunt for the Fighters Guild in Balmora: three rats, 100 gold. PASS or FAIL per step, exit code 1 on a fail.
# One cheat, the owner's order of 2026-12-22 for the test: the player gets HEALTH through the console after New Game, because a new
# character does not survive the rats (BG-433, open). A PASS here says nothing about the fight being fair.
# (The Nerano key of the Thieves Guild needs a trader's tongue: a new character's bribes only make Sovor angrier.)
#   python bevyrrowind/tools/play/m2.py [fair] [console line ...]   fair: no extra health, and the guard is used between swings. A line e.g. "combat.lean.enabled true": run after New Game, said in the log
import re, sys, time
from drive import *
from m1 import carry_on, facts, new_game, same_world, save_and_quit, to_menu
import m1, places

HEALTH = 500
GOLD = re.compile(r"Gold\D*(\d+)")
m1.DATA = OUT / time.strftime('m2-%m%d-%H%M%S')


def gold():
    return next((int(m[1]) for t in facts()['bag'] if (m := GOLD.search(t))), 0)


def cheat_health():
    """Extra health for the scripted player, by the console; the step fails when the game does not answer with the new number."""
    said = console(f'player->SetHealth {HEALTH}')
    # A message box still open pauses the game, and the change waits with it.
    more = lambda: not click('Ok', True, wait=.5) and any('enough' in t for t in console(f'if ( player->GetHealth >= {HEALTH} )\nMessageBox "enough"\nendif'))
    step(f'CHEAT: the player has {HEALTH} health', until(more, 20), said)


def talk(name):
    """Walks up to somebody and talks; people walk on, so it turns to them again until the prompt is theirs."""
    def meet():
        if go_to(name, seconds=30) and until(lambda: find('Talk '), 1, .1):
            key('KeyE', .3)
            return until(lambda: find('Goodbye', True), 3)
    began, start = time.time(), feet()
    go_to(name)  # the way there has its own 180 s: across a town it takes longer than the meeting
    if time.time() - began > 45:
        print(f'    {time.time() - began:.0f} s on the way, {flat_dist(start, feet()):.0f} m as the crow flies', flush=True)
    step(f'{name} talks', until(meet, 60, .1), nearest(name))


def goodbye():
    click('Goodbye', True)
    until(lambda: not find('Goodbye', True), 5)


def pick(topic):
    """Clicks a topic in the list on the right: the same words also stand as a heading in the talk, where a click does nothing."""
    boxes()
    rows = until(lambda: [t for t in texts() if t[2].lower() == topic.lower()], 5)
    if rows:
        y, x, _ = max(rows, key=lambda t: t[1])
        click_at(x, y)
    return bool(rows)


def ask(topic, expect, choice=None):
    """Asks a topic, takes an answer by its text, and looks for words of the reply."""
    step(f'ask "{topic}"', pick(topic))
    if choice:
        step(f'answer "{choice}"', click(choice))
    step(f'the reply says "{expect}"', until(lambda: find(expect), 5))


def dead(record):
    """How many of `record` have died, as the game's log counts them."""
    log = (ROOT / 'bevyrrowind/target/run_dev.err.log').read_text('utf8', 'replace')
    return max((int(n) for n in re.findall(re.escape(record) + r' dead: (\d+)', log)), default=0)


def bodies():
    """The entities that have died, by the game's log ("combat: 77589v2 died"; BRP counts an entity's index down from the top)."""
    log = (ROOT / 'bevyrrowind/target/run_dev.err.log').read_text('utf8', 'replace')
    return {(int(v) << 32) + 0xFFFFFFFF - int(i) for i, v in re.findall(r'combat: (\d+)v(\d+) died', log)}


def locked():
    """Whether the lock-on dot is on somebody."""
    marks = named('lock marker')
    r = marks and call('world.get_components', {'entity': marks[0], 'components': [SHOWN]}).get('result')
    return bool(r and one(r['components'].get(SHOWN, False)))


def blows():
    """How many blows the game's log has landed so far, on anybody."""
    return (ROOT / 'bevyrrowind/target/run_dev.err.log').read_text('utf8', 'replace').count('combat hit: ')


def guard_a_blow(holds=2, hold=1.0):
    """Holds the guard until a blow has landed on it, or `holds` holds long: then it is the player's turn."""
    before = blows()
    for _ in range(holds):
        ex('send_mouse_button', button='Right', duration_ms=int(hold * 1000))
        time.sleep(hold)
        if blows() > before:
            return


def kill(name, seconds=90, guard=False):
    """Fights the nearest `name` still up with the drawn weapon until one more is dead, locked on as a player would be.
    `guard`: takes the enemy's blow on the guard and answers it with two swings."""
    before, end = dead(name), time.time() + seconds
    down, rounds = bodies(), 0
    while time.time() < end:
        if dead(name) > before:
            return True
        if find('You have died'):
            return False
        up = min((n for e in named(name) if e not in down and (p := place(e)) and (n := (math.dist(feet(), p), e, p))), default=None)
        if not up:
            return False
        if up[0] > 1.9 and not locked():
            walk(up[2], 1.4, 4)
        p = place(up[1]) or up[2]
        if not locked():
            look([p[0], p[1] + .3, p[2]], 2)
            ex('click_mouse', button='Middle')
        # Up to the target; not locked, a swing goes where one walks, not where one looks.
        far = max(0, math.dist(feet(), p) - 1.6)
        ex('send_keys', keys=['KeyW'], duration_ms=int(min(1000, 150 + far * 300)))
        time.sleep(min(1, far * .3))
        # The first swings are the player's; from then on the enemy's blow is waited for.
        if guard and rounds:
            guard_a_blow()
        rounds += 1
        # At a person's pace: every question to the game between two swings gives the rat another bite.
        for _ in range(2 if guard else 3):
            ex('click_mouse', button='Left')
            time.sleep(.55)
    return False


RAT, GUILD = 'rat_cave_fgrh', 'balmora, guild of fighters'
HOUSE, STORE = "balmora, drarayne thelas' house", "balmora, drarayne thelas' storage"


def closest(frm, to, who=None):
    """(porch, door, behind) of the nearest door from `frm` to `to`. The porch is where one stands after coming out of it: the
    free side of the door. One the navmesh does not reach (yet) comes after, by distance. `who`: rather the door that opens on that person's storey."""
    backs = [q for _, q in places.doors(to, frm)]

    goal = who and places.person(who)[1]

    def cost(way):
        if goal:
            return flat_dist(way[2], goal) + 5 * abs(way[2][1] - goal[1])
        path, there = route(way[0])
        return (not there, sum(math.dist(a, b) for a, b in zip(path, path[1:])) if there else flat_dist(way[0], feet()))
    porch = lambda door: min((q for q in backs if math.dist(q, door) < 6), key=lambda q: math.dist(q, door), default=door)
    return min(((porch(d), d, q) for d, q in places.doors(frm, to)), key=cost)


def go_through(frm, to, what, who=None):
    porch, door, behind = closest(frm, to, who)
    step(what, walk(porch, 1, 150) and through(door, behind, 20), f'at {feet()}')


def enter(cell, who=None):
    go_through('outside', cell, f'into {cell}', who)


def open_inner(cell, piece):
    """Opens a door inside a house that swings on its hinge."""
    here = [(i, p) for s, i, p, g, _ in places.refs() if s == cell and not g]
    hinge = next(p for i, p in here if i == piece)  # the frame's place is the middle of the leaf
    door = min((p for i, p in here if 'doorjamb' in i), key=lambda p: math.dist(p, hinge), default=hinge)
    for _ in range(4):  # somebody may stand in the way for a while
        walk([door[0], feet()[1], door[2]], 1.6, 8)
        if seen := aim_at_door(door, 'Close Door'):  # "Close Door": somebody else has opened it
            if seen == 'Open':
                key('KeyE', 1.5)
            break
    step(f'the inner door opens ({piece})', seen)


def leave(cell):
    go_through(cell, 'outside', f'out of {cell}')


def ride(operator, town):
    talk(operator)
    before = feet()
    step('the travel list opens', click('Travel', True))
    step(f'ride to {town}', click(town) and click('Yes', True) and until(lambda: in_world() and math.dist(before, feet()) > 200, 60), f'at {feet()}')


def job(fair):
    """From the first village to the pay: the ride, the guild joined, three rats, 100 gold. Ends in the guild's hall."""
    ride('darvame hleran', 'Balmora')
    enter(GUILD, 'eydis fire-eye')
    talk('eydis fire-eye')
    ask('join the fighters guild', 'sign me up', 'sign me up')
    ask('orders', 'infestation of cave rats')
    ask('cave rat', 'journal has been updated')
    goodbye()
    leave(GUILD)
    enter(HOUSE)
    talk('drarayne thelas')
    ask('cave rat', 'journal has been updated')
    goodbye()
    open_inner(HOUSE, 'in_hlaalu_door')
    key('KeyF')
    step('the first rat dies', kill(RAT, guard=fair))
    key('KeyF')
    leave(HOUSE)
    key('KeyF')  # drawn before the door: two rats wait right behind it
    enter(STORE)  # locked: her key is in the bag
    step('the second rat dies', kill(RAT, guard=fair))
    step('the third rat dies', kill(RAT, guard=fair))
    step('the game counted three', dead(RAT) == 3, dead(RAT))
    key('KeyF')
    leave(STORE)
    before = gold()
    enter(HOUSE)
    talk('drarayne thelas')
    ask('cave rat', 'journal has been updated')
    goodbye()
    step('she pays 100 gold', gold() == before + 100, f'{before} -> {gold()}')
    leave(HOUSE)
    enter(GUILD, 'eydis fire-eye')
    talk('eydis fire-eye')
    ask('cave rat', 'journal has been updated')
    goodbye()


if __name__ == '__main__':
    lines, fair = [a for a in sys.argv[1:] if a != 'fair'], 'fair' in sys.argv[1:]
    how = 'fair' if fair else f'cheated: {HEALTH} health'
    print(f'RUN ({how}; BG-433 is open)', flush=True)
    to_menu()
    new_game()
    if not fair:
        cheat_health()
    for line in lines:
        print('CONSOLE', line, console(line), flush=True)
    job(fair)
    first = facts()
    save_and_quit()
    carry_on()
    same_world(first)
    print(f'milestone 2 PASS ({how})')
    stop()
