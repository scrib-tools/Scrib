# drive.py: a scripted player. It sees texts and positions, and acts only with keys and the mouse, like a person at the game.
# The console is used to read (`nav.path`: the way over the navmesh), never to change the world.
# Needs a dev build (`--features dev`: BRP on port 15712). Everything it writes goes to target/play/.
import ctypes, json, math, os, shutil, socket, subprocess, sys, time, urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
OUT = ROOT / 'target/play'
PID = OUT / 'run.pid'
PORT = 15712
DEG_PER_PX = 0.144  # mouse look at the default sensitivity
TEXT, SPAN = 'bevy_ui::widget::text::Text', 'bevy_text::text::TextSpan'
UI_AT, NODE = 'bevy_ui::ui_transform::UiGlobalTransform', 'bevy_ui::ui_node::ComputedNode'
SHOWN = 'bevy_camera::visibility::InheritedVisibility'
PARENT, KIDS = 'bevy_ecs::hierarchy::ChildOf', 'bevy_ecs::hierarchy::Children'
NAME, AT = 'bevy_ecs::name::Name', 'bevy_transform::components::global_transform::GlobalTransform'


# --- the wire -------------------------------------------------------------------------------------------------------
def call(method, params=None):
    body = json.dumps({'jsonrpc': '2.0', 'id': 1, 'method': method, 'params': params}).encode()
    req = urllib.request.Request(f'http://127.0.0.1:{PORT}', body, {'Content-Type': 'application/json'})
    return json.loads(urllib.request.urlopen(req, timeout=15).read())


def ex(method, **params):
    r = call('brp_extras/' + method, params)
    if 'error' in r:
        print(method, params, r['error'])
    return r


status = lambda: call('bevyrrowind/status')['result']


def console(line):
    """Runs a console line and returns what it printed."""
    log = lambda: call('bevyrrowind/console', {'tail': 5000})['result']['lines']
    before = len(log())
    call('bevyrrowind/console', {'line': line, 'tail': 1})
    return until(lambda: log()[before:], 5, .1) or []


def until(f, seconds, gap=.3):
    """The first true answer of `f` within `seconds` (a refused or reset connection counts as no)."""
    end = time.time() + seconds
    while time.time() < end:
        try:
            if r := f():
                return r
        except OSError:
            pass
        time.sleep(gap)


# --- the game process -----------------------------------------------------------------------------------------------
def pid():
    return PID.read_text().strip()


def alive():
    """Asked of Windows itself: `tasklist` hung for minutes on a loaded machine."""
    k = ctypes.windll.kernel32
    k.OpenProcess.restype, k.OpenProcess.argtypes = ctypes.c_void_p, [ctypes.c_uint32, ctypes.c_int, ctypes.c_uint32]
    k.WaitForSingleObject.argtypes = [ctypes.c_void_p, ctypes.c_uint32]
    k.CloseHandle.argtypes = [ctypes.c_void_p]
    h = k.OpenProcess(0x100000, 0, int(pid()))  # SYNCHRONIZE
    if not h:
        return False
    running = k.WaitForSingleObject(h, 0) == 0x102  # WAIT_TIMEOUT: not ended yet
    k.CloseHandle(h)
    return running


def stop():
    subprocess.run(['taskkill', '/PID', pid(), '/F'], capture_output=True)
    until(lambda: not alive(), 15, .2)  # the next start must not answer to this one's port


def start(user_data, *args):
    """Starts the dev build on its own user data and waits until it answers."""
    global _player
    _player = None  # an entity number of the process before is something else in this one
    try:  # a game left open by a script that crashed would answer in the place of this one
        socket.create_connection(('127.0.0.1', PORT), 1).close()
        raise SystemExit(f'port {PORT} is taken: another game is open')
    except OSError:
        pass
    os.makedirs(user_data, exist_ok=True)
    OUT.mkdir(parents=True, exist_ok=True)
    log = ROOT / 'bevyrrowind/target/run_dev.err.log'
    if log.exists():  # each launch writes over it: the one before is kept beside its saves
        shutil.copy(log, Path(user_data) / time.strftime('log-before-%H%M%S.txt'))
    env = {**os.environ, 'BEVYRROWIND_USER_DATA': str(user_data)}
    script = str(ROOT / 'bevyrrowind/tools/run_dev.ps1')
    subprocess.run(['powershell', '-File', script, *args], stdout=open(PID, 'w'), env=env)

    def port():
        with socket.create_connection(('127.0.0.1', PORT), 1):
            return True
    end = time.time() + 330
    while time.time() < end:  # a game that ended, or one built without `--features dev` (it runs, but never listens), is not waited for
        if until(port, 5, .5):
            return True
        if not alive():
            return False
        if log.exists() and 'textures.live' in log.read_text(errors='replace'):  # the menu stands
            return until(port, 5, .5)
    return False


