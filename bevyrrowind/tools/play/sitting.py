# sitting.py: opens the test levels of the owner's sitting (docs/reviews/sitting-2026-12-24.md) and proves that what a row asks can be done
# there: the body moves, the row's switch takes both values, no error in the log. No verdict on the look.
#   python bevyrrowind/tools/play/sitting.py sparring|sun|person|touch|swash|coast|fire|cloth|porch|world|wade|haze|upscale|weather|archery|forest|camp|raised|sea|wild|breakin|'lab <level>'      one level each, under a minute
import os, re, sys, threading, time
from drive import *

LOG = ROOT / 'bevyrrowind/target/run_dev.err.log'
log = lambda: re.sub(r'\x1b\[[0-9;]*m', '', LOG.read_text('utf8', 'replace'))
said = lambda n: [l[28:200] for l in log().splitlines()[n:] if ' INFO ' in l or ' WARN ' in l]


def opens(level, *flags, wait=60):
    step(f'{level} opens', start(OUT / time.strftime(f'{level}-%m%d-%H%M%S'), 'scene', level, *flags) and until(lambda: status()['ready'] and not find('Preparing shaders'), wait))  # not `in_world`: some levels have no HUD
    body = until(lambda: named('player'), 10)
    print('   a body' if body else '   no body, only a view', '| the game says', [w for w in words() if 'Insert' in w], flush=True)
    time.sleep(1)


def switch(name, *values):
    """Both values of a row's switch, and what the console says to each."""
    for v in values:
        print('  ', name, v, '->', [l[:120] for l in console(f'set {name} {v}')][-1:], flush=True)


def to(x, z, near=.25):
    """Straight there: these levels have no navmesh, and `walk` would wait for one."""
    for _ in range(12):
        at = feet()
        left = flat_dist(at, (x, 0, z))
        if left < near:
            return True
        look([x, at[1] + 1.2, z], 3)
        press('KeyW', ms=int(min(max(left / 3.2, .06), 2.5) * 1000))
    print('   not there:', feet(), 'for', (x, z), flush=True)


def moves(ms=700, *keys):
    was = feet()
    press(*(keys or ['KeyW']), ms=ms)
    time.sleep(.2)
    return round(flat_dist(was, feet()), 2)


def sparring():
    opens('level-sparring')
    step('the player walks', moves() > .5, stop_on_fail=False)
    key('KeyF')
    for name, values in (('combat.lean.enabled', ('false', 'true')), ('combat.lean.view_pitch.enabled', ('false', 'true')), ('combat.flinch.enabled', ('false', 'true'))):
        switch(name, *values)
    n = len(log().splitlines())
    to(4.3, -5.0)
    look([5.4, 1.6, -5.0])
    press('KeyW', ms=80)
    for _ in range(4):
        ex('click_mouse', button='Left')
        time.sleep(.8)
    print('   at', feet(), said(n)[-8:], flush=True)
    shot('sitting-sparring')
    press('Tab')
    time.sleep(.6)
    shot('sitting-sparring-fp')


def sun():
    opens('level-sun-turn')
    press('F11')  # it starts as a flying view, as the first person level does
    step('F11 puts the body down', until(lambda: named('player'), 5), stop_on_fail=False)
    time.sleep(1)
    step('the player walks', moves() > .5, stop_on_fail=False)
    switch('shadow.sun.anchor', 'false', 'true')
    shot('sitting-sun')


def person():
    opens('level-first-person')
    if not named('player'):  # since the interface pass it starts on the ground: F11 would lift one off it
        press('F11')
        time.sleep(1)
    step('walks', moves() > .5, stop_on_fail=False)
    step('sprints', moves(900, 'ShiftLeft', 'KeyW') > 1.5, stop_on_fail=False)
    switch('camera.fp.feel.travel', '1', '0.35')
    shot('sitting-person')


def jump(x, z, at):
    """Puts the player down at (x, z) through the free camera, looking at `at`: these objects stand too close for steps."""
    press('F11')
    time.sleep(.2)
    call('bevyrrowind/set', {'camera': f'{x},1.7,{z},{at[0]},{at[1]},{at[2]}'})
    time.sleep(.3)
    press('F11')
    time.sleep(.8)


