# guard.py: what a held guard takes off a creature's bite (BG-429). Loads a COPY of a saves folder whose newest save stands in Drarayne's
# house before the rat, walks up to the rat and lets it bite: first with the guard held the whole time, then without one. Nobody swings.
# Prints the game's own `combat hit` lines of both halves. About a minute.
#   python bevyrrowind/tools/play/guard.py <user data folder>
import re, shutil, sys, time
from drive import *
import m1, m2


def hits():
    log = (ROOT / 'bevyrrowind/target/run_dev.err.log').read_text('utf8', 'replace')
    return re.findall(r'combat hit: (\S.*? hit \d+ on .*)', re.sub(r'\x1b\[[0-9;]*m', '', log))


def bitten(seconds, guard):
    """Stands before the rat, locked on, for `seconds`; the hits of that time."""
    before, end, held = len(hits()), time.time() + seconds, 0
    while time.time() < end and not find('You have died'):
        rat = nearest(m2.RAT)
        if rat and rat[0] > 1.7:
            walk(rat[1], 1.4, 6)
        if rat and not m2.locked():
            look([rat[1][0], rat[1][1] + .3, rat[1][2]], 2)
            ex('click_mouse', button='Middle')
        if guard and time.time() > held:
            ex('send_mouse_button', button='Right', duration_ms=3000)
            held = time.time() + 3.05
        time.sleep(.2)
    print('GUARD HELD' if guard else 'NO GUARD', '| rat at', nearest(m2.RAT), flush=True)
    print('\n'.join(hits()[before:]), flush=True)
    shot('guard-held' if guard else 'guard-bare')


if __name__ == '__main__':
    m1.DATA = OUT / time.strftime('guard-%m%d-%H%M%S')
    shutil.copytree(sys.argv[1], m1.DATA)
    m1.carry_on()
    m2.open_inner(m2.HOUSE, 'in_hlaalu_door')
    key('KeyF')
    shot('guard-door')
    bitten(20, True)
    time.sleep(3)
    bitten(12, False)
    print('END', flush=True)
    stop()
