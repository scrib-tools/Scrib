// Which cameras code asks for. Beside the game's camera there can be others that draw into an image (the picture studio):
// a query of "the" camera must say which it means, or it takes the wrong one. Every non-test query with `With<Camera3d>`,
// or over `&Camera` with no filter, needs `GameView` or `Without<Offscreen>` (sf_view_bevy), or a comment on its line or
// one of the three above: `// cameras: all (<reason>)`.
// `node tools/camera-census.mjs` lists them, `--check` also fails on one.
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

const ROOTS = ['superfargoth/crates', 'bevyrrowind/crates', 'bevyrrowind/apps'];
const files = [];
const walk = (dir) => {
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, e.name).replaceAll('\\', '/');
    if (e.isDirectory()) {
      if (!['target', 'examples', 'tests', 'benches'].includes(e.name)) walk(path);
    } else if (e.name.endsWith('.rs') && !/(^|_|\/)tests?(_|\.)/.test(path.slice(path.lastIndexOf('/')))) files.push(path);
  }
};
ROOTS.forEach(walk);

// The text of `Query<...>` or `query_filtered::<...>` from its `<`.
const generics = (text, at) => {
  let depth = 0;
  for (let i = at; i < text.length; i++) {
    if (text[i] === '<') depth++;
    else if (text[i] === '>' && text[i - 1] !== '-' && --depth === 0) return text.slice(at, i + 1);
  }
  return '';
};

const found = [];
for (const file of files) {
  let text = readFileSync(file, 'utf8');
  const tests = text.search(/#\[cfg\(test\)\]\s*(pub(\(crate\))?\s+)?mod \w+ \{/);
  if (tests >= 0) text = text.slice(0, tests);
  const lines = text.split('\n');
  for (const m of text.matchAll(/\b(?:Query|Single|QueryState|query_filtered::|query::)\s*</g)) {
    const body = generics(text, m.index + m[0].length - 1);
    const plain = /&(mut |'\w+ )?Camera\b/.test(body) && !/\bWith(out)?</.test(body);
    if (!/\bWith<Camera3d>/.test(body) && !plain) continue;
    if (/GameView|Offscreen/.test(body)) continue;
    const line = text.slice(0, m.index).split('\n').length;
    if (lines.slice(Math.max(0, line - 4), line).some((l) => /\/\/ cameras: all \(.+\)/.test(l))) continue;
    found.push(`${file}:${line}: ${body.replace(/\s+/g, ' ').slice(0, 110)}`);
  }
}
for (const f of found) console.log(f);
console.log(`camera-census: ${found.length} queries that do not say which camera they mean`);
if (process.argv.includes('--check') && found.length) process.exit(1);
