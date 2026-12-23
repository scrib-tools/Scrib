# m45.py: milestones 4 and 5 in short: ten lessons, the level-up, then a theft before a guard, his arrest and the fine. A new game each
# run; gold and health come from the console and places from a jump, so it proves the steps, not the walk. About two and a half minutes.
#   python bevyrrowind/tools/play/m45.py
import time
from drive import *
import m1

TRAINER, SKILL = 'hasphat antabolis', 'Block'
SHOP, LOOT, SPOT = 'Balmora, Meldor: Armorer', [-.87, 1.2, -4.3], [[.5, -2.6], [-.1, -3.2], [-.4, -3.6]]


def go(cell, someone):
    console(f'coc "{cell}"')
    time.sleep(2)
    step(f'in {cell}', until(in_world, 40) and until(lambda: nearest(someone), 15))


def beside(who):
    """Jumps next to somebody through the free camera: a cell's jump may land behind a locked trapdoor (BG-500)."""
    x, y, z = nearest(who)[1]
    press('F11')
    time.sleep(.3)
    call('bevyrrowind/set', {'camera': f'{x - 1.2},{y + 1.7},{z + 1.2},{x},{y + 1.6},{z}'})
    time.sleep(.4)
    press('F11')
    time.sleep(1.5)


def gold():
    """The number in the last "Your gold N" on screen."""
    return next((int(w.split()[2]) for w in reversed(words()) if w.startswith('Your gold')), None)


def talks(who, seconds=40):
    end = time.time() + seconds
    while time.time() < end:
        if go_to(who, seconds=15) and until(lambda: find('Talk '), 1, .1):
            key('KeyE', .3)
            if until(lambda: find('Goodbye', True), 3):
                return True
    return False


def train():
    go('Balmora, Guild of Fighters', TRAINER)
    beside(TRAINER)
    step('the trainer talks', talks(TRAINER))
    step('training opens', click('Training', True) and until(gold, 5))
    before = gold()
    for _ in range(10):
        click(SKILL)
        until(lambda: find('Yes', True), 2, .1)
        click('Yes', True)
        time.sleep(.5)
    step('ten lessons cost gold', gold() < before, f'{before} -> {gold()}')
    step('ready to advance', until(lambda: find('ready to advance'), 3))
    click('Close', True)
    time.sleep(.6)
    click('Goodbye', True)
    time.sleep(.8)


def level_up():
    press('Escape')
    step('the menu offers the level', until(lambda: click('Level up', True), 4))
    step('level 2', until(lambda: find('Level 2', True), 4))
    for a in ('Strength', 'Endurance', 'Agility'):
        click(a)
        time.sleep(.3)
    click('Confirm', True)
    time.sleep(1)
    press('Escape')
    click('Character', True)
    time.sleep(1)
    w = words()
    step('the sheet says so', 'Level' in w and w[w.index('Level') + 1] == '2')
    shot('m45-level')
    press('Escape')
    time.sleep(.6)
    press('Escape')


def steal():
    go(SHOP, 'hlaalu guard')
    y = feet()[1]
    for x, z in SPOT:
        walk([x, y, z], .4, 12)
    if find('Not now.'):  # somebody greets
        press('Digit2')
        time.sleep(1)
    look(LOOT)
    step('the prompt says Steal', until(lambda: find('Steal'), 3))
    ex('send_keys', keys=['KeyQ'], duration_ms=1500)
    step('the crime is reported', until(lambda: find('has been reported'), 6))
    step('the guard comes', until(lambda: find('Pay Gold'), 40))
    shot('m45-arrest')
    click('Pay Gold')
    step('he takes the fine', until(lambda: find('you are free to go'), 5))
    click('Goodbye', True)


if __name__ == '__main__':
    m1.DATA = OUT / time.strftime('m45-%m%d-%H%M%S')
    m1.to_menu()
    m1.new_game()
    for line in ('player->SetHealth 500', 'player->AddItem gold_001 5000'):
        console(line)
    train()
    level_up()
    steal()
    print('END', flush=True)
    stop()
