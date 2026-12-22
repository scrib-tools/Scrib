# guard.py: what a held guard takes off a creature's bite (BG-429). Loads a COPY of a saves folder whose newest save stands in Drarayne's
# house before the rat, walks up to the rat and lets it bite: first with the guard held the whole time, then without one. Nobody swings.
# Prints the game's own `combat hit` lines of both halves. About a minute.
#   python bevyrrowind/tools/play/guard.py <user data folder> [bare]
import re, shutil, sys, time
from drive import *
import m1, m2


def hits():
    log = (ROOT / 'bevyrrowind/target/run_dev.err.log').read_text('utf8', 'replace')
    return re.findall(r'combat hit: (\S.*? hit \d+ on .*)', re.sub(r'\x1b\[[0-9;]*m', '', log))


def bitten(seconds, guard):
    """Stands still before the rat, locked on, for `seconds`; the hits of that time and what the rat thinks at the end. The guard is one
    single hold: nothing else is pressed or asked meanwhile."""
    rat = nearest(m2.RAT)
    if rat[0] > 1.7:
        walk(rat[1], 1.4, 6)
    rat = nearest(m2.RAT)
    if not m2.locked():
        look([rat[1][0], rat[1][1] + .3, rat[1][2]], 2)
        ex('click_mouse', button='Middle')
    if guard:
        ex('send_mouse_button', button='Right', duration_ms=int(seconds * 1000))
        time.sleep(.5)
    before = len(hits())
    time.sleep(seconds - .5)
    print('GUARD HELD' if guard else 'NO GUARD', '| rat at', nearest(m2.RAT), flush=True)
    print('\n'.join(hits()[before:]), flush=True)
    print('\n'.join(console('ai.near 6')), flush=True)
    shot('guard-held' if guard else 'guard-bare')


if __name__ == '__main__':
    m1.DATA = OUT / time.strftime('guard-%m%d-%H%M%S')
    shutil.copytree(sys.argv[1], m1.DATA)
    m1.carry_on()
    m2.open_inner(m2.HOUSE, 'in_hlaalu_door')
    key('KeyF')
    shot('guard-door')
    # "bare": without the guard first, so the order of the two halves is not what is measured.
    for guard in (False, True) if 'bare' in sys.argv else (True, False):
        bitten(10, guard)
    print('END', flush=True)
    stop()
