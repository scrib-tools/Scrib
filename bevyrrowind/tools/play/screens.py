# screens.py: opens every window of play once, from a save: pause, options, load, bag, map, journal, a talk. Each must show its
# words, close again, and give the world back. A picture of each in target/play/shots, the log's warnings at the end. About a minute.
#   python bevyrrowind/tools/play/screens.py <target/play/m2-...>
import re, shutil, sys, time
from pathlib import Path
from drive import *
import m1, m2


def log():
    return re.sub(r'\x1b\[[0-9;]*m', '', (ROOT / 'bevyrrowind/target/run_dev.err.log').read_text('utf8', 'replace'))


def window(name, open_it, sign, close=lambda: key('Escape')):
    """Opens a window, looks for one of its words, takes a picture, closes it. The HUD's Health line says the world is back."""
    before = set(words())
    open_it()
    seen = until(lambda: any(find(s) for s in sign), 6)
    new = [t for t in words() if t not in before]
    shot('screen-' + name)
    step(f'{name} opens', seen, '' if seen else new[:30], stop_on_fail=False)
    print(' ', len(new), 'texts:', new[:14], flush=True)
    close()
    step(f'{name} closes', until(lambda: in_world() and not any(find(s) for s in sign), 6), stop_on_fail=False)


def talk_to_anyone():
    """Walks to the nearest of the people a job runs into and talks."""
    who = min((n for n in sys.argv[2:] or ['eydis fire-eye'] if nearest(n)), key=lambda n: nearest(n)[0], default=None)
    if who:
        m2.talk(who)
    return who


if __name__ == '__main__':
    m1.DATA = OUT / time.strftime('screens-%m%d-%H%M%S')
    shutil.copytree(Path(sys.argv[1]) / 'saves', m1.DATA / 'saves')
    (m1.DATA / 'intro_seen').touch()
    m1.carry_on()
    window('pause', lambda: key('Escape'), ['Save game'])
    print('  the pause menu lists Main menu:', bool(key('Escape') or find('Main menu')), flush=True)
    window('options', lambda: click('Options'), ['Graphics', 'Display'], lambda: (key('Escape'), in_world() or key('Escape')))
    window('bag', lambda: key('KeyI'), ['Weight'])
    window('map', lambda: key('KeyM'), ['Pin'])
    window('journal', lambda: key('KeyJ'), ['Journal', 'Quests', 'Last Seed'])
    window('talk', talk_to_anyone, ['Goodbye'], m2.goodbye)
    print('\n'.join(sorted(set(re.findall(r'(?:WARN|ERROR) .*', log())))[:40]), flush=True)
    print('screens.ron lines:', re.findall(r'.*screens\.ron.*', log())[:5], '| declared but not in:', log().count('is declared but not in'), flush=True)
    stop()
