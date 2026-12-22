# places.py: where people and doors stand, read from the installed Morrowind.esm (positions and names only).
#   python places.py find <id or cell>      every placement of a person or thing; every door into a cell
# world(x, y, z) turns the game's units into the engine's metres (mw_world::convert: 0.9144 / 64, Y up, -Y is +Z).
import functools, pickle, struct, sys
from pathlib import Path

ESM = 'C:/Program Files (x86)/Steam/steamapps/common/Morrowind/Data Files/Morrowind.esm'
CACHE = Path(__file__).resolve().parents[3] / 'target/play/places.pickle'
M = 0.9144 / 64
world = lambda x, y, z: (x * M, z * M, -y * M)
text = lambda b: b.split(b'\0')[0].decode('cp1252').lower()


@functools.lru_cache
def refs(esm=ESM):
    """Every placement: (space, id, (x, y, z) in metres, door goal space or None, (x, y, z) behind the door)."""
    if CACHE.exists():
        return pickle.loads(CACHE.read_bytes())
    d, o, out = open(esm, 'rb').read(), 0, []
    while o < len(d):
        kind, n = d[o:o + 4], struct.unpack_from('<I', d, o + 4)[0]
        body, o = d[o + 16:o + 16 + n], o + 16 + n
        if kind != b'CELL':
            continue
        space, ref, i = '', None, 0
        def done(r):
            if r and b'DATA' in r:
                x, y, z = struct.unpack_from('<3f', r[b'DATA'])
                goal = None
                if b'DODT' in r:
                    goal = (text(r.get(b'DNAM', b'')) or 'outside', world(*struct.unpack_from('<3f', r[b'DODT'])))
                out.append((space, text(r.get(b'NAME', b'')), world(x, y, z), *(goal or (None, None))))
        while i < len(body):
            k, m = body[i:i + 4], struct.unpack_from('<I', body, i + 4)[0]
            v, i = body[i + 8:i + 8 + m], i + 8 + m
            if k == b'FRMR':
                done(ref)
                ref = {}
            elif ref is not None:
                ref[k] = v
            elif k == b'NAME':
                space = text(v)
            elif k == b'DATA' and len(v) >= 12 and not struct.unpack_from('<I', v)[0] & 1:
                space = 'outside'
        done(ref)
    CACHE.parent.mkdir(parents=True, exist_ok=True)
    CACHE.write_bytes(pickle.dumps(out))
    return out


def person(name):
    """(space, position) of the first placement of `name`."""
    return next(((s, p) for s, i, p, _, _ in refs() if i == name), None)


def doors(frm, to):
    """The doors in `frm` that lead to `to`: (door position, position behind it)."""
    return [(p, q) for s, _, p, g, q in refs() if g == to and s == frm]


if __name__ == '__main__':
    word = sys.argv[2].lower()
    for s, i, p, g, q in refs():
        if word in (i, s if g else None, g):
            print(s, '|', i, [round(v, 1) for v in p], '->', g, q and [round(v, 1) for v in q])
