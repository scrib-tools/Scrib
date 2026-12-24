# question.py: a real quest script asks with buttons and acts on the answer: the cauldron in Balyn Omarel's house (the poison of
# Mephala's quest). The console gives the quest's stage and the five herbs, and jumps to the house; the question is asked and answered
# with E and the mouse. "No" changes nothing, "Yes" takes the herbs and moves the quest on. PASS or FAIL per step, about two minutes.
#   python bevyrrowind/tools/play/question.py
import math, time
from drive import *
import m1, places

HERB, QUEST, ASKS = 'ingred_treated_bittergreen_uniq', 'DA_Mephala', 'place the poison in the pot'
POT = 'active_cauldron_balyn'
m1.DATA = OUT / time.strftime('question-%m%d-%H%M%S')


def is_so(test):
    """Whether a script condition holds, asked through the console. The console prints the message it shows; a box that came with it is closed."""
    name = f'yes{time.time_ns() % 100000}'
    said = console(f'if ( {test} )\nMessageBox "{name}"\nendif')
    held = any(name in t and not t.startswith('if') for t in said)  # an echo of the line itself is no answer
    boxes()
    return held


def state():
    """(herbs left, the quest stands at 50)."""
    return next((n for n in range(5, -1, -1) if is_so(f'player->GetItemCount "{HERB}" >= {n}')), None), is_so(f'GetJournalIndex "{QUEST}" == 50')


def asked():
    """Uses the pot with E, from any side, until the question stands."""
    pot = places.person(POT)[1]
    for side in ((0, 1.3), (1.3, 0), (0, -1.3), (-1.3, 0)):
        walk([pot[0] + side[0], pot[1], pot[2] + side[1]], .5, 12, run=False)
        for up in (0, .2, -.2):
            look([pot[0], pot[1] + up, pot[2]])
            press('KeyE')
            if until(lambda: find(ASKS), 1.5, .1):
                return True
    return False


if __name__ == '__main__':
    m1.to_menu()
    m1.new_game()
    print('CHEAT:', console(f'player->AddItem "{HERB}" 5'), console(f'Journal "{QUEST}" 40'), flush=True)
    boxes()
    step('five herbs and the quest at 40', until(lambda: state() == (5, False), 15, 1), state())
    print('JUMP:', console('coc "' + places.person(POT)[0] + '"'), flush=True)
    time.sleep(2)
    step('in the house', until(in_world, 60) and places.person(POT) and math.dist(feet(), places.person(POT)[1]) < 30, feet())
    step('the pot asks', asked())
    shot('question-asks')
    step('both answers are there', find('Yes.', True) and find('No.', True), words()[:20])
    step('"No." closes it', click('No.', True) and until(lambda: not find(ASKS), 5))
    time.sleep(1)
    step('and nothing changed', state() == (5, False), state())
    step('the pot asks again', asked())
    step('"Yes." closes it', click('Yes.', True) and until(lambda: not find(ASKS), 5))
    step('the herbs are gone, the quest stands at 50', until(lambda: state() == (0, True), 10, 1), state())
    shot('question-yes')
    print('a quest question PASS')
    stop()
