# breaks.py: a player breaks a crate, a barrel and a pot with a club in the touch lab (C14, IN-BREAK). About a minute.
#   python bevyrrowind/tools/play/breaks.py
import re, sys, time
from drive import *

START, THINGS = (0, 0, 3), {'crate': (5, 0, 5), 'barrel': (6.6, 0, 5), 'pot': (8.1, .7, 5)}


def log():
    return re.sub(r'\x1b\[[0-9;]*m', '', (ROOT / 'bevyrrowind/target/run_dev.err.log').read_text('utf8', 'replace'))


broken = lambda: re.findall(r'break [0-9a-f]+ stage \d+: \w+|spill [0-9a-f]+: .*', log())

if __name__ == '__main__':
    step('the lab opens', start(OUT / time.strftime('breaks-%m%d-%H%M%S'), 'scene', 'level-touch-lab') and until(in_world, 120))
    time.sleep(2)
    off = [a - b for a, b in zip(feet(), START)]
    key('KeyF')
    shot('breaks-before')
    for name, at in THINGS.items():
        at = [a + b for a, b in zip(at, off)]
        before, end = len(broken()), time.time() + 20
        walk([at[0], at[1], at[2] - 1.1], .35, 15)
        while time.time() < end and len(broken()) == before:
            look([at[0], at[1] + .3, at[2]], 2)
            ex('send_keys', keys=['KeyW'], duration_ms=60)
            ex('click_mouse', button='Left')
            time.sleep(.8)
        step(f'the {name} breaks', len(broken()) > before, broken()[before:], stop_on_fail=False)
        shot(f'breaks-{name}')
    print('\n'.join(sorted(set(re.findall(r'(?:WARN|ERROR) .*', log())))[:30]), flush=True)
    stop()
