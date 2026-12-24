# all_screens.py: opens every screen of the real game once, by the keys and buttons a player has. For each: does it come, does it go, what
# stays behind, which words are no words (a message's key, a record's id), and a picture. For breakage only; the look is the owner's.
#   python bevyrrowind/tools/play/all_screens.py <part>...      menu play rows settings things talk (about a minute each, the start of the game with it)
#   SCRIB_DEV_EXE=<exe>  another build.  SCREENS_OPEN=1  leaves the game open; a part then goes on in the game that is open.
# Not opened: repair and travel by a person, enchanting, recharging, the lock, level up, death (m45.py, m4.py open the last two).
# Things and places come from the console, so this proves the screens, not the way to them. Exit code 1 when one did not open or close.
import os, re, shutil, sys, time
from drive import *
import m1, m45, places

DATA = OUT / 'all-screens'
LOG = ROOT / 'bevyrrowind/target/run_dev.err.log'
PROFILE = OUT / 'owner-profile.toml'  # the mods to play with, a profile of the game; without it the game's own defaults
SETTINGS = {'ui.theme.active': 'quiet', 'ui.main_menu.look': 'modern'}
HUD = re.compile(r'^(Health|Magicka|Fatigue|[NSEW]{1,2} \d{3}|\d+(/\d+)?)$')
NO_WORDS = re.compile(r'^[a-z][a-z0-9]*([-_.][a-z0-9]+)+$|^s[A-Z][a-z]\w+$|[{}]|\ufffd|%[A-Z]|MISSING|^\W*$')
FINE = {'<', '>', ',', '-', '+', '...', '•', '|', '/'}
faults = []


def fault(screen, what):
    faults.append((screen, what))
    print(time.strftime('%T'), 'FAULT', screen, '|', what, flush=True)


def log():
    return re.sub(r'\x1b\[[0-9;]*m', '', LOG.read_text('utf8', 'replace'))


def picture(name):
    """`shot` without its second of waiting: the picture is of the next frame."""
    ex('screenshot', path=str(OUT / f'shots/all-{name}.png'))
    time.sleep(.15)


def shows(sign):
    return next((s for s in sign if find(s.lstrip('~'), s[0] != '~')), None)


def screen(name, open_it, sign, close=lambda: press('Escape'), inside=None):
    """Opens a screen (one of the words `sign` stands on it, exactly, or within a text after `~`), reads it, does `inside`, closes it again."""
    before = words()
    open_it()
    if not until(lambda: shows(sign), 5, .1):
        fault(name, f'does not open; on screen: {[t[:40] for t in words() if t not in before][:14]}')
        picture(name)
        return False
    time.sleep(.25)  # it slides in
    read(name)
    if inside:
        inside()
    close()
    if not until(lambda: not shows(sign), 4, .1):
        fault(name, 'does not close')
        press('Escape')
        time.sleep(.5)
    left = [t for t in words() if t not in before and not HUD.match(t)]
    if left:
        print('   left on screen after', name, [t[:60] for t in left][:6], flush=True)
    return True


def read(name):
    """The words of what stands there, those that are none, and a picture."""
    w = words()
    picture(name)
    print(time.strftime('%T'), 'SEEN', name, len(w), [t[:48] for t in w][:60], flush=True)
    for t in w:
        for line in t.splitlines():
            if line.strip() and line not in FINE and NO_WORDS.search(line):
                fault(name, f'no word a player reads: {line[:80]!r}')


# --- the parts --------------------------------------------------------------------------------------------------------
def begin(saves=None):
    shutil.rmtree(DATA, ignore_errors=True)  # its own folder, made by the run before
    (DATA / 'profiles').mkdir(parents=True)
    (DATA / 'intro_seen').touch()
    if saves:
        shutil.copytree(saves, DATA / 'saves')
    mods = PROFILE.read_text('utf8').split('[settings')[0] if PROFILE.exists() else ''
    rows = '\n'.join(f'"{k}" = "{v}"' for k, v in SETTINGS.items())
    if mods:
        (DATA / 'profiles/default.toml').write_text(f'{mods}[settings.bevyrrowind]\n{rows}\n', 'utf8', newline='\n')
    t = time.time()
    step('the game starts', start(DATA, '--setup', 'skip') and until(lambda: find('New Game', True), 20, .2), f'{time.time() - t:.0f} s')


def tabs(name, names):
    for t in names:
        if click(t, True, wait=2):
            time.sleep(.2)
            read(f'{name}-{t.lower()}')
        else:
            fault(f'{name}-{t.lower()}', 'no such tab')


def options(name):
    def pages():
        tabs(name, ['Display', 'Graphics', 'Advanced', 'Audio', 'Interface', 'Gameplay'])
        screen(name + '-keys', lambda: click('Key bindings', True), ['Jump', 'Move Forward', 'Movement'])
    screen(name, lambda: click('Options', True), ['Mouse Sensitivity'], inside=pages)


def into_world():
    end = time.time() + 40
    while time.time() < end and not in_world():
        if find('Begin', True):
            click('Begin', True, wait=1)
        time.sleep(.3)
    step('the world is there', in_world())


def menu():
    read('main_menu')
    options('options-from-menu')
    if click('New Game', True) and until(lambda: find('Begin', True), 8, .1):
        time.sleep(.5)
        tabs('creation', ['Race', 'Sex', 'Face', 'Hair', 'Class', 'Birthsign', 'Review', 'Name'])
        into_world()
        read('hud')
    else:
        fault('creation', 'does not open')