def touch():
    opens('level-touch-lab')
    switch('mw.use_gesture.enabled', 'true', 'false', 'true')
    for name, at in (('stuck lever', (-8, .6, 0)), ('button', (-6, 1.05, 0)), ('bell', (-4, 1.2, 0)), ('lever', (6, .6, 0))):
        jump(at[0], 1.1, at)
        for up in (0, .25, -.25, .4):  # a lever is as thin as the camera's step: another height, then
            look([at[0], at[1] + up, at[2]], 6)
            if until(lambda: find('E', True), .4, .1):
                break
        prompt, n = words(), len(log().splitlines())
        press('KeyE')
        time.sleep(1.5)
        print('  ', name, [w for w in prompt if w not in ('Health', 'Magicka', 'Fatigue')], '->', [l for l in said(n) if not re.search(r'walkers|physics:|rebind|combat: |trees|rocks|wind', l)][:5], [w for w in words() if w not in prompt][:3], flush=True)
        shot('sitting-touch-' + name.replace(' ', '-'))
    jump(0, -2.9, (0, 1.4, -3.95))
    look([0, 1.4, -3.95])
    low = feet()[1]
    print('   ladder', [w for w in words() if w not in ('Health', 'Magicka', 'Fatigue')], flush=True)
    press('KeyE')
    time.sleep(1)
    press('KeyW', ms=3000)
    step('the ladder is climbed', feet()[1] - low > 2, f'{feet()[1] - low:.1f} m up', stop_on_fail=False)
    shot('sitting-touch-ladder')


def view(name, eye, at, wait=2):
    """The free camera at `eye` looking at `at` (a level opens on it), then a picture."""
    call('bevyrrowind/set', {'camera': ','.join(map(str, (*eye, *at)))})
    time.sleep(wait)
    shot('sitting-' + name)


def swash():
    opens('level-swash')
    for name in ('shore.window.background', 'terrain.sand_look.water_depth'):
        switch(name, 'false', 'true')
    view('swash-surf', (7, 2.1, 9), (-8, .1, 0), 4)
    view('swash-along', (3, 1.4, 30), (1, .2, -20))
    view('swash-above', (14, 80, 22), (2, 0, 0))
    view('swash-far', (7, 2.1, 90), (-8, .1, 60), 4)  # the square follows the camera: a move of it
    print('\n'.join(l for l in said(0) if 'shore: window move' in l)[-900:], flush=True)


def coast():
    opens('level-coast')
    switch('water.join.look', 'false')
    view('coast-mouth-off', (35, 3.2, 130), (0, .3, 112), 4)
    switch('water.join.look', 'true')
    view('coast-mouth-on', (35, 3.2, 130), (0, .3, 112), 4)


def fire():
    opens('level-fire', '--weather', 'rain')
    shot('sitting-fire-old')
    switch('weather.precip.landing', 'true')
    switch('mw.particles.stand_ins', 'true')
    time.sleep(4)
    shot('sitting-fire-new')
    press('F11')
    for on in ('false', 'true'):  # the ground close by, in the rain
        switch('weather.precip.landing', on)
        view('rain-landing-' + on, (0, 1.2, 6), (0, 0, 3), 4)
    switch('mw.particles.gpu', 'false', 'true')


def cloth():
    opens('level-cloth-lab')
    for name in ('cloth.enabled', 'cloth.touch'):
        switch(name, 'false', 'true')
    view('cloth-all', (16, 5, -3), (0, 2.2, -3), 3)
    view('cloth-lamp', (4.5, 1.7, -9.5), (0, 1.2, -10.5))
    view('cloth-banner', (4.5, 1.8, 5.5), (0, 1.8, 6.5))
    print('\n'.join(l for l in said(0) if 'cloth' in l)[:900], flush=True)
    jump(3, 6.5, (0, 1.5, 6.5))
    press('KeyW', ms=1200)  # through the banner
    shot('sitting-cloth-through')
    print('   walked to', feet(), flush=True)


def porch():
    opens('level-lamp-porch')
    for on in ('false', 'true'):
        switch('shadow.lamp.day_gate.by_sight', on)
        view('porch-' + on, (6, 1.7, 5), (6, .6, 0), 3)
    switch('shadow.lamp.enabled', 'false', 'true')
    switch('shadow.lamp.mover_redraw.enabled', 'false', 'true')


def world():
    began = time.time()
    opens('world-walk', wait=150)  # 200,000 plants and rocks, one by one
    print('   ready after', round(time.time() - began), 's', flush=True)
    shot('sitting-world-start')
    print('   at', feet(), flush=True)
    step('the player walks', moves(2000) > 2, stop_on_fail=False)
    shot('sitting-world-walked')
    switch('groundcover.blades.enabled', 'false', 'true')
    time.sleep(6)
    shot('sitting-world-grass')
    print('\n'.join(l for l in said(0) if 'worldgen' in l or 'budget' in l)[:1500], flush=True)
    x, y, z = feet()
    press('F11')
    time.sleep(.3)
    view('world-air', (x, y + 45, z), (x + 120, y - 10, z + 120), 3)
    print('   status', status(), flush=True)


