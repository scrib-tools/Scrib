# m4.py: milestone 4, played with keys and mouse only: from New Game to a fight in gear the player has earned. The first smuggler of the
# cave falls and is searched, the first job is done and paid, her things are sold, a shield is bought and worn, then the second smuggler of
# the same cave. No console, no extra health: who dies loads the last save, as a player would, and the count of deaths is printed.
# Not in it: ten lessons and the level-up cost more gold than this earns (their steps: m45.py). About fifteen minutes. Exit code 1 on a fail.
#   python bevyrrowind/tools/play/m4.py [console line ...]     a line, e.g. "set combat.lean.enabled true": a setting, run after New Game, said in the log
import re, sys, time
from drive import *
from m1 import new_game, save, to_menu
from m2 import dead, go_through, gold, goodbye, job, ride, talk
from m3 import CAVE, FOE, duel, hits_by
import m1

SECOND, SMITH, TRAINER, TOWN = 'melar baram', 'wayn', 'hasphat antabolis', 'Seyda Neen'
WARES = ['Chitin Dagger', 'Netch Leather Boots', 'Common Shirt', 'Common Pants']  # what the first smuggler carries
GEAR = ['Steel Tower Shield']  # what the guild's smith has and a first job pays for
STEPS = (.2, .3, -27.8), (-1.6, -2.8, -30.2)  # the wooden steps down to the second one: the navmesh has a gap in them (BG-568)
deaths = 0


def down(who):
    """Down the steps by hand, until `who` is near or the lower floor is reached."""
    if feet()[1] < -2.3 or not walk(STEPS[0], .5, 60):
        return
    for _ in range(8):
        look([STEPS[1][0], camera()[0][1], STEPS[1][2]], 2)
        press('KeyW', ms=350)
        if feet()[1] < -2.3 or (nearest(who) or (0,))[0] < 5:
            return


def fight(who, tries=5):
    """Goes to `who` with the drawn weapon until they are dead. A death loads the last save; `tries` deaths are a fail."""
    global deaths
    for _ in range(tries):
        key('KeyF')
        foe = until(lambda: nearest(who), 20)
        step(f'{who} is there', foe)
        before = len(hits_by(who))
        if who == SECOND:
            down(who)
            foe = nearest(who)
        end = time.time() + 90
        while time.time() < end and foe and foe[0] > 7:  # they come too: a look every two seconds, else the first blow falls on the way
            walk(foe[1], 6, 2 if foe[0] < 15 else 20)
            foe = nearest(who)
        won = duel(150, who)
        took = [(round(d, 1), how) for d, how in hits_by(who)[before:]]
        print(time.strftime('%T'), 'blows of', who, took, flush=True)
        if won and not find('You have died'):
            key('KeyF')
            return True
        if until(lambda: find('You have died'), 5):
            deaths += 1
            step('load after a death', click('Load the most recent save') and until(in_world, 90), f'death {deaths}')
        else:
            key('KeyF')
    return False


def search(who):
    """Searches a body and takes all of it."""
    def prompt():
        body = nearest(who)
        if body and body[0] > 1.6:
            walk(body[1], 1.2, 8)
            body = nearest(who)
        if not body:
            return False
        for up in (.1, .3, 0):  # it lies on the floor
            look([body[1][0], body[1][1] + up, body[1][2]])
            if until(lambda: find('Search'), .5, .1):
                return True
    step(f'the body of {who} can be searched', until(prompt, 40, .1), nearest(who))
    key('KeyE')
    step('all of it is taken', click('Take all', True))
    time.sleep(.5)
    if find('Inventory', True):
        press('Escape')
    step('back in play', until(in_world, 5))


def row(name, mine):
    """Clicks an item in the shop: the merchant's list is on the left, the player's on the right, the deal between them."""
    for _ in range(30):
        all_ = texts()
        accept = next((t for t in all_ if t[2] == 'Accept'), None)
        rows = [t for t in all_ if t[2] == name]
        if not accept or not rows:
            return False
        y, x, _ = (max if mine else min)(rows, key=lambda t: t[1])
        if (x > accept[1]) != mine:  # only the line on the bar is left
            return False
        if 80 < y < accept[0]:
            click_at(x, y)
            return True
        ex('move_mouse', position=[x, accept[0] - 60])
        ex('scroll_mouse', x=0, y=-2 if y > 80 else 2, unit='Line')
        time.sleep(.25)
    return False


