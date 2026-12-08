#!/usr/bin/env node
// work_gate.mjs: refuses an agent brief that orders wide test runs, and stops agents whose context grows too long
// (owner 2026-12-09). Node >= 18, no dependencies.
// The rule is CONTRIBUTING "Look first, then one review, then one wide test run"; the same limits hold for the commands
// themselves in `bevyrrowind/tools/cargo_turn.sh` ("Wide test gate").
//
//   node tools/work_gate.mjs brief          Claude Code PreToolUse hook on Agent and SendMessage (stdin JSON)
//   node tools/work_gate.mjs check <file>   what the gate says about a brief in a text file
//   node tools/work_gate.mjs length         Claude Code PreToolUse and PostToolUse hook on every tool (stdin JSON)
//   node tools/work_gate.mjs tokens <file>  the context size an agent's transcript (.jsonl) ends at
//
// Length: only inside a subagent. Its context size is the last usage in its own transcript. From 200k tokens it is told to
// finish and commit (again every 20k); from 260k every call is refused except git to commit, writing in `.sessions/`,
// and reporting. CONTRIBUTING "How to run a piece of work". Limits: SCRIB_AGENT_WARN_K, SCRIB_AGENT_STOP_K.
//
// Briefs:
// It reads the test commands written in the brief (`test -p <crate> ... [test name]`). Refused: the whole workspace, more
// than 3 different crates over the whole brief, or a slow crate without a test name. A command in a sentence that forbids
// it ("do NOT run ...") does not count. Wide runs asked for in prose only are not seen here: cargo_turn.sh refuses those
// when the agent runs them.
// Way through for a real exception (CI is down, saves): a line `WORK-GATE: <reason>`; logged in `.sessions/work-gate.log`.
// Installed in `.claude/settings.local.json` (untracked): `brief` on PreToolUse, matcher "Agent|SendMessage"; `length` on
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

const ANSWER = 'An agent runs the tests of what it changes, by name; dependents and whole suites run on CI after the push. '
  + 'Rule: CONTRIBUTING.md "Look first, then one review, then one wide test run". Narrow the brief; do not reword it to get past this check. '
  + 'For a real exception (CI is down, saves) put a line "WORK-GATE: <reason>" in it; it is logged for the owner.';

function brief() {
  const call = JSON.parse(readFileSync(0, 'utf8'));
  const input = call.tool_input ?? {};
  const text = call.tool_name === 'Agent' ? input.prompt : call.tool_name === 'SendMessage' ? input.message : '';
  if (typeof text !== 'string' || !text) return;
  const why = tooWide(text);
  if (!why) return;
  const what = input.description ?? input.summary ?? '';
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

const WARN = Number(process.env.SCRIB_AGENT_WARN_K ?? 200) * 1000;
const STOP = Number(process.env.SCRIB_AGENT_STOP_K ?? 260) * 1000;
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
  if (/^(SubagentHandback|SendMessage|ToolSearch|TaskStop)$/.test(tool)) return true;
  if (/^(Write|Edit|Read)$/.test(tool)) return /[\\/]\.sessions[\\/]/.test(input.file_path ?? '');
  if (tool !== 'Bash' && tool !== 'PowerShell') return false;
  const c = input.command ?? '';
  return /^\s*(cd\s+[^;&]+(;|&&)\s*)?(rtk\s+)?git\s+(add|commit|status|diff|log)\b/.test(c) && !/cargo/.test(c.split(/commit\b/)[0]);
}

function length() {
  const call = JSON.parse(readFileSync(0, 'utf8'));
  if (!call.agent_id || !call.transcript_path) return; // the owner's session
  const own = `agent-${call.agent_id}.jsonl`;
  const path = call.transcript_path.endsWith(own) ? call.transcript_path
    : join(call.transcript_path.replace(/\.jsonl$/, ''), 'subagents', own);
  if (!existsSync(path)) return;
  const tokens = contextTokens(path);
  const k = Math.round(tokens / 1000);
  if (call.hook_event_name === 'PreToolUse') {
    if (tokens < STOP || finishes(call.tool_name, call.tool_input ?? {})) return;
    log(`stopped\t${call.agent_type ?? ''}\t${call.agent_id}\t${k}k\t${call.tool_name}`);
    console.log(JSON.stringify({
      hookSpecificOutput: {
        hookEventName: 'PreToolUse', permissionDecision: 'deny',
        permissionDecisionReason: `Your context is ${k}k tokens, past the ${STOP / 1000}k limit: only committing (git add / commit / status / diff / log), `
          + 'writing in .sessions/ and reporting still work. Commit what compiles, only your paths; say in your report what is uncommitted, '
          + 'whether it compiles and what is left. A fresh agent continues. Rule: CONTRIBUTING.md "How to run a piece of work".',
      },
    }));
    return;
  }
  if (tokens < WARN) return;
  const step = Math.floor((tokens - WARN) / STEP);
  const mark = join(dir, 'work-gate', `${call.agent_id}.step`);
  if (existsSync(mark) && Number(readFileSync(mark, 'utf8')) >= step) return;
  mkdirSync(dirname(mark), { recursive: true });
  writeFileSync(mark, String(step));
  console.log(JSON.stringify({
    hookSpecificOutput: {
      hookEventName: 'PostToolUse',
      additionalContext: `Your context is ${k}k tokens. Finish the piece you are on, get it compiling, commit it and report what is left; start `
        + `nothing new. At ${STOP / 1000}k every call except committing and reporting is refused.`,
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
