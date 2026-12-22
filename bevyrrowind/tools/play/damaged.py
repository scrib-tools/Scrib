# damaged.py: a damaged newest save never stops the player (SV-6). Cuts the newest save of a COPY of a played saves folder short, then:
# Continue goes past it and says so; Load offers another one for it and asks first; Continue once more after a new save.
#   python bevyrrowind/tools/play/damaged.py <user data folder of an m1/m2 run>
import re, shutil, sys, time
from pathlib import Path
from drive import *
import m1

m1.DATA = OUT / time.strftime('damaged-%m%d-%H%M%S')


def saves():
    """The saves of the copy, newest last."""
    return sorted(m1.DATA.glob('saves/**/*.sfsave'), key=lambda p: p.stat().st_mtime)


def cut(path):
    data = path.read_bytes()
    path.write_bytes(data[:len(data) // 2])
    print('cut short:', path.name, len(data), 'bytes', flush=True)


def said(words_, seconds):
    return until(lambda: next((t[2] for t in texts() if re.search(words_, t[2])), None), seconds, .2)


if __name__ == '__main__':
    shutil.copytree(sys.argv[1], m1.DATA)
    step('two saves to play with', len(saves()) >= 2, len(saves()))
    bad = saves()[-1]
    cut(bad)
    m1.to_menu()
    step('Continue', click('Continue', True))
    line = said('Loaded instead', 120)
    step('a line names the damaged save and the one loaded', line, line)
    step('the world is there', until(in_world, 60))
    step('the damaged file is still there', bad.exists())
    key('Escape')
    step('the Load list opens', click('Load game', True) and until(lambda: find('Damaged save'), 10), words()[:30])
    shot('damaged-list')
    step('the newest row, the damaged save, is chosen', click('Damaged save'))
    if not find('instead?'):
        click('Load', True)
    line = said(r'instead\?', 10)
    step('it asks before it loads another', line, line)
    shot('damaged-asks')
    step('Yes loads it', click('Yes', True) and until(lambda: not find('instead?'), 10) and until(in_world, 120))
    print('damaged saves PASS')
    stop()
