# hits.py: what a blow plays and shows (docs/briefs/ui/hits.md), in the sparring level: at four surfaces, into the air, at a bare dummy, on a
# held guard. Prints for each blow the cues of the log and the bursts that appear beside it; no verdict on the look or the sound.
#   python bevyrrowind/tools/play/hits.py            the level, about a minute
#   python bevyrrowind/tools/play/hits.py post       only the blows at the post of wood
#   python bevyrrowind/tools/play/hits.py <log>      only the sounds of the blows of a log that is there
import re, sys, threading, time
from collections import Counter
from datetime import datetime, timezone
from pathlib import Path
from drive import *

LOG = ROOT / 'bevyrrowind/target/run_dev.err.log'
FX, PROPS = 'bevy_hanabi::ParticleEffect', 'bevy_hanabi::properties::EffectProperties'
LINE = re.compile(r'^(\S+Z)\s+INFO \S+ (combat hit: .*|combat whiff: .*|audio: cue blow_\S+)')
bursts = []  # (time, place) of every emitter that starts or is used again


def lines(path=LOG):
    """(time, text) of the blows and their cues."""
    text = re.sub(r'\x1b\[[0-9;]*m', '', Path(path).read_text('utf8', 'replace'))
    stamp = lambda s: datetime.fromisoformat(s[:26].rstrip('Z')).replace(tzinfo=timezone.utc).timestamp()
    return [(stamp(m[1]), m[2]) for m in map(LINE.match, text.splitlines()) if m]


def table(all_, since=0):
    """Every hit, whiff and lone cue after `since`, with the cues and bursts that belong to it."""
    out, used = [], set()
    cues = [(i, t, l.split()[-1]) for i, (t, l) in enumerate(all_) if l.startswith('audio')]
    for t, l in all_:
        if t < since or not l.startswith('combat'):
            continue
        near = [(i, c) for i, u, c in cues if -.03 <= u - t <= .08 and 'swing' not in c]
        used |= {i for i, _ in near}
        show = sum(-.05 <= b - t <= .4 for b, _ in bursts)
        out.append((t, l, [c for _, c in near], show))
    for i, t, c in cues:
        if t >= since and i not in used:
            out.append((t, 'alone', [c], sum(-.05 <= b - t <= .4 for b, _ in bursts)))
    return sorted(out)


def say(name, since):
    print(f'== {name}', flush=True)
    for t, l, c, b in table(lines(), since):
        print(f'   {t - since:5.2f} {l[:110]} | {" ".join(c) or "NO SOUND"} | bursts {b}', flush=True)


def watch(stop_):
    """Notes each particle emitter that is new or stands somewhere else than a moment ago."""
    at = {}
    while not stop_.is_set():
        try:
            for e in call('world.query', {'data': {'components': [AT]}, 'filter': {'with': [FX]}}).get('result', []):
                p = tuple(round(v, 2) for v in flat(e['components'][AT])[-3:])
                if at.get(e['entity']) != p:
                    at[e['entity']] = p
                    bursts.append((time.time(), p))
        except OSError:
            pass
        time.sleep(.04)


def swing(n=2, gap=.9):
    for _ in range(n):
        ex('click_mouse', button='Left')
        time.sleep(gap)


def main(only=''):
    from sitting import opens, to
    opens('level-sparring')
    console('set mw.combat.sparring.enabled false')
    stop_ = threading.Event()
    threading.Thread(target=watch, args=(stop_,), daemon=True).start()
    key('KeyF')
    for name, stand, aim in (('metal', (-4, 10.1), (-4, 1.2, 9)), ('unnamed', (-6, 10.1), (-6, 1.2, 9)), ('air', (-10, 12), (-14, 1.4, 14)),
                             ('dummy', (-4.9, 2), (-6, 1.3, 2)), ('wood post', (1.5, 1.9), (1.5, 1.2, 1))):
        if only not in name:
            continue
        to(*stand, near=.2 if 'post' in name else .45)  # closer costs half a minute of small steps; the post is thin
        look(aim)
        face(aim)  # the body, not the eye: else the blade goes 0.2 to 0.8 m past the thing
        press('KeyW', ms=80)
        since = time.time()
        swing()
        say(name, since)
        ex('click_mouse', button='Left')  # one more, for a picture of the burst itself: a blow lands about 0.55 s after the click
        for i in range(3):
            time.sleep(.55 if i == 0 else .08)
            ex('screenshot', path=str(OUT / f"shots/hits-{name.replace(' ', '-')}-{i}.png"))
        time.sleep(.4)
    if only:
        stop_.set()
        return stop()
    to(0, 2.3, near=.45)
    console('set mw.combat.sparring.enabled true')
    look([0, 1.3, 1])
    ex('click_mouse', button='Middle')
    time.sleep(.6)
    since = time.time()
    ex('send_mouse_button', button='Right', duration_ms=6000)
    time.sleep(6.3)
    say('guard held before the partner', since)
    since = time.time()
    for _ in range(5):
        swing(1, 1.1)
        if find('You have died'):
            break
    say('blows exchanged with the partner', since)
    stop_.set()
    print('bursts in all', len(bursts), Counter(p for _, p in bursts).most_common(3), flush=True)
    print('\n'.join(sorted(set(re.findall(r'(?:ERROR|panicked) .*', LOG.read_text('utf8', 'replace'))))[:10]), flush=True)
    stop()


if __name__ == '__main__':
    if len(sys.argv) > 1 and sys.argv[1] != 'post':
        count = Counter((re.sub(r'.*? on .*?: [\d.]+ ', 'hit ', l) if ' hit: ' in l else l.split(':')[0], ' '.join(sorted(c))) for _, l, c, _ in table(lines(sys.argv[1])))
        for (what, c), n in count.most_common():
            print(n, what, '|', c or 'NO SOUND')
    else:
        main(*sys.argv[1:])
