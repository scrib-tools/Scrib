# untried.py: small things that only had headless tests, once each in the real game. Places and gold come from the console, so it proves
# the steps, not the way to them. About a minute a part, with the start of the game.
#   python bevyrrowind/tools/play/untried.py [putdown] [arch] [jail]     jail starts the game twice
import re, sys, time
from drive import *
import m1, m45, places

LOG = ROOT / 'bevyrrowind/target/run_dev.err.log'
HOUSE_OF = 'active_cauldron_balyn'  # a thing in a house with plates and bowls that stand free
ARCH = (-305.5, 8.6, 255.6)  # by the strider port of Balmora, where the walk once wedged itself (BG-421)


def log():
    return re.sub(r'\x1b\[[0-9;]*m', '', LOG.read_text('utf8', 'replace'))


def new():
    m1.DATA = OUT / time.strftime('untried-%m%d-%H%M%S')
    m1.to_menu()
    m1.new_game()


def said(*wanted):
    return [t for t in words() if any(w in t for w in wanted)]


def putdown():
    """Carries a breakable thing, puts it down with the key, and finds it whole."""
    house, at = places.person(HOUSE_OF)
    console(f'coc "{house}"')
    step('in the house', until(lambda: in_world() and math.dist(feet(), at) < 30, 40))
    time.sleep(2)
    things = sorted((math.dist(feet(), p), p, i) for s, i, p, _, _ in places.refs() if s == house and re.match('misc_de_(goblet|pitcher|bowl)', i))
    for _, p, name in things[:6]:
        walk(p, 1.2, 12, run=False)
        if until(lambda: look([p[0], p[1] + .05, p[2]]) and said('Carry'), 2, .2):
            break
    step('a thing offers Carry', said('Carry'), (name, said('Carry', 'Take', 'Steal')))
    broken = len(re.findall(r'break [0-9a-f]+ stage', log()))
    y, x, prompt = next(t for t in texts() if 'Carry' in t[2])
    print('   the prompt:', [t for t in texts() if abs(t[0] - y) < 40], flush=True)
    press('KeyE')
    step('in the hands: the keys are named', until(lambda: said('Put down'), 3, .1), said('Throw', 'Put down'))
    shot('untried-carried')
    ex('send_keys', keys=['KeyS'], duration_ms=400)
    time.sleep(.8)
    press('KeyE')
    step('put down: the hands are free', until(lambda: not said('Put down'), 3, .1))
    time.sleep(1.5)
    step('and it is whole', len(re.findall(r'break [0-9a-f]+ stage', log())) == broken)
    shot('untried-put-down')


def arch():
    """"I am stuck" from the archway by the strider port."""
    console('coc "Balmora"')
    step('in Balmora', until(lambda: in_world() and flat_dist(feet(), ARCH) < 400, 60))
    time.sleep(3)
    m45.beside_place((ARCH[0] + 1.2, ARCH[1], ARCH[2] - 1.2))
    was = feet()
    free = {}
    for k in ('KeyW', 'KeyA', 'KeyS', 'KeyD'):
        a = feet()
        ex('send_keys', keys=[k], duration_ms=500)
        time.sleep(.7)
        free[k] = round(flat_dist(a, feet()), 2)
    print('   stood at', [round(v, 1) for v in was], 'a step each way moves', free, flush=True)
    shot('untried-arch')
    a = feet()
    press('Escape')
    step('it asks', m1.opens('I am stuck', 'Yes'))
    click('Yes', True)
    time.sleep(2)
    boxes()
    b = feet()
    step('it moved, not far', .3 < math.dist(a, b) < 20, f'{math.dist(a, b):.1f} m to {[round(v, 1) for v in b]}', stop_on_fail=False)
    goal = places.doors('outside', 'balmora, guild of fighters')[0][0]
    step('the guild can be walked to from there', until(lambda: route(goal)[1], 10), stop_on_fail=False)
    before = feet()
    walk(goal, 1.5, 12)
    step('and one walks on', flat_dist(before, feet()) > 10, f'{flat_dist(before, feet()):.0f} m in 12 s', stop_on_fail=False)
    shot('untried-arch-after')


def jail():
    """A quick save while the sentence is served; the game is started again, and the sentence is served there."""
    console('player->SetHealth 500')
    m45.caught()
    day = status()['date']
    click('Go to Jail')
    if until(lambda: find('Goodbye', True), 2):
        click('Goodbye', True)
    step('the sentence begins', until(lambda: 'crime: jail ' in log(), 15, .1), re.findall(r'crime: jail .*', log()))
    files = lambda: {str(p): p.stat().st_mtime for p in m1.DATA.glob('saves/**/*.sfsave')}
    before, end = files(), time.time() + 11
    while time.time() < end and files() == before:
        press('F5', ms=60)
        time.sleep(.7)
    step('saved in jail', files() != before and status()['date'][:16] == day[:16], status()['date'])
    step('before it was served', 'crime: jail served' not in log())
    stop()
    m1.to_menu()
    step('Continue', click('Continue', True) and until(lambda: 'crime: jail ' in log(), 120), re.findall(r'crime: jail .*', log()))
    step('the rest is served', until(lambda: 'crime: jail served' in log(), 40), re.findall(r'crime: jail .*', log()))
    step('the days have passed and the player is free', until(lambda: in_world() and status()['date'][:16] != day[:16], 20), f"{day} -> {status()['date']}")
    a = feet()
    walk([a[0] + 2, a[1], a[2]], .5, 4) or walk([a[0] - 2, a[1], a[2]], .5, 4)
    step('and walks', flat_dist(a, feet()) > .5, stop_on_fail=False)
    shot('untried-jail')


if __name__ == '__main__':
    open_ = False
    for part in sys.argv[1:] or ('putdown', 'arch', 'jail'):
        if not open_:
            new()
            open_ = True
        print(time.strftime('%T'), '=====', part, flush=True)
        globals()[part]()
    bad = [l[:260] for l in log().splitlines() if ' ERROR ' in l or 'panicked' in l]
    print(len(bad), 'errors in the log', *bad[:10], sep='\n  ')
    stop()
