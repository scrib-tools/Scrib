#!/usr/bin/env node
// wiki-check.mjs: keeps the wiki true to the code (owner 2026-12-20, "the wiki should be enforced better").
// Node >= 18, no dependencies.
//
//   node tools/wiki-check.mjs refs    every code path a wiki page cites (`sf_x/src/a.rs:12`, `bevyrrowind/...:3`) exists
//                                     and the line is inside the file; exit 1 on a broken one (CI, blocking)
//   node tools/wiki-check.mjs drift   wiki pages whose crates changed since the page last did, most commits first
//                                     (`docs/SYSTEMS.md` rows map crates to pages); never fails
//   node tools/wiki-check.mjs drift --brief   the same in a few lines, for the start of a session
//
// Drift is a pointer, not a verdict: a commit that changes no behaviour needs no wiki line (CONTRIBUTING "Docs").
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const wiki = join(root, 'docs', 'wiki');

const pages = (d = wiki) => readdirSync(d, { withFileTypes: true }).flatMap((e) =>
  e.isDirectory() ? pages(join(d, e.name)) : e.name.endsWith('.md') ? [join(d, e.name)] : []);

/** Crate folder by name: `sf_water_bevy` -> `superfargoth/crates/sf_water_bevy`. */
function crates() {
  const map = new Map();
  for (const parent of ['superfargoth/crates', 'superfargoth/plugins', 'bevyrrowind/crates']) {
    const d = join(root, parent);
    if (existsSync(d)) for (const e of readdirSync(d, { withFileTypes: true })) if (e.isDirectory()) map.set(e.name, `${parent}/${e.name}`);
  }
  return map;
}

const lines = (p) => readFileSync(p, 'utf8').split('\n').length;

function refs() {
  const dirs = crates();
  const bad = [];
  let n = 0;
  const FULL = /(?<![\w/.-])((?:superfargoth|bevyrrowind|tools|docs)\/[\w./-]+\.(?:rs|wesl|wgsl|ron|toml|mjs|sh|md))(?::(\d+))?/g;
  const CRATE = /\b((?:sf|mw)_\w+)\/((?:src|shaders|tests|benches|assets)\/[\w./-]+\.\w+)(?::(\d+))?/g;
  for (const page of pages()) {
    const text = readFileSync(page, 'utf8');
    const name = relative(root, page).replace(/\\/g, '/');
    const check = (path, line, cited) => {
      n++;
      const full = join(root, path);
      if (!existsSync(full)) bad.push(`${name}: ${cited}: no such file`);
      else if (line && Number(line) > lines(full)) bad.push(`${name}: ${cited}: past the end (${lines(full)} lines)`);
    };
    for (const m of text.matchAll(FULL)) if (!/[*<]/.test(m[1])) check(m[1], m[2], m[0]);
    for (const m of text.matchAll(CRATE)) {
      const before = text[m.index - 1];
      if (before === '/' || !dirs.has(m[1]) || /[*<]/.test(m[2])) continue; // part of a full path, or a pattern
      check(`${dirs.get(m[1])}/${m[2]}`, m[3], m[0]);
    }
  }
  if (bad.length) {
    console.log(`wiki-check refs: ${bad.length} of ${n} code references are broken; fix the page (the code moved), never the code:`);
    bad.forEach((b) => console.log(`  ${b}`));
    process.exit(1);
  }
  console.log(`wiki-check refs: ${n} code references, all resolve`);
}

function drift(brief) {
  const dirs = crates();
  const stem = (c) => c.toLowerCase().replace(/(_(bevy|gpu|fx))+$/, '');
  const byStem = new Map();
  for (const name of dirs.keys()) byStem.set(stem(name), [...(byStem.get(stem(name)) ?? []), name]);
  // Page -> crate folders, from SYSTEMS.md rows (crates column, `sf_x(_bevy)` included through the stem).
  const pageCrates = new Map();
  for (const row of readFileSync(join(root, 'docs', 'SYSTEMS.md'), 'utf8').split('\n')) {
    if (!row.startsWith('| ')) continue;
    const cells = row.split('|');
    const ps = [...(cells[2] ?? '').matchAll(/\((wiki\/[\w/-]+\.md)\)/g)].map((m) => `docs/${m[1]}`);
    const cs = [...(cells[5] ?? '').matchAll(/\b((?:sf|mw)_\w+)/g)].flatMap((m) => byStem.get(stem(m[1])) ?? []);
    for (const p of ps) pageCrates.set(p, new Set([...(pageCrates.get(p) ?? []), ...cs.map((c) => dirs.get(c))]));
  }
  // One pass over the history: commit time and the files each touched.
  const since = '60 days ago';
  const log = execFileSync('git', ['log', `--since=${since}`, '--name-only', '--format=%x00%ct', '--', 'docs/wiki', 'superfargoth', 'bevyrrowind'],
    { cwd: root, encoding: 'utf8', maxBuffer: 1 << 28 });
  const commits = log.split('\0').filter(Boolean).map((c) => {
    const [t, ...files] = c.trim().split('\n');
    return { t: Number(t), files: files.filter(Boolean) };
  });
  const rows = [];
  for (const [page, folders] of pageCrates) {
    const last = commits.find((c) => c.files.includes(page))?.t ?? 0;
    const after = commits.filter((c) => c.t > last && c.files.some((f) => [...folders].some((d) => f.startsWith(`${d}/`))));
    if (after.length) rows.push({ page, n: after.length, last });
  }
  rows.sort((a, b) => b.n - a.n);
  const day = (t) => (t ? new Date(t * 1000).toISOString().slice(0, 10) : `before ${since}`);
  if (brief) {
    if (!rows.length) return;
    console.log(`Wiki drift (crates changed since the page did; a change of behaviour updates its page): ${rows.slice(0, 5)
      .map((r) => `${r.page.replace('docs/wiki/', '')} ${r.n}`).join(', ')}. All: node tools/wiki-check.mjs drift`);
    return;
  }
  console.log('commits  page last changed  page');
  rows.forEach((r) => console.log(`${String(r.n).padStart(7)}  ${day(r.last).padEnd(17)}  ${r.page}`));
}

const [cmd, flag] = process.argv.slice(2);
if (cmd === 'refs') refs();
else if (cmd === 'drift') {
  try {
    drift(flag === '--brief');
  } catch (e) {
    if (flag !== '--brief') throw e; // at session start a failure stays silent
  }
} else {
  console.error('usage: node tools/wiki-check.mjs refs | drift [--brief]');
  process.exit(2);
}
