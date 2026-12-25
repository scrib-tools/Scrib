# all_screens.py: opens every screen of the real game once, by the keys and buttons a player has. For each: does it come, does it go, what
# stays behind, which words are no words (a message's key, a record's id), and a picture. For breakage only; the look is the owner's.
#   python bevyrrowind/tools/play/all_screens.py <part>...      menu play rows settings things talk services lock box level death (about a minute each, the start of the game with it)
#   SCRIB_DEV_EXE=<exe>  another build.  SCREENS_OPEN=1  leaves the game open; a part then goes on in the game that is open.
# Not opened: recharging. `level` takes ten lessons first (half a minute). `death` comes last: it ends the character.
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
FINE = {'<', '>', ',', '-', '+', '...', '•', '·', '|', '/'}
PICK = "Apprentice's Lockpick"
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
        tabs(name, ['Graphics', 'Sound', 'Gameplay', 'Interface', 'Controls'])
        # Two texts read so: the row, and on the right the heading that explains it. The row is the one to click.
        row = lambda: min((t for t in texts() if t[2] == 'Key bindings'), key=lambda t: t[1], default=None)
        screen(name + '-keys', lambda: (r := until(row, 2, .1)) and click_at(r[1], r[0]), ['Jump', 'Forward', 'Moving'])
    screen(name, lambda: click('Options', True), ['Reset page', 'Graphics'], inside=pages)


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
    until(lambda: not find('Preparing shaders'), 40)  # until it goes no Escape is taken (BG-536), and one too many opens the menu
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
        ('rest', 'Rest / Wait', ['Rest or wait', 'Wait']), ('save', 'Save game', ['Save']), ('load', 'Load game', ['Load', 'No saves yet.']),
        ('quit', 'Quit', ['Yes', 'No']), ('leave', 'Main menu', ['Yes', 'No'])):
        screen(name, pause(row), sign)
        back()
    for name, tab, row in (('hud-layout', 'Interface', 'Arrange the HUD'), ('stuck', 'Gameplay', 'I am stuck')):  # two rows of Options
        pause('Options')()
        click(tab, True, wait=2)
        if not find(row):
            fault(name, f'no such row under {tab}: {words()[:20]}')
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
    screen('repair-by-hand', use('Repair Prongs', 'repair_prongs 2'), ['Damaged gear', '~nothing left that needs repair', '~Nothing you carry needs repair'])
    back()
    m45.go('Balmora, Guild of Fighters', 'wayn')
    boxes_ = [p for s, i, p, _, _ in places.refs() if s == 'balmora, guild of fighters' and i.startswith(('crate_01_', 'com_chest_01', 'de_p_chest'))]

    def open_one():
        for box in boxes_[:8]:  # a jump can end behind a wall or on another floor: the next one
            m45.beside_place(box)
            look(box)
            if until(lambda: find('Open'), .6, .1):
                return press('KeyE')
    screen('crate', open_one, ['Take all', 'Steal all', 'Nothing here'])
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


def meets(who):
    """Talks to somebody of this place. A jump beside them can end in a wall or behind a counter: the next side, then."""
    for x, z in ((0, 0), (2.4, 0), (0, -2.4), (2.4, -2.4)):  # `beside_place` itself stands at -1.2, +1.2
        at = nearest(who)[1]
        m45.beside_place((at[0] + x, at[1], at[2] + z))
        n = nearest(who)
        print(f'   {who}: {n[0]:.1f} m, {n[1][1] - feet()[1]:+.1f} m in height', flush=True)
        if n[0] < 2.6 and m45.talks(who, 5):
            return True
    fault('talk', f'{who} does not talk')
    picture('no-talk-' + who.split()[0])
    return False


def services():
    """What a person does for gold beside trade: repair, a ride with its loading screen. Enchanting has no screen, so nobody offers it."""
    enter()
    console('player->AddItem gold_001 9000')
    m45.go('Balmora, Guild of Fighters', 'wayn')
    if meets('wayn'):
        screen('repair-wayn', lambda: click('Repair', True, wait=2), ['Close'])
        until(lambda: find('Goodbye', True), 2, .1)
        click('Goodbye', True)
    back()
    who = 'masalinie merian'  # the guild's guide
    m45.go('Balmora, Guild of Mages', who)
    if until(lambda: nearest(who), 5) and meets(who):
        def rides():
            if not (click('Caldera') and click('Yes', True, wait=3)):
                return fault('travel', 'no ride to Caldera')
            seen = set()
            end = time.time() + 6
            while time.time() < end and not (seen and in_world()):
                seen |= set(words())
                time.sleep(.05)
            picture('loading')
            print('   while it loads:', sorted(t[:40] for t in seen)[:20], flush=True)
            time.sleep(1)  # still in the old place: the fade comes first
            until(in_world, 40, .5)
        screen('travel', lambda: click('Travel', True, wait=2), ['Close', 'Cancel'], close=lambda: None, inside=rides)
    back()


def lock():
    """A lock picked by hand, on the two chests of the Fighters Guild that are locked in the game's data."""
    enter()
    switched_on('lock.by_hand')
    console('player->AddItem pick_apprentice_01 3')
    m45.go('Balmora, Guild of Fighters', 'wayn')
    press('KeyI')  # the tool into the hand, from the bag
    until(lambda: find('Weight'), 3, .1)
    if focus(PICK):
        press('Enter')
    else:
        fault('bag', f'{PICK} is not in it: {words()[:12]}')
    back()
    key('KeyF', .5)
    for chest in [p for s, i, p, _, _ in places.refs() if s == 'balmora, guild of fighters' and i == 'com_chest_01_misc05']:
        for x, z in ((0, 0), (2.4, 0), (0, -2.4), (2.4, -2.4)):
            m45.beside_place((chest[0] + x, chest[1], chest[2] + z))
            look(chest)
            if until(lambda: find('Pick lock'), .6, .1):
                return screen('lock', lambda: press('KeyE'), ['~Uses left', '~feel for the spot']) and back()
    fault('lock', f'no prompt to pick it; on screen: {words()[:8]}')
    back()


def box():
    """A script's question with buttons, and a plain message."""
    enter()
    screen('question', lambda: console('MessageBox "Do you want to go on?" "Yes" "No"'), ['No'], close=lambda: click('No', True))
    read('message') if console('MessageBox "A plain message."') is not None else None
    back()


def level():
    enter()
    console('player->AddItem gold_001 9000')
    m45.train()
    screen('level-up', pause('Level up'), ['Level 2'])
    back()


def death():
    enter()
    press('F5')
    time.sleep(1)
    screen('death', lambda: console('player->SetHealth 0'), ['You have died'], close=lambda: click('Load the most recent save'))
    until(in_world, 60)
    read('after-the-load')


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
