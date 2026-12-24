#!/usr/bin/env node
// lanes.mjs: no cloud lane stands without work (owner 2026-12-24: "make sure we are always filling all the lanes").
// Node >= 18, no dependencies. The lanes, their cloud tasks and the end date are `docs/briefs/lanes/LANES.txt`, the free work
// `docs/briefs/lanes/NEXT.md`, both on the branch `claude/orders`. After the end date, or without the file, it says nothing.
//
//   node tools/lanes.mjs                    one line per lane, then the free rows
//   node tools/lanes.mjs brief              one line, for the SessionStart hook in .claude/settings.json (no network)
//   node tools/lanes.mjs watch <epoch>      looks every 5 minutes, exits when a lane went quiet or rows run out (a lane once per quiet spell)
//
// "Quiet" = no push for QUIET_MIN minutes. A lane pushes at least every 45 minutes, so then look at its last run (RemoteTrigger
// list_runs with the task id) and start it (`run`) when none is at work.
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const QUIET_MIN = 75;
const MIN_ROWS = 5;
const DIR = 'docs/briefs/lanes';
const seenFile = join(root, '.sessions', 'lanes-seen.json');

const git = (...args) => execFileSync('git', args, { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'], timeout: 60_000 });
const quietly = (f, otherwise) => { try { return f(); } catch { return otherwise; } };
const order = (name) => quietly(() => git('show', `origin/claude/orders:${DIR}/${name}`), null);

function look() {
  const list = order('LANES.txt');
  if (!list) return null;
  const until = Date.parse(/^until (\S+)/m.exec(list)?.[1] ?? '');
  if (!(Date.now() < until)) return null;
  const lines = git('for-each-ref', '--format=%(refname:lstrip=3) %(committerdate:unix)', 'refs/remotes/origin/claude').trim().split('\n');
  const pushed = new Map(lines.map((l) => l.split(' ')).map(([b, t]) => [b, Number(t)]));
  const rows = [...(order('NEXT.md') ?? '').matchAll(/^### (\S+)/gm)].map((m) => m[1]);
  const free = rows.filter((r) => !pushed.has(`claude/after-${r}`));
  const claims = new Map(); // lane -> the branches of the rows it took
  for (const row of rows.filter((r) => pushed.has(`claude/after-${r}`))) {
    const branch = `claude/after-${row}`;
    const log = quietly(() => git('log', '--first-parent', '--format=%s', '--grep=^Claim: ', `origin/main..origin/${branch}`), '');
    const lane = /^Claim: (?:claude\/)?(?:lane-)?([a-z0-9]+)/m.exec(log)?.[1];
    if (lane) claims.set(lane, [...(claims.get(lane) ?? []), branch]);
  }
  const lanes = list.split('\n').filter((l) => /^\w+ trig_/.test(l)).map((l) => {
    const [name, task, ...own] = l.trim().split(/\s+/);
    const branches = [...own, ...(claims.get(name) ?? [])].filter((b) => pushed.has(b));
    const last = Math.max(0, ...branches.map((b) => pushed.get(b)));
    const branch = branches.find((b) => pushed.get(b) === last) ?? own[0];
    return { name, task, branch, last, minutes: Math.round((Date.now() / 1000 - last) / 60) };
  });
  return { lanes, free, quiet: lanes.filter((l) => l.minutes > QUIET_MIN) };
}

const fetchAll = () => quietly(() => git('fetch', '-q', '--prune', 'origin', '+refs/heads/claude/*:refs/remotes/origin/claude/*'), null);
const line = (l) => `${l.name}: ${l.minutes} min since the last push (${l.branch}), task ${l.task}`;

const [mode, arg] = process.argv.slice(2);
if (mode === 'brief') {
  const s = quietly(look, null);
  if (s) {
    console.log(`Cloud lanes (owner 2026-12-24: every lane always has work): ${s.lanes.length - s.quiet.length} of ${s.lanes.length} pushed in the last ${QUIET_MIN} min as of the last fetch` +
      `${s.quiet.length ? `, quiet: ${s.quiet.map((l) => l.name).join(', ')}` : ''}; ${s.free.length} free rows. Whoever coordinates keeps ${MIN_ROWS} rows free in NEXT.md (claude/orders) and starts quiet lanes: node tools/lanes.mjs`);
  }
} else if (mode === 'watch') {
  const end = Number(arg) * 1000;
  for (;;) {
    fetchAll();
    const s = quietly(look, null);
    if (s) {
      const seen = existsSync(seenFile) ? JSON.parse(readFileSync(seenFile, 'utf8')) : {};
      const fresh = s.quiet.filter((l) => seen[l.name] !== l.last);
      const short = s.free.length < MIN_ROWS && seen.rows !== s.free.length;
      writeFileSync(seenFile, JSON.stringify({ ...seen, ...Object.fromEntries(fresh.map((l) => [l.name, l.last])), rows: s.free.length }));
      if (fresh.length || short) {
        console.log(['LANES', ...fresh.map((l) => `QUIET ${line(l)}`), ...(short ? [`FILL NEXT.md: only ${s.free.length} free rows (${s.free.join(', ')})`] : [])].join('\n'));
        process.exit(0);
      }
    }
    if (Date.now() >= end) { console.log('DEADLINE'); process.exit(0); }
    await new Promise((r) => setTimeout(r, 300_000));
  }
} else {
  fetchAll();
  const s = look();
  console.log(s ? [...s.lanes.sort((a, b) => b.minutes - a.minutes).map((l) => `${l.minutes > QUIET_MIN ? 'QUIET ' : ''}${line(l)}`), `free rows: ${s.free.join(', ') || 'none'}`].join('\n') : 'no lanes: LANES.txt is missing or its end date has passed');
}
