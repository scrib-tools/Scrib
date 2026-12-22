# m2.py: milestone 2, played with keys and mouse only: from New Game to a paid job and back to the same world after a restart.
# The job is the Nerano key of the Thieves Guild in Balmora: no fight, no theft. PASS or FAIL per step, exit code 1 on a fail.
#   python bevyrrowind/tools/play/m2.py
import re, time
from drive import *
from m1 import carry_on, facts, new_game, same_world, save_and_quit, to_menu
import m1, places

GOLD = re.compile(r'Gold\D*(\d+)')
m1.DATA = OUT / time.strftime('m2-%m%d-%H%M%S')


def gold():
    return next((int(m[1]) for t in facts()['bag'] if (m := GOLD.search(t))), 0)


def talk(name):
    step(f'walk to {name}', go_to(name), nearest(name))
    key('KeyE')
    step(f'{name} talks', until(lambda: find('Goodbye', True), 6))


def goodbye():
    click('Goodbye', True)
    until(lambda: not find('Goodbye', True), 5)


def ask(topic, expect, choice=None):
    """Asks a topic, takes an answer by its text, and looks for words of the reply."""
    step(f'ask "{topic}"', click(topic))
    if choice:
        step(f'answer "{choice}"', click(choice))
    step(f'the reply says "{expect}"', until(lambda: find(expect), 5))


def enter(cell):
    door, behind = min(places.doors('outside', cell), key=lambda d: flat_dist(d[0], feet()))
    step(f'into {cell}', through(door, behind), f'at {feet()}')


def leave(cell):
    door, behind = min(places.doors(cell, 'outside'), key=lambda d: flat_dist(d[0], feet()))
    step(f'out of {cell}', through(door, behind), f'at {feet()}')


def ride(operator, town):
    talk(operator)
    before = feet()
    step('the travel list opens', click('Travel', True))
    step(f'ride to {town}', click(town) and click('Yes', True) and until(lambda: in_world() and math.dist(before, feet()) > 200, 60), f'at {feet()}')


if __name__ == '__main__':
    to_menu()
    new_game()
    ride('darvame hleran', 'Balmora')
    enter('balmora, nerano manor')
    talk('ondres nerano')
    step('he speaks of his manor', until(lambda: find('nerano manor'), 5))
    goodbye()
    leave('balmora, nerano manor')
    enter('balmora, south wall cornerclub')
    talk('habasi')
    ask('join the thieves guild', 'guild', 'Yes')
    ask('nerano manor', 'key')
    goodbye()
    leave('balmora, south wall cornerclub')
    enter('balmora, council club')
    talk('sovor trandel')
    print(words())
    stop()
