# gone.py: a save whose place no loaded content has costs the player nothing (BG-561). The place is a test level: a plain game does
# not know it, as it would not know the cell of a mod that was removed. Fresh user data. PASS or FAIL per step, about three minutes.
#   python bevyrrowind/tools/play/gone.py
import hashlib, re, time
from drive import *
import m1

LEVEL, SAID = 'flat-slopes', 'is a mod missing'
m1.DATA = OUT / time.strftime('gone-%m%d-%H%M%S')


def saves():
    """Every save with a hash of its bytes: one more, one less or one changed shows."""
    return {str(p.relative_to(m1.DATA)): hashlib.sha256(p.read_bytes()).hexdigest() for p in m1.DATA.glob('saves/**/*.sfsave*')}


def back_at_the_menu(what, before):
    """The sentence stands on screen, the main menu is there, and the saves are what they were."""
    line = until(lambda: next((t for t in words() if SAID in t), None), 60, .2)
    step(f'{what}: a sentence says why', line, line)
    step(f'{what}: the main menu is there', until(lambda: find('New Game', True), 30))
    shot('gone-' + what.split()[0].lower())
    time.sleep(5)  # a timed or an exit save would come now
    now = saves()
    step(f'{what}: no save was written, changed or lost', now == before, f'{len(before)} -> {len(now)} saves')


if __name__ == '__main__':
    step('the test level starts', start(m1.DATA, 'scene', 'level-' + LEVEL) and until(lambda: status().get('ready'), 120, 1))
    # Ready comes before the level is shown, and until then a save is refused ("no game is running").
    step('saved in the level', until(lambda: saves() or press('F5'), 30, 2), list(saves()))
    time.sleep(2)
    stop()

    m1.to_menu()
    before = saves()
    step('Continue is offered', click('Continue', True))
    back_at_the_menu('Continue', before)

    m1.new_game()
    m1.save()
    step('the game wrote a save of its own', len(saves()) > 1, list(saves()))
    stop()

    # In play the Load list holds this character's saves only. F9 in a game that has no save yet takes the newest quick save of
    # any character: the one of the place that is gone.
    m1.to_menu()
    m1.new_game()
    before = saves()
    press('F9')
    back_at_the_menu('Load in play', before)

    step('Continue would load the good save', until(lambda: find('Continue', True), 5) and not find('level/' + LEVEL), words()[:20])
    # The newest save by its number is the good one: it loads.
    if find('Ok', True):  # a tutorial box of the game that was left stands over the menu (BG-563): a player clicks it away
        print('a box of the old game stands over the menu', flush=True)
        boxes()
    step('and it does', click('Continue', True) and until(in_world, 120))
    log = re.sub(r'\x1b\[[0-9;]*m', '', (ROOT / 'bevyrrowind/target/run_dev.err.log').read_text('utf8', 'replace'))
    bad = [line[:260] for line in log.splitlines() if ' ERROR ' in line or 'panicked' in line]
    step('no error in the log', not bad, bad[:5], stop_on_fail=False)
    print('a place that is gone PASS' if not bad else 'played to the end, with errors in the log')
    stop()
