# m2.py: milestone 2, played with keys and mouse only: from New Game to a paid job and back to the same world after a restart.
# The job is Eydis' rat hunt for the Fighters Guild in Balmora: three rats, 100 gold. PASS or FAIL per step, exit code 1 on a fail.
# (The Nerano key of the Thieves Guild needs a trader's tongue: a new character's bribes only make Sovor angrier.)
#   python bevyrrowind/tools/play/m2.py
import re, time
from drive import *
from m1 import carry_on, facts, new_game, same_world, save_and_quit, to_menu
import m1, places

GOLD = re.compile(r"Gold\D*(\d+)")
m1.DATA = OUT / time.strftime('m2-%m%d-%H%M%S')


def gold():
    return next((int(m[1]) for t in facts()['bag'] if (m := GOLD.search(t))), 0)


def has(item):
    """Whether something of that name is in the bag."""
    key('KeyI')
    seen = bool(find(item))
    key('Escape')
    return seen


def talk(name):
    """Walks up to somebody and talks; people walk on, so it turns to them again until the prompt is theirs."""
    def meet():
        if go_to(name, seconds=30) and until(lambda: find('Talk '), 1, .1):
            key('KeyE', .3)
            return until(lambda: find('Goodbye', True), 3)
    step(f'{name} talks', until(meet, 90, .1), nearest(name))


def goodbye():
    click('Goodbye', True)
    until(lambda: not find('Goodbye', True), 5)


def ask(topic, expect, choice=None):
    """Asks a topic, takes an answer by its text, and looks for words of the reply."""
    step(f'ask "{topic}"', click(topic))
    if choice:
        step(f'answer "{choice}"', click(choice))
    step(f'the reply says "{expect}"', until(lambda: find(expect), 5))


def topic(name):
    """Clicks a topic in the list on the right: the same words also stand as a heading in the talk, where a click does nothing."""
    boxes()
    rows = until(lambda: [t for t in texts() if t[2].lower() == name.lower()], 5)
    if rows:
        y, x, _ = max(rows, key=lambda t: t[1])
        click_at(x, y)
    return bool(rows)


def said(text):
    """How often `text` stands in the talk so far."""
    return sum(text in t.lower() for t in words())


def dead(record):
    """How many of `record` have died, as the game's log counts them."""
    log = (ROOT / 'bevyrrowind/target/run_dev.err.log').read_text('utf8', 'replace')
    return max((int(n) for n in re.findall(re.escape(record) + r' dead: (\d+)', log)), default=0)


def kill(name, seconds=60):
    """Fights the nearest `name` still up with the drawn weapon until one more is dead."""
    before, end = dead(name), time.time() + seconds
    while time.time() < end:
        if dead(name) > before:
            return True
        up = min((n for e in named(name) if e not in down and (p := place(e)) and (n := (math.dist(feet(), p), e, p))), default=None)
        if not up:
            return False
        if up[0] > 1.9:
            walk(up[2], 1.4, 4)
        p = place(up[1]) or up[2]
        look([p[0], p[1] + .3, p[2]], 2)
        ex('click_mouse', button='Left')
        time.sleep(.45)
        if dead(name) > before:
            down.add(up[1])
            return True
    return False


down = set()  # the bodies


def closest(frm, to):
    """(porch, door, behind) of the nearest door from `frm` to `to`. The porch is where one stands after coming out of it: the
    free side of the door. One the navmesh does not reach (yet) comes after, by distance."""
    backs = [q for _, q in places.doors(to, frm)]

    def cost(way):
        path, there = route(way[0])
        return (not there, sum(math.dist(a, b) for a, b in zip(path, path[1:])) if there else flat_dist(way[0], feet()))
    porch = lambda door: min((q for q in backs if math.dist(q, door) < 6), key=lambda q: math.dist(q, door), default=door)
    return min(((porch(d), d, q) for d, q in places.doors(frm, to)), key=cost)


def go_through(frm, to, what):
    porch, door, behind = closest(frm, to)
    step(what, walk(porch, 1, 150) and through(door, behind, 20), f'at {feet()}')


def enter(cell):
    go_through('outside', cell, f'into {cell}')


def leave(cell):
    go_through(cell, 'outside', f'out of {cell}')


def ride(operator, town):
    talk(operator)
    before = feet()
    step('the travel list opens', click('Travel', True))
    step(f'ride to {town}', click(town) and click('Yes', True) and until(lambda: in_world() and math.dist(before, feet()) > 200, 60), f'at {feet()}')


if __name__ == '__main__':
    to_menu()
    new_game()
    ride('darvame hleran', 'Balmora')
    enter('balmora, guild of fighters')
    talk('eydis fire-eye')
    ask('join the fighters guild', 'sign me up', 'sign me up')
    ask('orders', 'infestation of cave rats')
    ask('cave rat', 'journal has been updated')
    goodbye()
    leave('balmora, guild of fighters')
    enter("balmora, drarayne thelas' house")
    talk('drarayne thelas')
    ask('cave rat', 'journal has been updated')
    goodbye()
    key('KeyF')
    step('the first rat dies', kill('rat_cave_fgrh'))