def wade():
    opens('level-wade')
    switch('fx.wading.enabled', 'false', 'true')
    look([12, .6, 10])
    for ms in (1200, 1200, 1500):  # ankle, shin, thigh: the pool gets deeper to the east
        ex('send_keys', keys=['KeyW'], duration_ms=ms)
        time.sleep(ms / 1000 * .7)
        shot(f'sitting-wade-{ms}-{feet()[0]:.0f}')
        time.sleep(.6)
    print('   walked to', feet(), flush=True)


def haze():
    opens('level-heat-haze')
    press('F11')  # it starts with a body
    time.sleep(.3)
    for on in ('false', 'true'):
        switch('heat.enabled', on)
        view('haze-' + on, (0, 1.7, 9), (0, 2, -4))
    view('haze-slab', (24, 1.4, 13), (24, .8, -22))


def upscale():
    opens('level-upscale')
    for which in ('dlss', 'fsr'):
        switch('render.upscaler', which)
        view('upscale-' + which, (0, 1.7, 1), (0, 1.3, -10), 4)
    view('upscale-fence', (0, 1.5, -2.5), (.6, .9, -6), 3)
    switch('render.upscaling', 'taa', 'performance', 'quality')
    print('\n'.join(l for l in said(0) if 'upscal' in l.lower() or 'fsr' in l.lower())[-900:], flush=True)


def weather():
    opens('level-weather-lab')
    switch('weather.map.enabled', 'true')
    switch('weather.patches.amount', '1', '4')
    switch('weather.patches.land', '0', '1')
    view('weather-tower', (-600, 120, 600), (-2500, 60, -400), 5)
    for on in ('false', 'true'):
        switch('weather.moving', on)
    view('weather-high', (0, 1500, 3900), (0, 0, 0), 5)


def archery():
    opens('level-archery')
    switch('combat.ranged.stick.bodies.enabled', 'false', 'true')
    switch('combat.ranged.stick.movers.enabled', 'false', 'true')
    press('KeyF')
    time.sleep(2)
    n = len(log().splitlines())
    for name, at in (('body', (0, 1.2, 20)), ('wood', (3, 1.5, 20)), ('far', (-3.5, 1.2, 10))):
        look(at)
        ex('send_mouse_button', button='Left', duration_ms=1300)
        time.sleep(3)
        shot('sitting-archery-' + name)
    print('\n'.join(said(n)[-14:]), flush=True)


def forest():
    opens('level-forest', wait=80)
    for name in ('bigworld.impostor.mesh_light', 'bigworld.impostor.crown_shade', 'bigworld.mesh.fade_out', 'bigworld.wind.enabled', 'bigworld.impostor.wet'):
        switch(name, 'false', 'true')
    view('forest-glade', (1200, 392, 2800), (3160, 230, 5060), 5)
    view('forest-wood', (3000, 222, 3000), (3400, 222, 3100), 5)


def put(x, y, z):
    """The player lets go of the free camera at this point, eye height, and falls or swims from there."""
    press('F11')
    time.sleep(.2)
    call('bevyrrowind/set', {'camera': f'{x},{y},{z},{x + 5},{y},{z}'})
    time.sleep(.3)
    press('F11')
    time.sleep(.5)


def raised():
    opens('level-raised-water')
    switch('water.volume.enabled', 'false', 'true')
    view_free = lambda name, eye, at: (press('F11'), time.sleep(.3), view(name, eye, at), press('F11'), time.sleep(.5))
    view_free('raised-overview', (16, 12, 20), (-6, 1, -5))
    put(-17, 6.2, -6)
    time.sleep(2)
    print('   in the high pool: feet at', feet(), '(water 5.0, floor 3.0)', flush=True)
    shot('sitting-raised-pool')
    put(-9, 6.2, -6)
    for _ in range(6):
        print('   on the chute', [round(v, 1) for v in feet()], flush=True)
        time.sleep(1)
    shot('sitting-raised-chute')
    put(15, -4, 0)
    time.sleep(1.5)
    was = feet()
    print('   in the room: feet at', was, '(floor -5.7)', words()[:12], flush=True)
    shot('sitting-raised-room')
    step('walks on its floor', moves(400) > .3, f'{feet()}', stop_on_fail=False)
    print('\n'.join(l for l in said(0) if 'volume' in l or 'dry' in l)[:900], flush=True)


