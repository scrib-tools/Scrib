"""Render-app view of a slice of a Chrome trace (one JSON event per line), companion of trace_critpath.py.

usage: python bevyrrowind/tools/trace_render.py trace.json offset_bytes length_bytes [per_set]

1. Hand-off per frame: main frame, ExtractSchedule, the main thread's wait for the render app (sub app
   RenderExtractApp before ExtractSchedule), the render app's wall and the render thread's idle gap.
   Traced, the main thread is inflated more than the render thread: for who bounds an untraced frame use the
   bench CSV (frame_ms against main/busy/ms and render/thread/ms).
2. Render schedule split into its sets by the sf_diag stage markers (`sf_diag_bevy::stages::render::add::{{closure}}`:
   one start mark + one per set end, `--bench` runs only), with the systems overlapping each set (ms per frame,
   all threads). Main-app systems running at the same time on the worker threads are listed too: read the names.
3. ExtractSchedule systems, ms per frame.
"""
import re
import statistics as st
import sys
from collections import defaultdict

SETS = ['extract_commands', 'prepare_assets', 'prepare_meshes', 'create_views', 'specialize', 'prepare_views', 'queue',
        'phase_sort', 'prepare_resources', 'prepare_batch_phases', 'prepare_write_phase_buffers',
        'prepare_collect_phase_buffers', 'prepare_flush', 'prepare_bind_groups', 'prepare', 'render', 'cleanup']
MARK = 'system: name=\\"sf_diag_bevy::stages::render::add::{{closure}}\\"'
name_re = re.compile(r'"name":"((?:[^"\\]|\\.)*)"')
ph_re = re.compile(r'"ph":"(.)"')
tid_re = re.compile(r'"tid":(\d+)')
ts_re = re.compile(r'"ts":([0-9.]+)')
dur_re = re.compile(r'"dur":([0-9.]+)')


def load(path, off, length):
    stacks = defaultdict(list)
    spans = []
    with open(path, 'rb') as f:
        f.seek(int(off))
        f.readline()
        data = f.read(int(length)).decode('utf-8', 'replace').split('\n')
    for line in data:
        m = ph_re.search(line)
        t = tid_re.search(line)
        s = ts_re.search(line)
        if not m or not t or not s or m.group(1) not in 'BEX':
            continue
        tid, ts, ph = int(t.group(1)), float(s.group(1)), m.group(1)
        if ph == 'B':
            n = name_re.search(line)
            stacks[tid].append((n.group(1) if n else '', ts))
        elif ph == 'E':
            if stacks[tid]:
                name, start = stacks[tid].pop()
                spans.append((tid, name, start, ts, len(stacks[tid])))
        else:
            d, n = dur_re.search(line), name_re.search(line)
            if d:
                spans.append((tid, n.group(1) if n else '', ts, ts + float(d.group(1)), len(stacks[tid])))
    spans.sort(key=lambda x: x[2])
    return spans


def short(n):
    return n[15:-2] if n.startswith('system: name=') else n


def main():
    spans = load(sys.argv[1], float(sys.argv[2]), float(sys.argv[3]))
    per = int(sys.argv[4]) if len(sys.argv) > 4 else 8
    renders = [s for s in spans if s[1] == 'schedule: name=Render' and s[0] != 0]
    if not renders:
        print('no Render schedule in this slice')
        return
    rtid = renders[0][0]
    upd = [s for s in spans if s[0] == 0 and s[4] == 0 and s[1].startswith('update')]
    sub_ext = [s for s in spans if s[0] == 0 and s[1].startswith('sub app') and 'RenderExtractApp' in s[1]]
    ext = [s for s in spans if s[0] == 0 and s[1] == 'schedule: name=ExtractSchedule']
    rapp = sorted((s for s in spans if s[0] == rtid and s[1] == 'sub app: name=RenderApp'), key=lambda x: x[2])
    rows = []
    for u in upd:
        se = [s for s in sub_ext if s[2] >= u[2] and s[3] <= u[3]]
        ex = [s for s in ext if s[2] >= u[2] and s[3] <= u[3]]
        if se and ex:
            rows.append(((u[3] - u[2]) / 1e3, (ex[0][3] - ex[0][2]) / 1e3, (ex[0][2] - se[0][2]) / 1e3))
    gaps = [(rapp[i + 1][2] - rapp[i][3]) / 1e3 for i in range(len(rapp) - 1)]
    if rows:
        f, e, w = zip(*rows)
        print(f'1. frames {len(rows)}: main frame median {st.median(f):.2f} ms, extract {st.median(e):.2f}, main waits for '
              f'the render app {st.median(w):.2f}; render app {st.median([(s[3] - s[2]) / 1e3 for s in rapp]):.2f}, '
              f'render thread idle {st.median(gaps) if gaps else float("nan"):.2f}')
    marks = sorted(s[2] for s in spans if s[1] == MARK)
    systems = [s for s in spans if s[1].startswith('system: name=')]
    wall = defaultdict(list)
    ov = defaultdict(lambda: defaultdict(float))
    nf = 0
    for r in renders:
        m = [t for t in marks if r[2] <= t <= r[3]][:17]
        if len(m) < 17:
            continue
        nf += 1
        for name, (a, b) in zip(SETS, [(m[i], m[i + 1]) for i in range(16)] + [(m[16], r[3])]):
            wall[name].append(b - a)
            for s in systems:
                if s[3] > a and s[2] < b and s[1] != MARK and "run_render_schedule" not in s[1]:
                    ov[name][short(s[1])] += min(b, s[3]) - max(a, s[2])
    print(f'\n2. Render sets ({nf} frames with stage marks), median ms; systems overlapping each, ms per frame')
    for name in SETS:
        if wall[name]:
            print(f'== {name}: {st.median(wall[name]) / 1e3:.3f}')
            for k, v in sorted(ov[name].items(), key=lambda x: -x[1])[:per]:
                print(f'   {v / nf / 1e3:6.3f}  {k[:140]}')
    ew = [(s[2], s[3]) for s in ext]
    et = defaultdict(float)
    for s in systems:
        if any(a <= s[2] and s[3] <= b for a, b in ew):
            et[short(s[1])] += s[3] - s[2]
    print('\n3. ExtractSchedule systems, ms per frame')
    for k, v in sorted(et.items(), key=lambda x: -x[1])[:20]:
        print(f'   {v / max(len(ew), 1) / 1e3:6.3f}  {k[:140]}')


main()
