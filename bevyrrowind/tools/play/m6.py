# m6.py: milestone 6, played with keys and mouse only: an evening of play without a crash or a dead end. The same round again and again until
# the time is up: into the cave, fight the smuggler (a lost fight loads), out, the ride to the town, talk in the guild, the ride back, load the quicksave; every
# fifth round save, quit to the desktop, start again and Continue. A failed step is written down and the next round starts from the quicksave.
# Beside it, every 10 s: frame time (mean of the last 120 frames) and memory, in target/play/m6-<time>.tsv. It is the dev build: its frame
# numbers show growth over the hour and stand for nothing else. Exit code 1 on a crash, a frozen game or a failed step.
#   python bevyrrowind/tools/play/m6.py [minutes, 60]
import csv, io, re, statistics, subprocess, sys, threading, time
from drive import *
from m1 import carry_on, new_game, save_and_quit, to_menu
from m2 import GUILD, enter, go_through, goodbye, ride, talk
from m3 import CAVE, FOE, duel
import drive, m1

NAME = time.strftime('m6-%m%d-%H%M%S')
m1.DATA = OUT / NAME
samples, faults, rounds = [], [], [0]
over = threading.Event()


def memory():
    """The game's working set in MB."""
    out = subprocess.run(['tasklist', '/FI', 'PID eq ' + pid(), '/FO', 'CSV', '/NH'], capture_output=True, text=True, errors='replace').stdout
    cells = next(csv.reader(io.StringIO(out)), [])
    return int(re.sub(r'\D', '', cells[-1])) / 1024 if len(cells) == 5 else None


def watch(path):
    """One line every 10 s: minutes played, round, frame time in ms, memory in MB. A line without a frame time: the game did not answer."""
    began = time.time()
    with open(path, 'w', encoding='utf8') as f:
        f.write('minute\tround\tframe_ms\tmemory_mb\tprocess\n')
        while not over.wait(10):
            try:
                ms = numbers(call('brp_extras/get_diagnostics')['result'])
            except (OSError, KeyError, ValueError):
                ms = None
            line = ((time.time() - began) / 60, rounds[0], ms, memory(), pid())
            samples.append(line)
            f.write('\t'.join('' if v is None else f'{v:.1f}' if isinstance(v, float) else str(v) for v in line) + '\n')
            f.flush()


def numbers(result):
    """The mean frame time of the answer, whatever its nesting: the object named after the frame time holds `average`."""
    for k, v in result.items():
        if isinstance(v, dict):
            if 'frame_time' in k and v.get('average') is not None:
                return float(v['average'])
            if (n := numbers(v)) is not None:
                return n
    return None


def errors():
    """The kinds of ERROR line and panic in the log of the running game, with their count."""
    log = re.sub(r'\x1b\[[0-9;]*m', '', (ROOT / 'bevyrrowind/target/run_dev.err.log').read_text('utf8', 'replace'))
    kinds = {}
    for line in log.splitlines():
        if ' ERROR ' in line or 'panicked at' in line:
            kind = re.sub(r'\d+', 'N', re.sub(r'^\S+Z\s+', '', line))[:160]
            kinds[kind] = kinds.get(kind, 0) + 1
    return kinds


def fault(what):
    faults.append((rounds[0], what))
    print(time.strftime('%T'), 'FAULT', f'round {rounds[0]}', what, flush=True)


def quicksave():
    key('F5', .2)
    step('quicksave', until(lambda: find('Quicksaved'), 10, .1))


def back():
    """The world of the quicksave again."""
    for _ in range(3):  # out of whatever menu a failed step left open
        if find('You have died') or in_world() and not find('Paused', True):
            break
        press('Escape')
        time.sleep(.6)
    press('F9')
    time.sleep(1)
    step('the quicksave loads', until(in_world, 90))


def play_round():
    go_through('outside', CAVE, 'into the cave')
    key('KeyF')
    foe = until(lambda: nearest(FOE), 20)
    step('the smuggler is there', foe)
    walk(foe[1], 6, 60)
    won = duel(90)
    print(time.strftime('%T'), 'the fight is', 'won' if won else 'lost', flush=True)
    if not won and until(lambda: find('You have died'), 5):
        back()  # a lost fight is play, no fault: the quicksave stands outside, the ride follows
    else:
        key('KeyF')
        go_through(CAVE, 'outside', 'out of the cave')
    ride('darvame hleran', 'Balmora')
    enter(GUILD, 'eydis fire-eye')
    talk('eydis fire-eye')
    goodbye()
    go_through(GUILD, 'outside', 'out of the guild')
    ride('selvil sareloth', 'Seyda Neen')
    if rounds[0] % 5 == 0:
        save_and_quit()
        carry_on()
    back()


def report():
    """Growth of each process of the run, from its first quarter of samples to its last, and how often the game gave no answer."""
    for process in dict.fromkeys(s[4] for s in samples):
        for name, i in (('frame time ms', 2), ('memory MB', 3)):
            seen = [s[i] for s in samples if s[4] == process and s[i] is not None]
            q = max(1, len(seen) // 4)
            if seen:
                print(f'process {process}, {name}: first quarter {statistics.median(seen[:q]):.1f}, last {statistics.median(seen[-q:]):.1f}, '
                      f'highest {max(seen):.1f} ({len(seen)} samples)', flush=True)
    print('no answer to', sum(s[2] is None for s in samples), 'of', len(samples), 'questions', flush=True)


BROKEN = (Failed, OSError, KeyError, TypeError, IndexError)  # what a step, or a question to a game that is gone, ends in


def recover():
    """After a fault: the quicksave again, in the same process if it still answers. Returns whether it had to be started again."""
    try:
        if alive() and until(status, 60):
            shot(f'm6-round{rounds[0]}')
            back()
            return False
        fault('frozen' if alive() else 'crashed')
    except BROKEN as e:
        fault(f'{type(e).__name__}: {e}, no way back')
    stop()
    carry_on()
    back()
    return True


if __name__ == '__main__':
    minutes = float(sys.argv[1]) if len(sys.argv) > 1 else 60
    to_menu()
    new_game()
    quicksave()
    drive.KEEP_GOING.append(True)
    threading.Thread(target=watch, args=(OUT / f'{NAME}.tsv',), daemon=True).start()
    end, restarts = time.time() + minutes * 60, 0
    try:
        while time.time() < end and restarts < 3:
            rounds[0] += 1
            try:
                play_round()
            except BROKEN as e:
                fault(f'{type(e).__name__}: {e}')
                restarts += recover()
            for kind, n in errors().items():
                print('  LOG', n, kind, flush=True)
    except BROKEN as e:
        fault(f'the run ends: {type(e).__name__}: {e}')
    over.set()
    report()
    print(f'{rounds[0]} rounds, {len(faults)} faults, {restarts} restarts', *faults, sep='\n  ')
    print('milestone 6', 'FAIL' if faults else f'PASS, {minutes:.0f} minutes')
    stop()
    sys.exit(bool(faults))
