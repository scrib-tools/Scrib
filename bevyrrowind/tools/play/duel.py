# duel.py: only the last fight of m3.py, from the save a run of it left at the cave's way in (a copy: the run's own stays). About a minute.
#   python bevyrrowind/tools/play/duel.py <target/play/m3-...> [console line ...]
import re, shutil, sys, time
from pathlib import Path
from drive import *
import m1, m3

if __name__ == '__main__':
    m1.DATA = OUT / time.strftime('duel-%m%d-%H%M%S')
    shutil.copytree(Path(sys.argv[1]) / 'saves', m1.DATA / 'saves')
    (m1.DATA / 'intro_seen').touch()
    m1.carry_on()
    for line in sys.argv[2:]:
        print('CONSOLE', line, console(line), flush=True)
    key('KeyF')
    foe = until(lambda: nearest(m3.FOE), 20)
    walk(foe[1], 9, 60)
    won = m3.duel()
    print('\n'.join(re.findall(r'combat (?:swing|hit|whiff): .*', m3.log())), flush=True)
    step('she falls', won)
    stop()