def camp():
    opens('level-night-camp')
    switch('rest.visitors.enabled', 'false', 'true')
    for night in range(3):  # every second hour somebody comes: a whole night without is rare
        n = len(log().splitlines())
        press('Escape', ms=60)
        click('Rest / Wait', True, wait=3)
        time.sleep(.5)
        print('   the screen says', words()[:16], flush=True)
        shot('sitting-camp-screen')
        press('Enter')
        time.sleep(4)
        print('   after it', words()[:16], [l for l in said(n) if 'visitor' in l or 'rest' in l.lower()][:6], flush=True)
        shot(f'sitting-camp-{night}')
        if any('visitors:' in l for l in said(n)):
            time.sleep(2)
            shot('sitting-camp-visitor')
            break


def sea():
    opens('level-open-sea')
    switch('water.sea_wind_mps', '12', '25')
    time.sleep(6)
    for name in ('water.whitecaps', 'water.sea_far_waves', 'water.sea_long_swell'):
        for on in ('false', 'true'):
            switch(name, on)
            time.sleep(3)
            shot(f'sitting-sea-{name[6:]}-{on}')


def wild():
    opens('level-wildlife')
    switch('wildlife.enabled', 'false', 'true')
    step('the player walks', moves() > .5, stop_on_fail=False)
    press('F11')  # it starts with a body
    time.sleep(.3)
    view('wild-pond', (24, 7, 18), (0, 0, -4), 6)
    view('wild-overview', (0, 60, 85), (0, 0, -10), 6)
    print('\n'.join(l for l in said(0) if 'wildlife' in l)[:900], flush=True)


def breakin():
    """A theft from the counter under the trader's eyes, then the guard, then the jail: the log lines of LW-10."""
    opens('level-break-in')
    press('F11')
    time.sleep(1)
    for name in ('crime.witness.enabled', 'crime.report.walk', 'ai.flight.enabled'):
        switch(name, 'false', 'true')
    n = len(log().splitlines())
    law = lambda: [l for l in said(n) if 'crime' in l or 'jail' in l or 'arrest' in l]
    to(0, 5)
    to(-2.4, -.9)
    look([-2.8, 1.1, -2.0])
    print('   at the counter', feet(), words()[:12], flush=True)
    shot('sitting-breakin-counter')
    press('KeyE')
    step('the theft is an offence', until(lambda: any('offence' in l for l in law()), 6), law()[:4], stop_on_fail=False)
    step('somebody saw it', until(lambda: any('assessed' in l for l in law()), 6), law()[-3:], stop_on_fail=False)
    step('a report is on its way', until(lambda: any('report' in l for l in law()), 10), law()[-3:], stop_on_fail=False)
    came = until(lambda: find("jail"), 35, .5)
    step('the guard talks to you', came, words()[:16], stop_on_fail=False)
    shot('sitting-breakin-guard')
    if came:
        click('jail', wait=3)
        step('jail puts you in the pen', until(lambda: flat_dist(feet(), (17, 0, -6)) < 4, 10, .5), feet(), stop_on_fail=False)
        shot('sitting-breakin-jail')
    print('\n'.join(law())[:3000], flush=True)


def lab(level):
    """Any level of its own: opens it, flips every on/off switch of its panel both ways, takes a picture."""
    base = Path(os.environ.get('SCRIB_DEV_EXE', '')).parent / 'base/game'
    base = base if (base / 'scenes.ron').exists() else ROOT / 'bevyrrowind/base'
    scenes = (base / 'scenes.ron').read_text('utf8')
    at = scenes.find(f'name: "{level}"')
    if at < 0:
        return print(f'SKIP {level}: this build has no such scene', flush=True)
    kit = base / 'levels' / (re.search(r'level: "([^"]+)"', scenes[at:])[1] + '.kit.ron')
    names = re.findall(r'Toggle\([^\n]*?tunable: "([^"]+)"', kit.read_text('utf8')) if kit.exists() else []
    opens(level)
    shot(f'lab-{level}')
    for name in names:
        switch(name, 'false', 'true')
        time.sleep(1)
    time.sleep(2)
    print('   still there', alive(), '| switches', len(names), flush=True)


if __name__ == '__main__':
    limit = {'world': 190, 'forest': 130, 'sea': 170, 'breakin': 130}.get(sys.argv[1], 85)
    late = threading.Timer(limit, lambda: (print(f'LATE: stopped after {limit} s', flush=True), stop(), os._exit(2)))
    late.daemon = True
    late.start()
    try:
        globals()[sys.argv[1]](*sys.argv[2:])
    except BaseException:
        stop()  # else it answers to the next script
        raise
    finally:
        late.cancel()
    print('\n'.join(sorted(set(re.findall(r'(?:ERROR|panicked) .*', log())))[:10]), flush=True)
    stop()
