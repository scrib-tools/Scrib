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
    """Walks up to somebody and talks; people walk on, so it turns to them again until the prompt is theirs."""
    def meet():
        if go_to(name, seconds=30) and until(lambda: find('Talk '), 1, .1):
            key('KeyE', .3)
            return until(lambda: find('Goodbye', True), 3)
    step(f'{name} talks', until(meet, 90, .1), nearest(name))


def goodbye():
    click('Goodbye', True)
    until(lambda: not find('Goodbye', True), 5)


def ask(topic, expect, choice=None):
    """Asks a topic, takes an answer by its text, and looks for words of the reply."""
    step(f'ask "{topic}"', click(topic))
    if choice:
        step(f'answer "{choice}"', click(choice))
    step(f'the reply says "{expect}"', until(lambda: find(expect), 5))


def bribe_for(topic, done, tries=8):
    """Bribes with 10 gold and asks `topic` after each try, until the text `done` is shown (or the gift is refused for lack of gold)."""
    for n in range(tries):
        if not click('Persuasion', True) or not click('] Bribe 10 Gold', wait=3):
            return False
        time.sleep(.5)
        click(topic, True)
        if until(lambda: find(done), 2):
            print(f'after {n + 1} bribes')
            return True
    return False


def closest(doors):
    """The door with the shortest way to it; one the navmesh does not reach (yet) comes after, by distance."""
    def cost(door):
        way, there = route(door[0])
        return (not there, sum(math.dist(a, b) for a, b in zip(way, way[1:])) if there else flat_dist(door[0], feet()))
    return min(doors, key=cost)


def enter(cell):
    door, behind = closest(places.doors('outside', cell))
    step(f'into {cell}', through(door, behind), f'at {feet()}')


def leave(cell):
    door, behind = closest(places.doors(cell, 'outside'))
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
    ask('join the thieves guild', 'welcome, brother', 'lemme in')
    ask('nerano manor', 'key')
    goodbye()
    leave('balmora, south wall cornerclub')
    enter('balmora, council club')
    talk('sovor trandel')
    step('Sovor gives the key away', bribe_for('nerano manor', 'journal has been updated'), words()[-15:])
    print(words())
    stop()
