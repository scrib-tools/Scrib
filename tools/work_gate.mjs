#!/usr/bin/env node
// work_gate.mjs: refuses an agent brief that orders wide test runs, skips its system's wiki page or builds without a spec, and stops agents
// and sessions whose context grows too long (owner 2026-12-09, 2026-12-20). Node >= 18, no dependencies.
// The rule is CONTRIBUTING "Look first, then one review, then one wide test run"; the same limits hold for the commands
// themselves in `bevyrrowind/tools/cargo_turn.sh` ("Wide test gate").
//
//   node tools/work_gate.mjs brief          Claude Code PreToolUse hook on Agent and SendMessage (stdin JSON)
//   node tools/work_gate.mjs check <file>   what the gate says about a brief in a text file
//   node tools/work_gate.mjs length         Claude Code PreToolUse and PostToolUse hook on every tool (stdin JSON)
//   node tools/work_gate.mjs tokens <file>  the context size an agent's transcript (.jsonl) ends at
//
// Length: the context size is the last usage in the caller's own transcript. A subagent is told from 200k tokens to finish
// and commit (again every 20k); from 260k every call is refused except git to commit, writing in `.sessions/`, and
// reporting. A main session (the owner's, or a headless run) gets the same from 300k, refused from 350k (owner
// 2026-12-26; tools/loop/context_cost.py: starting again costs more than carrying on until about there).
// CONTRIBUTING "How to run a piece of work". Limits:
// SCRIB_AGENT_WARN_K, SCRIB_AGENT_STOP_K, SCRIB_MAIN_WARN_K, SCRIB_MAIN_STOP_K.
//
// Briefs:
// It reads the test commands written in the brief (`test -p <crate> ... [test name]`). Refused: the whole workspace, more
// than 3 different crates over the whole brief, or a slow crate without a test name. A command in a sentence that forbids
// it ("do NOT run ...") does not count. Wide runs asked for in prose only are not seen here: cargo_turn.sh refuses those
// when the agent runs them.
// Way through for a real exception (CI is down, saves): a line `WORK-GATE: <reason>`; logged in `.sessions/work-gate.log`.
// Wiki: a new agent (not a scout, researcher or fork) whose brief names crates must name the wiki page of one of their
// systems (`docs/SYSTEMS.md` rows), since a subagent reads only what its brief names. Crates in a sentence that rules them
// out ("not ours: ...") do not count. Way through: a line `WIKI: none <reason>`, logged.
// Design: a new agent (same exceptions, and no reviewer or planner) whose brief builds a feature must name the feature's
// spec (`docs/specs/<name>.md`): research, options, spec, then code (owner 2026-12-25). `tools/design-census.mjs` checks
// the spec itself. Way through: a line `DESIGN-GATE: <reason>`, logged. Only seen when the brief says so in plain words
// ("build a new system", "add the switch"); the census in CI catches the rest.
// Installed in `.claude/settings.json` (tracked): `brief` on PreToolUse, matcher "Agent|SendMessage"; `length` on
// PreToolUse and PostToolUse, matcher "*".
import { appendFileSync, closeSync, existsSync, fstatSync, mkdirSync, openSync, readFileSync, readSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const dir = process.env.SCRIB_WORK_GATE_DIR ?? join(root, '.sessions');
const MAX_CRATES = Number(process.env.SCRIB_TEST_MAX_CRATES ?? 3);
const SLOW = (process.env.SCRIB_SLOW_TEST_CRATES ?? 'mw_exterior_bevy mw_walkers_bevy').split(/\s+/).filter(Boolean);
const MIN_REASON = 15; // characters: "ok" is not a reason
const TAKES_VALUE = /^(--(test|bin|example|bench|features|jobs|profile|target|target-dir|manifest-path|color|message-format|exclude|test-threads|skip|format)|-[FjZ])$/;

function log(line) {
  mkdirSync(dir, { recursive: true });
  appendFileSync(join(dir, 'work-gate.log'), `${new Date().toISOString()}\t${line.replace(/\s+/g, ' ')}\n`);
}

/** The reason this brief is too wide, or ''. */
export function tooWide(text) {
  const crates = new Set();
  for (const m of text.matchAll(/\btest((?:[ \t]+(?:-[-\w]*|[\w:<>.*=/-]+))+)/g)) {
    const words = m[1].trim().split(/\s+/);
    if (!/^(-p|--package|--workspace|--all$)/.test(words[0])) continue; // prose: "test the level"
    const before = text.slice(0, m.index).split(/[.;\n](?=\s|$)/).pop();
    if (/\b(not|never|no|don't|without)\b/i.test(before)) continue;
    // Inside backticks everything belongs to the command; in plain text the words after the options are prose.
    const inCode = (text.slice(0, m.index).match(/`/g) ?? []).length % 2 === 1;
    const here = [];
    let named = false;
    for (let i = 0; i < words.length; i++) {
      const w = words[i];
      if (w === '--workspace' || w === '--all') return 'it orders tests of the whole workspace';
      if (w === '-p' || w === '--package') here.push(words[++i] ?? '');
      else if (w.startsWith('--package=')) here.push(w.slice(10));
      else if (TAKES_VALUE.test(w)) i++;
      else if (w.startsWith('-')) continue;
      else if (inCode) named = true;
      else break;
    }
    if (named || words.includes('--no-run')) continue;
    const slow = here.find((c) => SLOW.includes(c));
    if (slow) return `it orders all tests of ${slow}, which take minutes: name the tests (\`test -p ${slow} <name>\`)`;
    here.filter((c) => c && !c.startsWith('<')).forEach((c) => crates.add(c));
  }
  return crates.size > MAX_CRATES ? `it orders whole test runs of ${crates.size} crates (${[...crates].join(', ')}), at most ${MAX_CRATES}` : '';
}

const NEGATED = /\b(not|never|no|don't|do not|without|outside|except)\b/i;
/** A crate name without its `_bevy` / `_gpu` / `_fx` tail: `sf_water_fx_bevy` -> `sf_water`. */
const stem = (c) => c.toLowerCase().replace(/\*$/, '').replace(/(_(bevy|gpu|fx))+$/, '');

/** Wiki pages per crate stem, read from the rows of `docs/SYSTEMS.md` (systems without a page are left out). */
export function wikiMap(systems) {
  const map = new Map();
  for (const row of systems.split('\n')) {
    if (!row.startsWith('| ')) continue;
    const cells = row.split('|');
    const pages = [...(cells[2] ?? '').matchAll(/wiki\/[\w/-]+\/([\w-]+)\.md/g)].map((m) => m[1]);
    if (!pages.length) continue;
    for (const m of (cells[5] ?? '').matchAll(/\b((?:sf|mw)_\w+)/g)) {
      const s = stem(m[1]);
      map.set(s, new Set([...(map.get(s) ?? []), ...pages]));
    }
  }
  return map;
}

/** The wiki pages this brief should name, or [] when it names one of them or no crate of a mapped system. */
export function missingWiki(text, map) {
  const want = new Set();
  for (const m of text.matchAll(/\b((?:sf|mw)_\w+\*?)/g)) {
    const before = text.slice(0, m.index).split(/[.;\n](?=\s|$)/).pop();
    if (NEGATED.test(before)) continue;
    for (const p of map.get(stem(m[1])) ?? []) want.add(p);
  }
  if (!want.size || [...want].some((p) => text.includes(`${p}.md`))) return [];
  return [...want];
}

const BUILDS = /\b(?:build|implement|add|create|introduce|develop|write|make|port)(?:s|ing)?\b(?:[ \t\n]+(?!(?:to|in|into|for|from|with|of|on|that|so)\b)[\w`'"*:/-]+){0,6}?[ \t\n]+[`"]?(?:feature|system|mechanic|crate|plugin|screen|switch|effect|(?:render |shader )?pass|test level|test scene|level|scene)s?\b/gi;

/** The words with which this brief orders a feature without naming a spec, or ''. */
export function missingSpec(text) {
  if (/\bspecs\/[\w./-]+\.md\b/.test(text)) return '';
  if (/\bnew FeatureSwitch\b/.test(text)) return 'new FeatureSwitch';
  for (const m of text.matchAll(BUILDS)) {
    const before = text.slice(0, m.index).split(/[.;\n](?=\s|$)/).pop();
    if (NEGATED.test(before) || /\btests?\b(?! (?:level|scene))/i.test(m[0])) continue;
    return m[0].replace(/\s+/g, ' ');
  }
  return '';
}

/** Agent types that build nothing. */
const NO_SPEC = /^(lean-routing:)?reviewer$|^Plan$/;

/** Agent types that start without a brief to build from: lookups, web research, forks of the caller. */
const NO_WIKI = /^(lean-routing:)?(scout|researcher)$|^(fork|web-fetch|claude-code-guide|statusline-setup|Explore)$/;

const ANSWER = 'An agent runs the tests of what it changes, by name; dependents and whole suites run on CI after the push. '
  + 'Rule: CONTRIBUTING.md "Look first, then one review, then one wide test run". Narrow the brief; do not reword it to get past this check. '
  + 'For a real exception (CI is down, saves) put a line "WORK-GATE: <reason>" in it; it is logged for the owner.';

function brief() {
  const call = JSON.parse(readFileSync(0, 'utf8'));
  const input = call.tool_input ?? {};
  const text = call.tool_name === 'Agent' ? input.prompt : call.tool_name === 'SendMessage' ? input.message : '';
  if (typeof text !== 'string' || !text) return;
  const what = input.description ?? input.summary ?? '';
  if (call.tool_name === 'Agent' && !NO_WIKI.test(input.subagent_type ?? '')) {
    const systems = join(root, 'docs', 'SYSTEMS.md');
    const pages = existsSync(systems) ? missingWiki(text, wikiMap(readFileSync(systems, 'utf8'))) : [];
    const none = /^[ \t]*WIKI:[ \t]*none\b[ \t]*(\S.*)?$/mi.exec(text)?.[1]?.trim() ?? '';
    if (pages.length && none.length >= MIN_REASON) log(`wiki-none\t${what}\t${none}`);
    else if (pages.length) {
      log(`refused\t${what}\tno wiki page (${pages.join(', ')})`);
      console.log(JSON.stringify({
        hookSpecificOutput: {
          hookEventName: 'PreToolUse', permissionDecision: 'deny',
          permissionDecisionReason: `Brief refused: it names crates whose wiki page it does not name. Add the one that fits: `
            + `${pages.map((p) => `docs/wiki/engine/${p}.md`).join(', ')} (with the section to read), since a subagent reads only what `
            + 'its brief names. Rule: CONTRIBUTING.md "Find your way". If no page applies, a line "WIKI: none <reason>"; it is logged.',
        },
      }));
      return;
    }
  }
  if (call.tool_name === 'Agent' && !NO_WIKI.test(input.subagent_type ?? '') && !NO_SPEC.test(input.subagent_type ?? '')) {
    const order = missingSpec(text);
    const reason = /^[ \t]*DESIGN-GATE:[ \t]*(\S.*)$/m.exec(text)?.[1].trim() ?? '';
    if (order && reason.length >= MIN_REASON) log(`design-exception\t${what}\t${order}\t${reason}`);
    else if (order) {
      log(`refused\t${what}\tno spec (${order})`);
      console.log(JSON.stringify({
        hookSpecificOutput: {
          hookEventName: 'PreToolUse', permissionDecision: 'deny',
          permissionDecisionReason: `Brief refused: it builds a feature ("${order}") and names no spec. Research, options for the owner, `
            + 'spec, then code: name `docs/specs/<feature>.md` of the part, with "Industry comparison", "Reuse check" and "Owner" '
            + '(`node tools/design-census.mjs --spec <path>` says what it lacks). Rule: CONTRIBUTING.md "First: the rules that get broken". '
            + 'For a repair, moved code, a test or a tool put a line "DESIGN-GATE: <reason>" in it; it is logged for the owner.',
        },
      }));
      return;
    }
  }
  const why = tooWide(text);
  if (!why) return;
  const reason = /^[ \t]*WORK-GATE:[ \t]*(\S.*)$/m.exec(text)?.[1].trim() ?? '';
  if (reason.length >= MIN_REASON) {
    log(`exception\t${what}\t${why}\t${reason}`);
    return;
  }
  log(`refused\t${what}\t${why}`);
  console.log(JSON.stringify({
    hookSpecificOutput: { hookEventName: 'PreToolUse', permissionDecision: 'deny', permissionDecisionReason: `Brief refused: ${why}. ${ANSWER}` },
  }));
}

const LIMITS = {
  agent: { warn: Number(process.env.SCRIB_AGENT_WARN_K ?? 200) * 1000, stop: Number(process.env.SCRIB_AGENT_STOP_K ?? 260) * 1000 },
  main: { warn: Number(process.env.SCRIB_MAIN_WARN_K ?? 300) * 1000, stop: Number(process.env.SCRIB_MAIN_STOP_K ?? 350) * 1000 },
};
const STEP = 20_000;

/** The context size (tokens) of the last request in a transcript, read from its end; 0 when there is none. */
export function contextTokens(path) {
  const fd = openSync(path, 'r');
  try {
    const size = fstatSync(fd).size;
    for (let want = 256 * 1024; ; want *= 8) {
      const n = Math.min(want, size);
      const buf = Buffer.alloc(n);
      readSync(fd, buf, 0, n, size - n);
      for (const line of buf.toString('utf8').split('\n').reverse()) {
        if (!line.includes('"usage"')) continue;
        try {
          const u = JSON.parse(line).message?.usage;
          if (u) return (u.input_tokens ?? 0) + (u.cache_read_input_tokens ?? 0) + (u.cache_creation_input_tokens ?? 0);
        } catch { /* a line cut at the start of the buffer, or still being written */ }
      }
      if (n === size) return 0;
    }
  } finally {
    closeSync(fd);
  }
}

/** Calls an agent past the limit still needs: commit, write its handoff, report. */
export function finishes(tool, input) {
  if (/^(SubagentHandback|SendMessage|ToolSearch|TaskStop|AskUserQuestion)$/.test(tool)) return true;
  if (/^(Write|Edit|Read)$/.test(tool)) return /[\\/]\.sessions[\\/]/.test(input.file_path ?? '');
  if (tool !== 'Bash' && tool !== 'PowerShell') return false;
  const c = input.command ?? '';
  return /^\s*(cd\s+[^;&]+(;|&&)\s*)?(rtk\s+)?git\s+(add|commit|status|diff|log)\b/.test(c) && !/cargo/.test(c.split(/commit\b/)[0]);
}

function length() {
  const call = JSON.parse(readFileSync(0, 'utf8'));
  if (!call.transcript_path) return;
  const main = !call.agent_id;
  const own = `agent-${call.agent_id}.jsonl`;
  const path = main || call.transcript_path.endsWith(own) ? call.transcript_path
    : join(call.transcript_path.replace(/\.jsonl$/, ''), 'subagents', own);
  if (!existsSync(path)) return;
  const id = main ? `main-${call.session_id ?? path.replace(/^.*[\\/]|\.jsonl$/g, '')}` : call.agent_id;
  const { warn: WARN, stop: STOP } = main ? LIMITS.main : LIMITS.agent;
  const tokens = contextTokens(path);
  const k = Math.round(tokens / 1000);
  const next = main ? 'Write the handoff in your .sessions/ file and tell the owner to open a fresh session.' : 'A fresh agent continues.';
  if (call.hook_event_name === 'PreToolUse') {
    if (tokens < STOP || finishes(call.tool_name, call.tool_input ?? {})) return;
    log(`stopped\t${main ? 'main' : call.agent_type ?? ''}\t${id}\t${k}k\t${call.tool_name}`);
    console.log(JSON.stringify({
      hookSpecificOutput: {
        hookEventName: 'PreToolUse', permissionDecision: 'deny',
        permissionDecisionReason: `Your context is ${k}k tokens, past the ${STOP / 1000}k limit: only committing (git add / commit / status / diff / log), `
          + 'writing in .sessions/ and reporting still work. Commit what compiles, only your paths; say in your report what is uncommitted, '
          + `whether it compiles and what is left. ${next} Rule: CONTRIBUTING.md "How to run a piece of work".`,
      },
    }));
    return;
  }
  if (tokens < WARN) return;
  const step = Math.floor((tokens - WARN) / STEP);
  const mark = join(dir, 'work-gate', `${id}.step`);
  if (existsSync(mark) && Number(readFileSync(mark, 'utf8')) >= step) return;
  mkdirSync(dirname(mark), { recursive: true });
  writeFileSync(mark, String(step));
  console.log(JSON.stringify({
    hookSpecificOutput: {
      hookEventName: 'PostToolUse',
      additionalContext: `Your context is ${k}k tokens. Finish the piece you are on, get it compiling, commit it and report what is left; start `
        + `nothing new. At ${STOP / 1000}k every call except committing and reporting is refused.${main ? ` ${next}` : ''}`,
    },
  }));
}

const [cmd, file] = process.argv.slice(2);
if (cmd === 'brief' || cmd === 'length') {
  try {
    (cmd === 'brief' ? brief : length)();
  } catch (e) {
    // A broken gate never blocks work, but says so.
    console.log(JSON.stringify({ systemMessage: `work_gate.mjs failed and let the call through: ${e.message}` }));
  }
} else if (cmd === 'check' && file) {
  console.log(tooWide(readFileSync(file, 'utf8')) || 'ok');
} else if (cmd === 'tokens' && file) {
  console.log(contextTokens(file));
} else if (process.argv[1] === fileURLToPath(import.meta.url)) {
  console.error('usage: node tools/work_gate.mjs brief | length | check <file> | tokens <file>');
  process.exit(2);
}
