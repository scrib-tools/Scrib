# second.py: only the last fight of m4.py, the second smuggler, from the save a run of it left at the cave's way in (a copy: the run's own
# stays). About two minutes.
#   python bevyrrowind/tools/play/second.py <target/play/m4-...> [console line ...]
import re, shutil, sys, time
from pathlib import Path
from drive import *
import m1, m3, m4

if __name__ == '__main__':
    m1.DATA = OUT / time.strftime('second-%m%d-%H%M%S')
    shutil.copytree(Path(sys.argv[1]) / 'saves', m1.DATA / 'saves')
    (m1.DATA / 'intro_seen').touch()
    m1.carry_on()
    for line in sys.argv[2:]:
        print('CONSOLE', line, console(line), flush=True)
    won = m4.fight(m4.SECOND, tries=3)
    print('\n'.join(re.findall(r'combat (?:hit|whiff): .*', m3.log())[-30:]), flush=True)
    print('at', feet(), nearest(m4.SECOND), flush=True)
    shot('second')
    stop()
    step('the second smuggler falls', won, f'{m4.deaths} deaths')
