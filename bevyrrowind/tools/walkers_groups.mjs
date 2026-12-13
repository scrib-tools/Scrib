#!/usr/bin/env node
// The module groups of `mw_walkers_bevy` and the uses between them (superfargoth/docs/specs/crate-splits.md section 1,
// slice S3a): every `crate::<module>` / `super::<module>` use from a lower group into a higher one, which would be a
// dependency cycle once the groups are crates (S3b-d). Exit 1 when there is any.
//
//   node bevyrrowind/tools/walkers_groups.mjs [src folder]
//
// Groups: core <- held <- activities; core <- expression. A file's group is its module's (a test file `<module>_...`
// goes with `<module>`), unless `FILES` places it: the cross tests use both activities and expression (activities
// takes expression as a dev-dependency), and some test files are named after a lower module but test activities.
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

const GROUPS = {
  held: ['held', 'held_host', 'lead_in', 'footing'],
  activities: ['activities', 'activity', 'doing', 'slot_use', 'npc_hold', 'errand', 'stand_in', 'standing', 'labels', 'body_lost', 'use_verb'],
  expression: ['expression', 'greeting', 'head_track', 'mannerism'],
};
/// Files placed by hand: the cross tests, and test files whose name points at a lower group.
const FILES = {
  performer_tests: 'cross',
  post_tests: 'cross',
  mannerism_tests: 'cross',
  held_real_tests: 'activities',
  turn_clips_real_tests: 'activities',
  joins_measure_tests: 'activities',
  seat_at_table_tests: 'activities',
  spot_clip_tests: 'activities',
  lead_in_tests: 'activities',
};
const ALLOWED = {
  core: ['core'],
  held: ['core', 'held'],
  activities: ['core', 'held', 'activities'],
  expression: ['core', 'expression'],
  cross: ['core', 'held', 'activities', 'expression', 'cross'],
};

const src = process.argv[2] ?? 'bevyrrowind/crates/mw_walkers_bevy/src';
const files = readdirSync(src).filter((f) => f.endsWith('.rs') && f !== 'lib.rs');
const mods = new Set(files.map((f) => f.slice(0, -3)));

function groupOf(mod) {
  if (FILES[mod]) return FILES[mod];
  for (const [g, ms] of Object.entries(GROUPS)) {
    for (const m of ms) {
      if (mod === m || mod.startsWith(`${m}_`)) return g;
    }
  }
  return 'core';
}

let bad = 0;
for (const f of files.sort()) {
  const mod = f.slice(0, -3);
  const g = groupOf(mod);
  const text = readFileSync(join(src, f), 'utf8').replace(/\/\/[^\n]*/g, '');
  const seen = new Map();
  for (const m of text.matchAll(/\b(?:crate|super)::(\{[^}]*\}|\w+)/gs)) {
    const body = m[1];
    const names = body.startsWith('{') ? [...body.matchAll(/(?:^|[{,\s])(\w+)/g)].map((x) => x[1]) : [body];
    const line = text.slice(0, m.index).split('\n').length;
    for (const n of names) {
      if (!mods.has(n)) continue;
      const gn = FILES[n] ?? groupOf(n);
      if (!ALLOWED[g].includes(gn)) {
        if (!seen.has(n)) seen.set(n, []);
        seen.get(n).push(line);
      }
    }
  }
  for (const [n, lines] of seen) {
    bad += 1;
    console.log(`${f} [${g}] -> ${n} [${FILES[n] ?? groupOf(n)}] lines ${lines.slice(0, 8).join(', ')}`);
  }
}
console.log(`walkers_groups: ${bad} upward uses`);
process.exit(bad === 0 ? 0 : 1);
