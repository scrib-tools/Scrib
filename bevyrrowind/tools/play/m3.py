# m3.py: milestone 3, played with keys and mouse only: from New Game into the smugglers' cave outside the first village. Lose a fight there
# (guarded first, then not), die, load, try again: cast at her, win with the sword, walk out. PASS or FAIL per step, exit code 1 on a fail.
#   python bevyrrowind/tools/play/m3.py [--guarded] [console line ...]
# `--guarded`: the cast of the last fight waits behind the guard for the end of her chain, as the swings do. Easier than without: count apart.
import re, sys, time
from drive import *
from m1 import new_game, to_menu
from m2 import dead, go_through, locked
import m1

m1.DATA = OUT / time.strftime('m3-%m%d-%H%M%S')
CAVE, FOE = 'addamasartus', 'tanisie verethi'
HIT = re.compile(r'combat hit: (.+?) hit \d+ on (.+?): ([\d.]+) (.*)')


def log():
    return re.sub(r'\x1b\[[0-9;]*m', '', (ROOT / 'bevyrrowind/target/run_dev.err.log').read_text('utf8', 'replace'))


def hits_by(name):
    """(damage, guard and tier) of every hit `name` has landed."""
    return [(float(h[2]), h[3]) for h in HIT.findall(log()) if h[0].lower().startswith(name)]


def face_foe(close=True, who=FOE):
    """Locked on her as a player would be; `close`: also walks up to her."""
    foe = nearest(who)
    if close and foe and foe[0] > 2:
        walk(foe[1], 1.6, 6)
    if foe and not locked():
        look([foe[1][0], foe[1][1] + 1.2, foe[1][2]], 2)
        ex('click_mouse', button='Middle')
        until(locked, .8, .05)  # its mark takes a moment; a second click before it shows would let go again
    return foe


def stand(done, seconds, guard):
    """Stands before the smuggler until `done`, with the guard held or without; the hits taken meanwhile."""
    before, end, held = len(hits_by(FOE)), time.time() + seconds, 0
    # Locked on before the guard goes up: a guard turns to the locked enemy, else it stays where the body faces (BG-436).
    if guard:
        until(lambda: face_foe(close=False) and locked(), 5, .1)
    while time.time() < end and not find('You have died') and not done(hits_by(FOE)[before:]):
        # One press held to the end, as a player holds it: letting go between two swings lets one through (BG-429).
        if guard and not held:
            ex('send_mouse_button', button='Right', duration_ms=int(seconds * 1000))
            held = 1
            time.sleep(.5)
            shot('m3-guard')
        face_foe(close=not guard)
        time.sleep(.2)
    if not find('You have died'):
        print(console('ai.near 8'), flush=True)  # a foe that stopped: what it thinks (BG-435)
    return hits_by(FOE)[before:]


def cast_guarded(who=FOE, seconds=20):
    """Guards her blows until her chain of them is over, then casts in the pause. True once the spell has left the hand."""
    swings = lambda: log().count(f'combat hit: {who}') + log().count(f'combat whiff: {who}')
    until(lambda: face_foe(False, who) and locked(), 5, .1)  # before the guard goes up (BG-436)
    casts, seen, last, end = log().count('leaves the hand'), swings(), None, time.time() + seconds
    ex('send_mouse_button', button='Right', duration_ms=int(seconds * 1000))
    while time.time() < end and not (last and time.time() - last > .7):
        if (n := swings()) > seen:
            seen, last = n, time.time()
        time.sleep(.05)
    ex('send_mouse_button', button='Right', duration_ms=20)
    time.sleep(.1)
    press('KeyX')
    return until(lambda: log().count('leaves the hand') > casts, 6, .05)


def duel(seconds=90, who=FOE):
    """Wins the fight as a careful player does: guards her blows until her chain of them is over, then answers with two swings."""
    # Lines, not the number in them: after a quickload the game counts from 0 again, and a second win read as a lost fight (BG-575).
    falls = lambda: log().count(f'{who} dead: ')
    before, end = falls(), time.time() + seconds
    swings = lambda: log().count(f'combat hit: {who}') + log().count(f'combat whiff: {who}')
    while time.time() < end and falls() == before and not find('You have died'):
        face_foe(not locked(), who)
        if not until(lambda: locked() or face_foe(False, who) and locked(), 2, .05):
            continue  # a guard without the lock stays where the body faces: her blows came from the back (BG-436)
        ex('send_mouse_button', button='Right', duration_ms=4000)
        seen, last, hold = swings(), None, time.time() + 4
        while time.time() < hold and not (last and time.time() - last > .7):
            if (n := swings()) > seen:
                seen, last = n, time.time()
            time.sleep(.05)
        ex('send_mouse_button', button='Right', duration_ms=20)
        time.sleep(.1)
        foe = nearest(who)
        far = max(0, foe[0] - 1.6) if foe else 0
        ex('send_keys', keys=['KeyW'], duration_ms=int(min(600, 100 + far * 300)))
        for _ in range(2):
            ex('click_mouse', button='Left')
            time.sleep(.5)
    return falls() > before


if __name__ == '__main__':
    guarded_cast = '--guarded' in sys.argv
    to_menu()
    new_game()
    for line in [a for a in sys.argv[1:] if a != '--guarded']:
        print('CONSOLE', line, console(line), flush=True)
    go_through('outside', CAVE, 'into the cave')
    inside = feet()
    key('KeyF')
    foe = until(lambda: nearest(FOE), 20)
    step('the smuggler is there', foe, foe)
    walk(foe[1], 8, 60)
    step('she attacks on sight', until(lambda: hits_by(FOE) or (n := nearest(FOE)) and n[0] < 5, 30, .1), nearest(FOE))
    guarded = stand(lambda h: sum('Held' in t for _, t in h) >= 3, 25, True)
    step('three hits on a held guard', sum('Held' in t for _, t in guarded) >= 3, guarded)
    ex('send_mouse_button', button='Right', duration_ms=50)
    bare = stand(lambda h: False, 120, False)
    step('without a guard the player dies', until(lambda: find('You have died'), 10), bare)
    step('load the most recent save', click('Load the most recent save') and until(in_world, 90), f'at {feet()}')
    step('alive again at the way in', flat_dist(feet(), inside) < 8, f'{flat_dist(feet(), inside):.1f} m')
    key('KeyF')
    foe = until(lambda: nearest(FOE), 20)
    walk(foe[1], 9, 60)  # from afar: a cast in her reach is two free blows for her
    if guarded_cast:
        step('a spell leaves the hand, cast behind the guard', cast_guarded(), stop_on_fail=False)
    else:
        face_foe(close=False)
        casts = log().count('leaves the hand')
        press('KeyX')
        step('a spell leaves the hand', until(lambda: log().count('leaves the hand') > casts, 6), stop_on_fail=False)
    step('she falls', duel(), hits_by(FOE)[-8:])
    key('KeyF')
    go_through(CAVE, 'outside', 'out of the cave')
    print('milestone 3 PASS')
    stop()
