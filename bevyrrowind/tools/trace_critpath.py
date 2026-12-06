"""Critical-path analysis of main-app schedules in a slice of a Chrome trace (one JSON event per line).

usage: python bevyrrowind/tools/trace_critpath.py trace.json offset_bytes length_bytes schedule [schedule...]
Per schedule instance on the main thread (tid 0): wall time with 0 / 1 / 2+ systems running; per system its share of
the wall (each instant split between the systems running then), the time it ran alone (on the critical path), its total
and its mean start offset in the schedule (order); sync points
(ApplyDeferred = clusters of `system_commands` spans), their cost and the systems whose commands cost most; and
what fills the "none running" time (executor ticks, condition checks, commands).
"""
import re
import sys
from collections import defaultdict

path, off, length = sys.argv[1], int(float(sys.argv[2])), int(float(sys.argv[3]))
schedules = sys.argv[4:]
TOP = 30
name_re = re.compile(r'"name":"((?:[^"\\]|\\.)*)"')
ph_re = re.compile(r'"ph":"(.)"')
tid_re = re.compile(r'"tid":(\d+)')
ts_re = re.compile(r'"ts":([0-9.]+)')
dur_re = re.compile(r'"dur":([0-9.]+)')

stacks = defaultdict(list)
spans = []  # (tid, name, start, end, depth)
with open(path, 'rb') as f:
    f.seek(off)
    f.readline()
    data = f.read(length).decode('utf-8', 'replace').split('\n')
for line in data:
    m = ph_re.search(line)
    if not m:
        continue
    ph = m.group(1)
    if ph not in 'BEX':
        continue
    t = tid_re.search(line); s = ts_re.search(line)
    if not t or not s:
        continue
    tid = int(t.group(1)); ts = float(s.group(1))
    if ph == 'B':
        n = name_re.search(line)
        stacks[tid].append((n.group(1) if n else '', ts))
    elif ph == 'E':
        if stacks[tid]:
            name, start = stacks[tid].pop()
            spans.append((tid, name, start, ts, len(stacks[tid])))
    else:
        d = dur_re.search(line); n = name_re.search(line)
        if d:
            spans.append((tid, n.group(1) if n else '', ts, ts + float(d.group(1)), len(stacks[tid])))

spans.sort(key=lambda s: s[2])


def short(n):
    i = n.find('name=\\"')
    return n[i + 7:-2] if i >= 0 else n


systems = [s for s in spans if s[1].startswith('system: ')]
cmds = [s for s in spans if s[1].startswith('system_commands: ')]
conds = [s for s in spans if s[1].startswith('check_conditions')]
execs = [s for s in spans if s[1].startswith('multithreaded executor')]


def within(lst, a, b):
    return [s for s in lst if s[2] >= a and s[3] <= b]


for sched in schedules:
    inst = [s for s in spans if s[0] == 0 and s[1] == 'schedule: name=' + sched]
    if not inst:
        print('no instance of', sched)
        continue
    lo, hi = inst[0][2], inst[-1][3]
    every = defaultdict(int); inn = defaultdict(int)
    k = 0
    for s in systems:
        if s[2] < lo or s[3] > hi:
            continue
        every[s[1]] += 1
        while k < len(inst) and inst[k][3] < s[2]:
            k += 1
        if k < len(inst) and inst[k][2] <= s[2] and s[3] <= inst[k][3]:
            inn[s[1]] += 1
    mine = {n for n in every if inn[n] >= 0.95 * every[n]}
    share = defaultdict(float); alone = defaultdict(float); total = defaultdict(float); runs = defaultdict(int); startoff = defaultdict(float)
    t0 = t1 = t2 = 0.0; wall = 0.0
    sync_n = 0; sync_t = 0.0; cmd_by = defaultdict(float); cmd_n = 0
    none_cmd = none_exec = 0.0
    for (_, _, a, b, _) in inst:
        wall += b - a
        inside = [s for s in within(systems, a, b) if s[1] in mine]
        evs = []
        for s in inside:
            evs.append((s[2], 1, s)); evs.append((s[3], -1, s))
            total[s[1]] += s[3] - s[2]; runs[s[1]] += 1; startoff[s[1]] += s[2] - a
        evs.sort(key=lambda e: (e[0], e[1]))
        running = set(); last = a; gaps = []
        for (t, kind, s) in evs:
            dt = t - last
            if dt > 0:
                if len(running) == 0:
                    t0 += dt; gaps.append((last, t))
                elif len(running) == 1:
                    t1 += dt; alone[next(iter(running))[1]] += dt
                else:
                    t2 += dt
                for r in running:
                    share[r[1]] += dt / len(running)
            last = t
            if kind == 1: running.add(s)
            else: running.discard(s)
        t0 += b - last; gaps.append((last, b))
        # Sync points: system_commands spans of this schedule's systems, clustered (gap < 3 us).
        cs = [c for c in within(cmds, a, b) if 'system: ' + c[1][len('system_commands: '):] in mine]
        cs.sort(key=lambda c: c[2])
        prev_end = None; cl_start = None
        for c in cs:
            cmd_by[c[1]] += c[3] - c[2]; cmd_n += 1
            if prev_end is None or c[2] - prev_end > 3.0:
                if prev_end is not None:
                    sync_n += 1; sync_t += prev_end - cl_start
                cl_start = c[2]
            prev_end = max(prev_end or 0, c[3])
        if prev_end is not None:
            sync_n += 1; sync_t += prev_end - cl_start
        # What fills the gaps: commands and executor ticks overlapping them (any thread).
        ex = within(execs, a, b)
        for (g0, g1) in gaps:
            for c in cs:
                none_cmd += max(0.0, min(g1, c[3]) - max(g0, c[2]))
            for e in ex:
                none_exec += max(0.0, min(g1, e[3]) - max(g0, e[2]))
    n = len(inst)
    ms = lambda v: v / n / 1000
    print(f"== {sched}: {n} instances, wall {ms(wall):.3f} ms; none {ms(t0):.3f}, one {ms(t1):.3f}, 2+ {ms(t2):.3f}; "
          f"systems/inst {sum(runs.values())/n:.0f} (distinct {len(runs)})")
    print(f"   sync points/inst {sync_n/n:.1f} = {ms(sync_t):.3f} ms (commands {cmd_n/n:.0f} spans); none-time overlapped by "
          f"commands {ms(none_cmd):.3f}, by executor spans (any thread) {ms(none_exec):.3f}")
    print("   share ms | alone ms | total ms | start ms | system")
    for name, v in sorted(share.items(), key=lambda kv: -kv[1])[:TOP]:
        print(f"   {ms(v):6.3f} | {ms(alone[name]):6.3f} | {ms(total[name]):6.3f} | {startoff[name]/max(runs[name],1)/1000:6.2f} | {short(name)[:110]}")
    print("   commands ms | system")
    for name, v in sorted(cmd_by.items(), key=lambda kv: -kv[1])[:10]:
        print(f"   {ms(v):6.3f} | {short(name)[:110]}")