# --- steps and proof ------------------------------------------------------------------------------------------------
def shot(name):
    (OUT / 'shots').mkdir(parents=True, exist_ok=True)
    ex('screenshot', path=str(OUT / f'shots/{name}.png'))
    time.sleep(1)


class Failed(Exception):
    """A failed step of a run that goes on (`KEEP_GOING`)."""


KEEP_GOING = []  # not empty: a failed step raises `Failed` and the game stays open


def step(what, ok, info='', stop_on_fail=True):
    """Prints PASS or FAIL. A fail takes a picture, prints the texts on screen and ends the run with exit code 1."""
    print(time.strftime('%T'), 'PASS' if ok else 'FAIL', what, info, flush=True)
    if not ok:
        if stop_on_fail and KEEP_GOING:
            raise Failed(what)
        try:
            shot('fail')
            print(words()[:40], flush=True)
        except OSError as e:  # a game that never answered is still open: it is closed below
            print('the game does not answer:', e, flush=True)
        if stop_on_fail:
            stop()
            sys.exit(1)
    return ok


# --- what is on screen ----------------------------------------------------------------------------------------------
def one(v):
    return v if not isinstance(v, (list, dict)) else (v[0] if isinstance(v, list) else next(iter(v.values())))


def flat(v):
    return v if isinstance(v, list) else [x for w in v.values() for x in (w if isinstance(w, list) else [w])]


def ui_scale():
    """How much larger menus are drawn than laid out (1.33 on a 1440 line window). 1 where the build has no such resource."""
    r = call('world.get_resources', {'resource': 'bevy_ui::UiScale'})
    r = r if 'result' in r else call('world.get_resources', {'resource': 'bevy_ui::ui_scale::UiScale'})
    return float(one(r['result']['value'])) if 'result' in r else 1.0


def texts():
    """(y, x, text) of every text shown, top to bottom, in window pixels. One hidden behind a picture stands at its parent."""
    query = lambda **d: call('world.query', {'data': d})['result']
    nodes = {e['entity']: e['components'] for e in query(components=[NODE, UI_AT, SHOWN], option=[TEXT, PARENT])}
    spans = {e['entity']: str(one(e['components'][SPAN])) for e in query(components=[SPAN])}
    kids = {e['entity']: flat(e['components'][KIDS]) for e in query(components=[KIDS])}
    rest = lambda i: ''.join(spans[k] + rest(k) for k in kids.get(i, []) if k in spans)
    out, scale = [], ui_scale()
    for i, c in nodes.items():
        if c.get(TEXT) is None:
            continue
        t, n = (str(one(c[TEXT])) + rest(i)).strip(), c
        if t and not c[NODE]['size'][0] and c.get(PARENT) is not None:
            n = nodes.get(one(c[PARENT]), c)
        if not t or t.startswith('view') or not one(n[SHOWN]) or not n[NODE]['size'][0]:
            continue
        g, s = flat(n[UI_AT]), (n[NODE].get('inverse_scale_factor', 1) or 1) * scale
        out.append((round(g[-1] * s), round(g[-2] * s), t))
    return sorted(out)


words = lambda: [t for _, _, t in texts()]


def find(word, exact=False):
    w, all_ = word.lower(), texts()
    same = next((t for t in all_ if t[2].lower() == w), None)
    return same or (None if exact else next((t for t in all_ if w in t[2].lower()), None))


def click_at(x, y):
    ex('move_mouse', position=[x, y])
    time.sleep(.1)
    ex('click_mouse', button='Left')
    time.sleep(.25)


def click(word, exact=False, wait=8):
    f = until(lambda: find(word, exact), wait)
    if f:
        click_at(f[1], f[0])
    return bool(f)


def press(*keys, ms=120):
    ex('send_keys', keys=list(keys), duration_ms=ms)
    time.sleep(ms / 1000 + .1)


