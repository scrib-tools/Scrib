# duel.py: only the last fight of m3.py, from the save a run of it left at the cave's way in (a copy: the run's own stays). About a minute.
#   python bevyrrowind/tools/play/duel.py <target/play/m3-...> [--guarded] [console line ...]
# `--guarded`: the spell of m3.py --guarded comes first; without it this fight has no cast.
import re, shutil, sys, time
from pathlib import Path
from drive import *
import m1, m3

if __name__ == '__main__':
    m1.DATA = OUT / time.strftime('duel-%m%d-%H%M%S')
    shutil.copytree(Path(sys.argv[1]) / 'saves', m1.DATA / 'saves')
    (m1.DATA / 'intro_seen').touch()
    m1.carry_on()
    for line in [a for a in sys.argv[2:] if a != '--guarded']:
        print('CONSOLE', line, console(line), flush=True)
    key('KeyF')
    foe = until(lambda: nearest(m3.FOE), 20)
    walk(foe[1], 9, 60)
    if '--guarded' in sys.argv:
        step('a spell leaves the hand, cast behind the guard', m3.cast_guarded(), stop_on_fail=False)
    won = m3.duel()
    print('\n'.join(re.findall(r'combat (?:swing|hit|whiff): .*', m3.log())), flush=True)
    step('she falls', won)
    stop()
