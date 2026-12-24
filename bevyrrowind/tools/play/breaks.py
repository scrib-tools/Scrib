# breaks.py: a player breaks a crate, a barrel and a pot with a club in the touch lab (C14, IN-BREAK). About a minute.
#   python bevyrrowind/tools/play/breaks.py
import re, sys, time
from drive import *

THINGS = {'crate': (5, 0, 5), 'barrel': (6.6, 0, 5), 'pot': (8.1, .7, 5)}  # world metres: the level's own numbers
BLOWS = 14  # a crate has 15 health; what a starting character does with a club is measured here


def log():
    return re.sub(r'\x1b\[[0-9;]*m', '', (ROOT / 'bevyrrowind/target/run_dev.err.log').read_text('utf8', 'replace'))


broken = lambda: re.findall(r'break [0-9a-f]+ stage \d+: \w+|spill [0-9a-f]+: .*', log())

if __name__ == '__main__':
    step('the lab opens', start(OUT / time.strftime('breaks-%m%d-%H%M%S'), 'scene', 'level-touch-lab') and until(in_world, 120))
    time.sleep(2)
    key('KeyF')
    for name, at in THINGS.items():
        before, n = len(broken()), 0
        walk([at[0], 0, at[2] + 1.0], .2, 8, run=False)
        while n < BLOWS and len(broken()) == before:
            look([at[0], at[1] + .3, at[2]], 2)
            press('KeyW')  # in third person a swing goes where the body faces, not where the camera looks
            time.sleep(.3)
            ex('click_mouse', button='Left')
            n += 1
            time.sleep(.8)
        step(f'the {name} breaks', len(broken()) > before, (f'{n} blows', broken()[before:]), stop_on_fail=False)
        shot(f'breaks-{name}')
    print('\n'.join(sorted(set(re.findall(r'ERROR .*', log())))[:10]), flush=True)
    stop()