def boxes():
    """Tutorial messages come at their own time and hold the keys: a player clicks Ok."""
    while (ok := find('Ok', True)):
        click_at(ok[1], ok[0])


def key(k, wait=1.0):
    boxes()
    press(k)
    time.sleep(wait)
    boxes()


def in_world():
    if not status()['ready']:
        return False
    boxes()
    return bool(find('Health', True)) and not find('Preparing shaders')  # until it goes, Escape opens no menu (BG-536)


# --- walking --------------------------------------------------------------------------------------------------------
_player = None


def camera():
    """The eye in world metres, its yaw (0 = -Z, clockwise) and pitch in degrees."""
    c = [float(v) for v in status()['camera'].split(',')]
    d = [c[i + 3] - c[i] for i in range(3)]
    return c[:3], math.degrees(math.atan2(d[0], -d[2])), math.degrees(math.atan2(d[1], math.hypot(d[0], d[2])))


def place(entity):
    """An entity's position in world metres (the floating origin moves in steps of 256 m)."""
    r = call('world.get_components', {'entity': entity, 'components': [AT]}).get('result')
    if not r or AT not in r['components']:
        return None
    p, eye = flat(r['components'][AT])[-3:], camera()[0]
    return [v + round((e - v) / 256) * 256 for v, e in zip(p, eye)]


def named(name):
    return [e['entity'] for e in call('world.query', {'data': {'components': [NAME]}})['result'] if e['components'][NAME] == name]


def feet():
    """Where the player stands, in world metres."""
    global _player
    p = place(_player) if _player else None
    if p is None:
        _player = named('player')[0]
        p = place(_player)
    return p


def flat_dist(a, b):
    return math.hypot(a[0] - b[0], a[2] - b[2])


def look(point, tries=4):
    """Turns the view to a point in world metres."""
    for _ in range(tries):
        eye, yaw, pitch = camera()
        d = [p - e for p, e in zip(point, eye)]
        turn = (math.degrees(math.atan2(d[0], -d[2])) - yaw + 180) % 360 - 180
        tilt = math.degrees(math.atan2(d[1], math.hypot(d[0], d[2]))) - pitch
        if abs(turn) < 1 and abs(tilt) < 1:
            return True
        ex('move_mouse', delta=[turn / DEG_PER_PX, -tilt / DEG_PER_PX])
        time.sleep(.12)
    return False


def face(point, tries=4):
    """Turns the view so that the body, not the eye, looks at a point: the camera stands beside and behind the body, so a swing after `look`
    goes past something close. A short step forward after it brings the body round."""
    x, _, z = feet()
    for _ in range(tries):
        turn = (math.degrees(math.atan2(point[0] - x, z - point[2])) - camera()[1] + 180) % 360 - 180
        if abs(turn) < 1:
            return True
        ex('move_mouse', delta=[turn / DEG_PER_PX, 0])
        time.sleep(.12)
    return False


def route(goal):
    """The way to `goal` over the navmesh, and whether it gets there."""
    a = feet()
    line = (console('nav.path ' + ' '.join(f'{v:.2f}' for v in (*a, *goal))) or [''])[-1]
    if not line.startswith('nav.path complete') and not line.startswith('nav.path partial'):
        return [goal], False
    pts = [[float(v) for v in p.split(',')] for p in line.split(': ', 1)[1].split()]
    return pts, line.startswith('nav.path complete')


def arrived(goal, floor, near):
    """Within `near` metres on the flat, and on the storey where the way ends: houses have one door above another."""
    at = feet()
    return flat_dist(at, goal) <= near and abs(at[1] - floor[1]) < 2


ledge = {}  # where a way ended short of its goal, and how often


