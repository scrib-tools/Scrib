# m1.py: milestone 1, played with keys and mouse only: New Game, wake in the world, save, quit to the desktop, start again,
# Continue, same world. Fresh user data each run. PASS or FAIL per step, exit code 1 on a fail. 2 to 3 minutes (two game starts).
#   python bevyrrowind/tools/play/m1.py
import math, time
from drive import *

DATA = OUT / time.strftime('m1-%m%d-%H%M%S')


def to_menu():
    step('the game starts', start(DATA, '--setup', 'skip'))  # what is to be prepared after a new build is no part of the play
    for _ in range(6):
        if find('New Game', True):
            return
        press('Escape')
        time.sleep(2)


def new_game():
    step('creation opens', click('New Game', True) and until(lambda: find('Begin', True), 15))
    begun = lambda: not find('Begin', True) or (click('Begin', True) and time.sleep(1))  # a click on the screen's first frame can miss
    step('the world is there', until(begun, 15) and until(in_world, 120))
    while click('Ok', True, wait=2):
        pass


def opens(row, sign, tries=4):
    """Clicks a menu row until `sign` shows. A click can be lost (12:37 on the 23rd: "Save game" stayed unpressed); each lost one is said."""
    for n in range(tries):
        if click(row, True, wait=4) and until(lambda: find(sign, True), 3):
            return True
        print('LOST CLICK', row, n + 1, flush=True)
        if not find(row, True):  # a tutorial box took the Escape: close it and open the menu again
            key('Escape')
    return False


def save():
    """Saves from the pause menu and stays in it."""
    key('Escape')
    step('save', opens('Save game', 'Save') and click('Save', True) and until(lambda: find('Saved', True), 10))
    click('Back', True)


def save_and_quit():
    save()
    step('quit to the desktop', click('Quit', True) and click('Yes', True) and until(lambda: not alive(), 20))


def carry_on():
    to_menu()
    step('Continue loads', click('Continue', True) and until(in_world, 120))


def bag():
    key('KeyI')
    held = [t for t in words() if t.startswith(('Weight', 'Gold'))]
    key('Escape')
    return held


def journal():
    key('KeyJ')
    page = words()
    key('Escape')
    return page


def same_world(before):
    """The world of `facts()` again."""
    now = facts()
    apart = math.dist(before['at'], now['at'])
    step('same place', apart < 4, f'{apart:.1f} m')
    step('same day', before['date'][:16] == now['date'][:16], now['date'])
    step('same bag', before['bag'] == now['bag'], now['bag'])
    step('same journal', before['journal'] == now['journal'])


def facts():
    return dict(date=status()['date'], at=feet(), bag=bag(), journal=journal())


if __name__ == '__main__':
    to_menu()
    step('the menu offers New Game, no Continue', find('New Game', True) and not find('Continue', True))
    new_game()
    first = facts()
    step('a new game starts on 16 Last Seed', first['date'].startswith('16 Last Seed 427'), first['date'])
    step('the first quest is in the journal', any('Caius' in t for t in first['journal']))
    save_and_quit()
    carry_on()
    same_world(first)
    print('milestone 1 PASS')
    stop()