def enter():
    """Into play, from the main menu when that is where the game stands."""
    if find('New Game', True):
        click('New Game', True)
        until(lambda: find('Begin', True), 8, .1)
        into_world()


def back():
    """Out of every screen, by Escape."""
    for _ in range(5):
        if until(lambda: in_world() and not find('Resume', True), .3, .1):
            return
        press('Escape', ms=60)
        time.sleep(.15)
    fault('?', f'no way back into the game: {words()[:12]}')


pause = lambda row: lambda: (press('Escape', ms=60), click(row, True, wait=2))


def play():
    enter()
    screen('pause', lambda: press('Escape'), ['Resume'])
    screen('bag', lambda: press('KeyI'), ['Weight', 'Bag'], inside=lambda: tabs('bag', ['Character', 'Bag']))
    back()
    screen('journal', lambda: press('KeyJ'), ['Journal', 'Quests', 'Topics'])
    back()
    screen('map', lambda: press('KeyM'), ['Map', 'World', 'Local', 'Pin'])
    back()


def rows():
    enter()
    for name, row, sign in (
        ('character', 'Character', ['Attributes', 'Strength']), ('magic', 'Magic', ['Powers', 'Other spells', 'Spells']),
        ('rest', 'Rest / Wait', ['Rest or wait', 'Wait']), ('save', 'Save game', ['Save']), ('load', 'Load game', ['Load']),
        ('hud-layout', 'HUD layout', ['Part']), ('quit', 'Quit', ['Yes', 'No']), ('leave', 'Main menu', ['Yes', 'No']),
        ('stuck', 'I am stuck', ['Yes', 'No'])):
        screen(name, pause(row), sign)
        back()


def settings():
    enter()
    press('Escape')
    options('options-in-play')
    back()


def focus(item):
    """Goes right through the bag until the focused thing is `item`."""
    for _ in range(40):
        if find(item, True):
            return True
        press('ArrowRight', ms=50)
    return False


def use(item, *given):
    """Opens the bag, goes to an item and uses it."""
    def do():
        for line in given:
            console('player->AddItem ' + line)
        press('KeyI')
        until(lambda: find('Weight'), 3, .1)
        if focus(item):
            press('Enter')
        else:
            fault('bag', f'{item} is not in it')
    return do


def switched_on(*names):
    """Screens that are built and still off in the game (2026-12-25): they are opened all the same."""
    for n in names:
        console(f'set {n} true')


def things():
    enter()
    switched_on('alchemy.enabled', 'self_repair.enabled')
    screen('book', use('Brief History of the Empire v 1', 'bk_BriefHistoryEmpire1 1'), ['Previous', 'Next'])
    back()
    screen('alchemy', use("Apprentice's Mortar and Pestle", 'apparatus_a_mortar_01 1', 'ingred_saltrice_01 3', 'ingred_marshmerrow_01 3'), ['Brew a potion', 'Brew'])
    back()
    screen('repair-by-hand', use('Repair Prongs', 'repair_prongs 2'), ['Damaged gear'])
    back()
    m45.go('Balmora, Guild of Fighters', 'wayn')
    boxes_ = [p for s, i, p, _, _ in places.refs() if s == 'balmora, guild of fighters' and i.startswith(('crate_01_', 'com_chest_01', 'de_p_chest'))]

    def open_one():
        for box in boxes_[:8]:  # a jump can end behind a wall or on another floor: the next one
            m45.beside_place(box)
            look(box)
            if until(lambda: find('Open'), .6, .1):
                return press('KeyE')
    screen('crate', open_one, ['Take all', 'Steal all'])
    back()


def talk():
    enter()
    console('player->AddItem gold_001 9000')
    people = (("Seyda Neen, Arrille's Tradehouse", 'arrille', ['Persuasion', 'Barter']),
              ('Balmora, Guild of Mages', 'marayn dren', ['Spells', 'Training']))
    for cell, who, rows_ in people:
        m45.go(cell, who)
        for _ in range(3):
            m45.beside(who)
            if nearest(who)[0] < 3:
                break
        if not m45.talks(who, 12):
            fault('talk', f'{who} does not talk')
            continue
        read('talk-' + who.split()[0])
        for row in rows_:
            screen(f'{row.lower()}-{who.split()[0]}', lambda: click(row, True, wait=2), ['Close', 'Accept', 'Buy', '~Admire', 'Cancel'])
            until(lambda: find('Goodbye', True), 2, .1)
        click('Goodbye', True)
        back()


if __name__ == '__main__':
    parts = sys.argv[1:] or ['menu', 'play', 'rows', 'settings']
    if not (os.environ.get('SCREENS_OPEN') and PID.exists() and alive()):
        begin()
    began = time.time()
    try:
        for p in parts:
            print(time.strftime('%T'), '=====', p, flush=True)
            globals()[p]()
    finally:
        said = sorted({re.sub(r'\d{3,}', '#', l[28:240]) for l in log().splitlines() if re.search(r' ERROR | panicked|failed to load|not found', l)})
        print(f'{time.time() - began:.0f} s;', len(faults), 'faults', *(f'{s} | {w}' for s, w in faults), sep='\n  ')
        print(len(said), 'kinds of error in the log', *said[:20], sep='\n  ', flush=True)
        if not os.environ.get('SCREENS_OPEN'):
            stop()
    sys.exit(bool(faults))