def walk(goal, near=1.2, seconds=120, run=True):
    """Walks to a point in world metres with W and the mouse. True when it stands within `near` metres (flat)."""
    end, stuck, held = time.time() + seconds, 0, None  # held: where it last got stuck
    until(lambda: route(goal)[1], min(15, seconds / 2))  # after a ride or a door the navmesh comes a little later
    while time.time() < end and stuck < 8:
        way, _ = route(goal)
        if arrived(goal, way[-1], near):
            return True
        halted, began = False, feet()
        for p in way:
            last, best, idle = p is way[-1], math.inf, 0
            while time.time() < end:
                at = feet()
                left = flat_dist(at, p)
                if left <= (.15 if last else .7) or last and flat_dist(at, goal) <= near:
                    break
                best, idle = (left, 0) if left < best - .1 else (best, idle + 1)
                if idle > 3:  # circling around it: stand, turn, then walk straight at it
                    time.sleep(.5)
                    idle = 0
                look([p[0], camera()[0][1], p[2]], 2 if idle else 4)
                ms = int(max(120, min(1000, left * 170)))
                ex('send_keys', keys=['ShiftLeft', 'KeyW'] if run and left > 3 else ['KeyW'], duration_ms=ms)
                time.sleep(ms / 1000 + .06)
                if flat_dist(at, feet()) < .05:
                    halted, stuck = True, stuck + 1 if held and flat_dist(held, at) < 1.5 else 1
                    held = at
                    if any(t.startswith('Open ') for t in words()):  # a closed door in the way: open it, out of its leaf's swing
                        press('KeyE')
                        press('KeyS', ms=600)
                        time.sleep(1)
                        break
                    side = 'KeyA' if stuck % 2 else 'KeyD'
                    ex('send_keys', keys=['KeyS', side] if stuck > 2 else [side], duration_ms=350)
                    time.sleep(.45)
                    if stuck > 3:
                        press('Space')
                    break
            if halted:
                break  # ask for the way again from here
        if not halted and flat_dist(began, feet()) < .05 and not arrived(goal, way[-1], near):
            # A way that ends under the player's feet, short of the goal: no key was pressed. On with a jump, 8 times at most: straight,
            # then to the sides, as one looks for the way down from a ledge. Counted over the calls: `fight` walks in pieces of 2 s.
            stuck += 1
            at = tuple(round(v / 3) for v in began)
            ledge[at] = n = ledge.get(at, 0) + 1
            print(time.strftime('%T'), 'the way ends here, short of the goal:', [round(v, 2) for v in (*began, *goal)], flush=True)
            a = math.atan2(goal[0] - began[0], began[2] - goal[2]) + math.radians((0, -110, 110, -55, 55)[(n - 1) % 5])
            look([began[0] + 9 * math.sin(a), camera()[0][1], began[2] - 9 * math.cos(a)])
            ex('send_keys', keys=['KeyW', 'Space'], duration_ms=900)
            time.sleep(1)
    return arrived(goal, route(goal)[0][-1], near)


# --- people and doors -----------------------------------------------------------------------------------------------
def nearest(name):
    """(distance, position) of the nearest thing of that name around the player."""
    me = feet()
    found = [(math.dist(me, p), p) for p in map(place, named(name)) if p]
    return min(found, default=None)


def go_to(name, near=1.8, seconds=180):
    """Walks up to somebody, also when they move, and looks at their face."""
    end = time.time() + seconds
    while time.time() < end:
        n = until(lambda: nearest(name), 20)
        if not n:
            return False
        if n[0] <= near + .6:
            look([n[1][0], n[1][1] + 1.5, n[1][2]])
            return True
        walk(n[1], near, min(20, end - time.time()))
    return False


def aim_at_door(door, *also):
    """Like a player: looks over a door until the prompt says Open (or one of `also`), and returns that word. Its place is its hinge, the leaf hangs to one side."""
    for side in ((0, 0), (0, .5), (.5, 0), (0, -.5), (-.5, 0), (0, .9), (.9, 0), (0, -.9), (-.9, 0)):
        for up in (0, -.7):
            look([door[0] + side[0], door[1] + up, door[2] + side[1]])
            if word := until(lambda: next((w for w in ('Open', *also) if find(w)), None), .4, .1):
                return word
    return None


def through(door, behind, seconds=300):
    """Walks from its porch to a door, opens it with E, and waits until the player stands on its other side."""
    spot = [door[0], feet()[1], door[2]]  # on the porch's floor: a door hangs high enough to be nearer to the storey above
    if not walk(spot, 1.8, seconds):
        return False
    for go in range(5):
        aim_at_door(door)
        key('KeyE', .5)
        there = lambda: in_world() and math.dist(feet(), behind) < 6
        until(lambda: there() or find('Goodbye', True), 25)
        if there():
            time.sleep(1)
            return True
        if click('Goodbye', True, wait=.5):  # somebody stands in the doorway: step aside and try again
            press('KeyA' if go % 2 else 'KeyD', ms=500)
            walk(spot, 1.8, 10)
    return False