def deal(names, mine, tries=3):
    """Stages the named things and accepts. Returns the names that went on the bar."""
    talk(SMITH)
    step('barter opens', click('Barter', True) and until(lambda: find('Accept', True), 5))
    staged = [n for n in names if row(n, mine)]
    time.sleep(.5)
    print(time.strftime('%T'), 'the deal', [t for t in words() if 'Gold after' in t or 'You ' in t or t.startswith(('Buy', 'Sell', 'Your gold'))], flush=True)
    if staged:
        done = any(click('Accept', True) and until(lambda: not find('Accept', True), 3) for _ in range(tries))
        step('the smith takes the deal', done, staged)
    else:
        shot('m4-nothing')
        press('Escape')
    goodbye()
    return staged


def lesson():
    """Buys the dearest lesson the purse can pay. Ten lessons in the class's skills cost about 3,600 gold, so the level itself is not in this run."""
    talk(TRAINER)
    step('training opens', click('Training', True) and until(lambda: find('Your gold'), 5))
    had, rows = gold(), {}
    all_ = texts()
    for y, x, name in all_:  # a row is a skill's name with its price on the same line
        price = [t[2] for t in all_ if abs(t[0] - y) < 12 and t[1] > x and re.fullmatch(r'\d+( gold)?', t[2])]
        if price and re.match(r'[A-Z][a-z]', name):
            rows[name] = int(price[0].split()[0])
    print(time.strftime('%T'), 'lessons', rows, 'gold', had, flush=True)
    can = [n for n, p in rows.items() if p <= had]
    if not can:
        shot('m4-lesson')
        step('a lesson the purse can pay', False, [t for t in words()][:60])
    skill = max(can, key=rows.get)
    click(skill)
    until(lambda: find('Yes', True), 2, .1)
    click('Yes', True)
    step(f'a lesson in {skill} is paid', until(lambda: gold() == had - rows[skill], 5), f'{had} -> {gold()}')
    click('Close', True)
    time.sleep(.6)
    goodbye()


def wear(name):
    """Opens the bag and goes right through the clothes and armour until the focused thing is `name`, then puts it on."""
    key('KeyI')
    click('Apparel', True, wait=2)
    for _ in range(20):
        if find(name):
            break
        press('ArrowRight')
        time.sleep(.3)
    step(f'the bag shows {name}', find(name) and find('Wear', True))
    press('Enter')
    time.sleep(.5)
    shot('m4-worn')
    press('Escape')
    said = (ROOT / 'bevyrrowind/target/run_dev.err.log').read_text('utf8', 'replace')
    step(f'{name} is worn', 'steel_towershield: equipped' in said)


if __name__ == '__main__':
    m1.DATA = OUT / time.strftime('m4-%m%d-%H%M%S')
    to_menu()
    new_game()
    for line in sys.argv[1:]:
        print('CONSOLE', line, console(line), flush=True)
    start_gold = gold()
    go_through('outside', CAVE, 'into the cave')
    step('the first smuggler falls', fight(FOE), f'{deaths} deaths')
    search(FOE)
    step('her gold is in the bag', gold() >= start_gold, f'{start_gold} -> {gold()}')
    go_through(CAVE, 'outside', 'out of the cave')
    save()
    press('Escape')
    job(fair=True)
    had = gold()
    sold = deal(WARES, mine=True)
    step('the sale paid', sold and gold() > had, f'{had} -> {gold()}, sold {sold}')
    had = gold()
    step('gear is bought', deal(GEAR, mine=False) == GEAR and gold() < had, f'{had} -> {gold()}')
    wear(GEAR[0])
    save()
    press('Escape')
    go_through('balmora, guild of fighters', 'outside', 'out of the guild')
    ride('selvil sareloth', TOWN)
    go_through('outside', CAVE, 'into the cave again')
    step('the second smuggler falls', fight(SECOND), f'{deaths} deaths in all')
    print(f'milestone 4 PASS, without lessons and level-up ({deaths} deaths)')
    stop()
