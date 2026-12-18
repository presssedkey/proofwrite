#!/usr/bin/env node
/**
 * Local prompt benchmark for Proofwrite's AI Alternatives and Proof passes.
 *
 * Uses the editor's real block parser, context builders, prompt builders, response
 * parsers, and trim cut selector so prompt iterations can be measured objectively
 * against English and Spanish drafts.
 *
 * Usage:
 *   npm run bench:prompts                                              # offline dry-run
 *   npm run bench:prompts -- --live --provider openrouter --model openai/gpt-6-luna
 *   npm run bench:prompts -- --live --provider openai --model gpt-6-luna --doc en-essay
 *   npm run bench:prompts -- --live --provider anthropic --model claude-sonnet-5-5 --out /tmp/run.json
 *   npm run bench:prompts -- --compare /tmp/base.json /tmp/candidate.json
 */

import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { pathToFileURL } from 'node:url';
import { BENCHMARK_CORPUS } from './benchmark-corpus.mjs';
import { toModelFamily } from './update-recommended-models.mjs';
import { htmlToBlocks } from '../src/doc/format.js';
import { textOf } from '../src/doc/blocks.js';
import { countWords } from '../src/doc/text.js';
import { offered, offeredHeadings, alternativesContext, makeProposal, counts, wordsIn } from '../src/doc/proposal.js';
import { chooseCuts, percentChange } from '../src/doc/trim.js';
import { alternativesRequest, proofRequest, TRIM_LEVELS } from '../src/ai/prompts.js';
import { acceptSuggestions, parseProofResponse } from '../src/ai/parse.js';

const PROVIDER_CONFIG = {
  openrouter: { wire: 'openai', url: 'https://openrouter.ai/api/v1/chat/completions', env: ['OPENROUTER_API_KEY'] },
  openai: { wire: 'openai', url: 'https://api.openai.com/v1/chat/completions', env: ['OPENAI_API_KEY'] },
  anthropic: { wire: 'anthropic', url: 'https://api.anthropic.com/v1/messages', env: ['ANTHROPIC_API_KEY'] },
  gemini: { wire: 'openai', url: 'https://generativelanguage.googleapis.com/v1beta/openai/chat/completions', env: ['GEMINI_API_KEY', 'GOOGLE_API_KEY'] },
  grok: { wire: 'openai', url: 'https://api.x.ai/v1/chat/completions', env: ['XAI_API_KEY', 'GROK_API_KEY'] },
};

const SLOP_PATTERNS = [
  /\bdelve(?:s|d|ing)?\b/i,
  /\btapestry\b/i,
  /\btestament to\b/i,
  /\bmoreover\b/i,
  /\bfurthermore\b/i,
  /\bin today's (?:fast-paced|modern|digital) world\b/i,
  /\bleverage(?:s|d|ing)?\b/i,
  /\bsynerg(?:y|ies)\b/i,
  /\bin conclusion\b/i,
  /\ben el mundo actual\b/i,
  /\bcabe destacar\b/i,
  /\ben última instancia\b/i,
  /\bsin lugar a dudas\b/i,
  /\ben conclusión\b/i,
];

const ES_MARKERS = /\b(?:el|la|los|las|de|del|que|en|una|un|para|con|por|como|más|pero|sin|sobre|esta|este|son|es|al|frase|palabra|oración|redundante|muletilla|ortografía|puntuación|repetida|tono)\b/gi;
const EN_MARKERS = /\b(?:the|and|of|to|in|that|is|for|with|on|this|from|are|be|as|word|sentence|filler|hedge|spelling|typo|punctuation|repeated|tone|weak|long)\b/gi;

/** Lightweight EN/ES language heuristic; returns 'en' | 'es' | 'unknown'. */
export function detectLanguage(text) {
  const s = String(text || '');
  if (!s.trim()) return 'unknown';
  const esHits = (s.match(ES_MARKERS) ?? []).length + (/[áéíóúñ¿¡]/i.test(s) ? 2 : 0);
  const enHits = (s.match(EN_MARKERS) ?? []).length;
  if (esHits === 0 && enHits === 0) return 'unknown';
  if (esHits === enHits) return 'unknown';
  return esHits > enHits ? 'es' : 'en';
}

export function countSlopHits(texts) {
  let hits = 0;
  for (const text of texts) {
    for (const pattern of SLOP_PATTERNS) {
      if (pattern.test(text)) hits += 1;
    }
  }
  return hits;
}

/**
 * Locates `find` inside the visible or raw text of `blocks`, returning `{ block, start, end }`
 * in raw block coordinates so `alternativesContext` runs the exact editor path.
 */
function locateInBlocks(blocks, find) {
  for (let i = 0; i < blocks.length; i++) {
    const raw = textOf(blocks[i]);
    const idx = raw.indexOf(find);
    if (idx >= 0) return { block: i, start: idx, end: idx + find.length };
  }
  // Fallback: match against ghost-stripped visible text and map back to raw offsets.
  const paragraphs = offered(blocks, { headings: true });
  for (const p of paragraphs) {
    const idx = p.text.indexOf(find);
    if (idx >= 0) {
      return {
        block: p.block,
        start: p.map[idx],
        end: p.map[idx + find.length - 1] + 1,
      };
    }
  }
  throw new Error(`Could not locate "${find}" in corpus document`);
}

/** Builds every executable benchmark case from `corpus` using Proofwrite's real helpers. */
export function buildBenchmarkCases(corpus = BENCHMARK_CORPUS) {
  const cases = [];
  for (const doc of corpus) {
    const blocks = htmlToBlocks(doc.html);
    for (const alt of doc.alternatives ?? []) {
      const where = locateInBlocks(blocks, alt.find);
      const prepared = alternativesContext(blocks, where);
      const existing = alt.existing ?? [prepared.paragraph.slice(prepared.start, prepared.end)];
      const request = alternativesRequest({
        scope: alt.scope,
        ...prepared,
        existing,
        cue: alt.cue,
      });
      cases.push({
        id: `${doc.id}:alt:${alt.scope}`,
        docId: doc.id,
        lang: doc.lang,
        genre: doc.genre,
        family: 'alternatives',
        task: alt.scope,
        target: prepared.paragraph.slice(prepared.start, prepared.end),
        existing,
        hasContext: Boolean(prepared.context),
        request,
        expect: doc.expect ?? {},
      });
    }
    for (const kind of doc.proof ?? []) {
      const paragraphs = offered(blocks, { headings: kind === 'typos' });
      const headings = kind === 'typos' ? [] : offeredHeadings(blocks, paragraphs);
      const offer = paragraphs.map(({ n, text }) => ({ n, text }));
      const request = proofRequest(kind, offer, { headings });
      cases.push({
        id: `${doc.id}:proof:${kind}`,
        docId: doc.id,
        lang: doc.lang,
        genre: doc.genre,
        family: 'proof',
        task: kind,
        blocks,
        paragraphs,
        headings,
        request,
        expect: doc.expect ?? {},
      });
    }
  }
  return cases;
}

/** Scores a raw model response for an alternatives case using Proofwrite's real parser. */
export function scoreAlternatives(spec, rawText) {
  const lines = String(rawText || '').split(/\r?\n/).filter((l) => l.trim() !== '');
  const accepted = acceptSuggestions(lines, spec.existing, spec.request.count, spec.task, { target: spec.target });
  const acceptanceRate = spec.request.count > 0 ? accepted.length / spec.request.count : 0;
  const slopHits = countSlopHits(accepted);
  const langChecks = accepted.map((line) => detectLanguage(line)).filter((l) => l !== 'unknown');
  const langMatchRate = langChecks.length
    ? langChecks.filter((l) => l === spec.lang).length / langChecks.length
    : null;
  const targetWords = Math.max(1, countWords(spec.target));
  const avgLengthRatio = accepted.length
    ? accepted.reduce((sum, line) => sum + countWords(line) / targetWords, 0) / accepted.length
    : null;

  return {
    ok: accepted.length > 0,
    requested: spec.request.count,
    acceptedCount: accepted.length,
    acceptanceRate: Number(acceptanceRate.toFixed(3)),
    slopHits,
    langMatchRate: langMatchRate === null ? null : Number(langMatchRate.toFixed(3)),
    avgLengthRatio: avgLengthRatio === null ? null : Number(avgLengthRatio.toFixed(2)),
    samples: accepted,
  };
}

/** Scores a raw model response for a Proof pass using Proofwrite's real parser and trim math. */
export function scoreProof(spec, rawText) {
  let parsed;
  try {
    parsed = parseProofResponse(spec.task, rawText, spec.paragraphs);
  } catch (error) {
    return {
      ok: false,
      parseError: error.message,
      acceptedCount: 0,
      rejectedCount: 0,
    };
  }

  const totalReturned = parsed.items.length + parsed.rejected;
  const validRate = totalReturned > 0 ? parsed.items.length / totalReturned : 1;

  if (spec.task === 'trim') {
    const coverage = parsed.sentences > 0 ? parsed.items.length / parsed.sentences : 0;
    const levels = {};
    const totalWords = wordsIn(spec.blocks);
    for (const level of TRIM_LEVELS) {
      const lighter = TRIM_LEVELS.filter((o) => o.percent < level.percent).map((o) => o.percent);
      const chosen = chooseCuts(spec.paragraphs, parsed.items, { percent: level.percent, after: lighter, of: totalWords });
      if (chosen.length === 0) {
        levels[level.id] = 0;
      } else {
        const proposal = makeProposal(spec.paragraphs, chosen);
        const { before, after } = counts(spec.blocks, proposal);
        levels[level.id] = Math.abs(percentChange(before, after));
      }
    }
    return {
      ok: parsed.items.length > 0,
      sentences: parsed.sentences,
      acceptedCount: parsed.items.length,
      rejectedCount: parsed.rejected,
      coverage: Number(coverage.toFixed(3)),
      validRate: Number(validRate.toFixed(3)),
      trimPercents: levels,
    };
  }

  const reasons = parsed.items.map((i) => i.reason).filter(Boolean);
  const langChecks = reasons.map((r) => detectLanguage(r)).filter((l) => l !== 'unknown');
  const langMatchRate = langChecks.length
    ? langChecks.filter((l) => l === spec.lang).length / langChecks.length
    : null;

  const metrics = {
    ok: true,
    acceptedCount: parsed.items.length,
    rejectedCount: parsed.rejected,
    validRate: Number(validRate.toFixed(3)),
    langMatchRate: langMatchRate === null ? null : Number(langMatchRate.toFixed(3)),
  };

  if (spec.task === 'typos' && spec.expect.typos) {
    const { mustFind = [], mustIgnore = [], maxFixes } = spec.expect.typos;
    const foundSnippets = parsed.items.map((item) => {
      const p = spec.paragraphs.find((para) => para.n === item.n);
      return p ? p.text.slice(item.start, item.end) : '';
    });
    const matched = mustFind.filter((needle) => foundSnippets.some((snippet) => snippet.includes(needle)));
    const falseIgnored = mustIgnore.filter((term) => foundSnippets.some((snippet) => snippet.includes(term)));
    metrics.typoRecall = mustFind.length ? Number((matched.length / mustFind.length).toFixed(3)) : null;
    metrics.domainFalsePositives = falseIgnored.length;
    if (maxFixes !== undefined) metrics.cleanPass = parsed.items.length <= maxFixes;
  }

  if ((spec.task === 'filler' || spec.task === 'tone') && spec.expect.dialogueQuotes?.length) {
    let dialogueHits = 0;
    for (const item of parsed.items) {
      const p = spec.paragraphs.find((para) => para.n === item.n);
      const quote = p ? p.text.slice(item.start, item.end) : '';
      if (quote && spec.expect.dialogueQuotes.some((dlg) => dlg.includes(quote))) dialogueHits += 1;
    }
    metrics.dialogueFalsePositives = dialogueHits;
  }

  return metrics;
}

export function summarizeResults(entries) {
  const avg = (nums) => (nums.length ? Number((nums.reduce((a, b) => a + b, 0) / nums.length).toFixed(3)) : null);
  const alts = entries.filter((e) => e.family === 'alternatives');
  const trims = entries.filter((e) => e.task === 'trim');
  const typos = entries.filter((e) => e.task === 'typos');
  const marks = entries.filter((e) => e.family === 'proof' && e.task !== 'trim' && e.task !== 'typos');

  return {
    totalCases: entries.length,
    succeeded: entries.filter((e) => e.score.ok).length,
    avgLatencyMs: avg(entries.map((e) => e.latencyMs).filter((n) => typeof n === 'number')),
    alternatives: {
      cases: alts.length,
      avgAcceptanceRate: avg(alts.map((e) => e.score.acceptanceRate).filter((n) => typeof n === 'number')),
      totalSlopHits: alts.reduce((s, e) => s + (e.score.slopHits ?? 0), 0),
      avgLangMatchRate: avg(alts.map((e) => e.score.langMatchRate).filter((n) => typeof n === 'number')),
    },
    trim: {
      cases: trims.length,
      avgCoverage: avg(trims.map((e) => e.score.coverage).filter((n) => typeof n === 'number')),
      totalRejected: trims.reduce((s, e) => s + (e.score.rejectedCount ?? 0), 0),
    },
    typos: {
      cases: typos.length,
      avgRecall: avg(typos.map((e) => e.score.typoRecall).filter((n) => typeof n === 'number')),
      domainFalsePositives: typos.reduce((s, e) => s + (e.score.domainFalsePositives ?? 0), 0),
      avgLangMatchRate: avg(typos.map((e) => e.score.langMatchRate).filter((n) => typeof n === 'number')),
    },
    marks: {
      cases: marks.length,
      avgValidRate: avg(marks.map((e) => e.score.validRate).filter((n) => typeof n === 'number')),
      dialogueFalsePositives: marks.reduce((s, e) => s + (e.score.dialogueFalsePositives ?? 0), 0),
      avgLangMatchRate: avg(marks.map((e) => e.score.langMatchRate).filter((n) => typeof n === 'number')),
    },
  };
}

export function formatDryRunTable(cases) {
  const estTokens = (req) => Math.ceil(req.messages.reduce((s, m) => s + m.content.length, 0) / 4);
  const header = '| Case | Lang | Effort | ~In tok | Max tok | Context |';
  const sep = '|---|---|---|---:|---:|---|';
  const rows = cases.map((c) => {
    const ctx = c.family === 'alternatives'
      ? (c.hasContext ? 'surrounding' : 'none')
      : (c.headings.length ? `${c.headings.length} heading(s)` : 'none');
    return `| \`${c.id}\` | ${c.lang} | ${c.request.effort} | ${estTokens(c.request)} | ${c.request.maxTokens} | ${ctx} |`;
  });
  return [header, sep, ...rows].join('\n');
}

export function formatScorecard(summary, meta = {}) {
  const pct = (v) => (v === null || v === undefined ? '—' : `${Math.round(v * 100)}%`);
  const title = meta.model ? `Prompt Benchmark — ${meta.provider}/${meta.model}` : 'Prompt Benchmark Summary';
  return [
    `# ${title}`,
    '',
    `- Cases passed: **${summary.succeeded}/${summary.totalCases}** (avg latency: ${summary.avgLatencyMs ?? '—'} ms)`,
    `- Alternatives (${summary.alternatives.cases}): acceptance **${pct(summary.alternatives.avgAcceptanceRate)}**, lang match **${pct(summary.alternatives.avgLangMatchRate)}**, slop hits **${summary.alternatives.totalSlopHits}**`,
    `- Trim (${summary.trim.cases}): sentence coverage **${pct(summary.trim.avgCoverage)}**, rejected cuts **${summary.trim.totalRejected}**`,
    `- Typos (${summary.typos.cases}): recall **${pct(summary.typos.avgRecall)}**, domain false positives **${summary.typos.domainFalsePositives}**, lang match **${pct(summary.typos.avgLangMatchRate)}**`,
    `- Marks (${summary.marks.cases}): quote validity **${pct(summary.marks.avgValidRate)}**, dialogue false positives **${summary.marks.dialogueFalsePositives}**, lang match **${pct(summary.marks.avgLangMatchRate)}**`,
  ].join('\n');
}

export function compareSummaries(base, cand) {
  const diff = (a, b) => {
    if (a == null || b == null) return '—';
    const d = Number((b - a).toFixed(3));
    return d > 0 ? `+${d}` : String(d);
  };
  const rows = [
    ['Alternatives acceptance', base.alternatives.avgAcceptanceRate, cand.alternatives.avgAcceptanceRate],
    ['Alternatives slop hits', base.alternatives.totalSlopHits, cand.alternatives.totalSlopHits],
    ['Alternatives lang match', base.alternatives.avgLangMatchRate, cand.alternatives.avgLangMatchRate],
    ['Trim coverage', base.trim.avgCoverage, cand.trim.avgCoverage],
    ['Trim rejected cuts', base.trim.totalRejected, cand.trim.totalRejected],
    ['Typos recall', base.typos.avgRecall, cand.typos.avgRecall],
    ['Typos domain FP', base.typos.domainFalsePositives, cand.typos.domainFalsePositives],
    ['Marks valid rate', base.marks.avgValidRate, cand.marks.avgValidRate],
    ['Marks dialogue FP', base.marks.dialogueFalsePositives, cand.marks.dialogueFalsePositives],
    ['Marks lang match', base.marks.avgLangMatchRate, cand.marks.avgLangMatchRate],
  ];
  return [
    '| Metric | Baseline | Candidate | Delta |',
    '|---|---:|---:|---:|',
    ...rows.map(([label, a, b]) => `| ${label} | ${a ?? '—'} | ${b ?? '—'} | ${diff(a, b)} |`),
  ].join('\n');
}

const CLI_PROVIDERS = new Set(['claude-cli', 'codex-cli', 'antigravity-cli', 'gemini-cli', 'grok-cli']);

function buildCliPrompts(request) {
  const systemParts = [];
  const userParts = [];
  for (const msg of request.messages) {
    if (!msg.content) continue;
    if (msg.role === 'system') systemParts.push(msg.content);
    else if (msg.role === 'assistant') userParts.push(`Assistant:\n${msg.content}`);
    else userParts.push(msg.content);
  }
  if (request.schema) {
    systemParts.push(
      `Answer with one JSON object and nothing else: no words before or after it, and no code fence. It must fit this JSON schema: ${JSON.stringify(request.schema)}`,
    );
  }
  return { systemPrompt: systemParts.join('\n\n'), userPrompt: userParts.join('\n\n') };
}

function runSubprocess(bin, args, { stdinText = null, timeoutMs = 120000 } = {}) {
  return new Promise((resolve, reject) => {
    const child = spawn(bin, args, { cwd: os.tmpdir(), stdio: ['pipe', 'pipe', 'pipe'] });
    let stdout = '';
    let stderr = '';
    let settled = false;
    const timer = setTimeout(() => {
      if (settled) return;
      settled = true;
      child.kill('SIGKILL');
      reject(new Error(`${bin} timed out after ${timeoutMs} ms`));
    }, timeoutMs);
    child.stdout.setEncoding('utf8');
    child.stderr.setEncoding('utf8');
    child.stdout.on('data', (chunk) => { stdout += chunk; });
    child.stderr.on('data', (chunk) => { stderr += chunk; });
    child.on('error', (err) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      reject(err);
    });
    child.on('close', (code) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      resolve({ code, stdout, stderr });
    });
    if (stdinText !== null) {
      child.stdin.write(stdinText);
    }
    child.stdin.end();
  });
}

async function callCliModel({ provider, model, request }) {
  const { systemPrompt, userPrompt } = buildCliPrompts(request);
  const combinedPrompt = systemPrompt ? `${systemPrompt}\n\n---\n\n${userPrompt}` : userPrompt;
  const began = performance.now();

  if (provider === 'claude-cli') {
    const effectiveModel = model.trim() || 'sonnet';
    const args = [
      '-p',
      '--output-format', 'stream-json',
      '--verbose',
      '--include-partial-messages',
      '--no-session-persistence',
      '--tools', '',
      '--disable-slash-commands',
      '--strict-mcp-config',
      '--setting-sources', '',
      '--model', effectiveModel,
    ];
    if (request.effort && !effectiveModel.toLowerCase().includes('haiku')) {
      args.push('--effort', request.effort);
    }
    if (systemPrompt) args.push('--system-prompt', systemPrompt);
    const { code, stdout, stderr } = await runSubprocess('claude', args, { stdinText: userPrompt });
    const latencyMs = Math.round(performance.now() - began);
    let deltas = '';
    let fallback = '';
    let errMsg = '';
    for (const line of stdout.split(/\r?\n/)) {
      if (!line.trim()) continue;
      let obj;
      try { obj = JSON.parse(line); } catch { continue; }
      if (obj.type === 'stream_event' && obj.event?.type === 'content_block_delta' && obj.event?.delta?.type === 'text_delta') {
        deltas += obj.event.delta.text || '';
      } else if (obj.type === 'assistant') {
        const txt = (obj.message?.content ?? []).filter((b) => b.type === 'text').map((b) => b.text).join('');
        if (txt) fallback = txt;
      } else if (obj.type === 'result') {
        if (obj.is_error) errMsg = obj.result || 'Claude CLI error';
        else if (obj.result) fallback = obj.result;
      }
    }
    if (errMsg) throw new Error(errMsg);
    const content = deltas || fallback;
    if (code !== 0 && !content) throw new Error(stderr.trim() || `claude exited with ${code}`);
    return { content, latencyMs };
  }

  if (provider === 'codex-cli') {
    let schemaPath = null;
    try {
      const args = [
        'exec', '--json', '--ephemeral', '--skip-git-repo-check',
        '--ignore-user-config', '--ignore-rules', '--sandbox', 'read-only',
        '-C', os.tmpdir(),
      ];
      if (model.trim() && model.trim().toLowerCase() !== 'default') args.push('-m', model.trim());
      if (request.schema) {
        schemaPath = path.join(os.tmpdir(), `proofwrite-bench-schema-${process.pid}-${Math.random().toString(36).slice(2)}.json`);
        await fs.writeFile(schemaPath, JSON.stringify(request.schema), 'utf8');
        args.push('--output-schema', schemaPath);
      }
      args.push('-');
      const { code, stdout, stderr } = await runSubprocess('codex', args, { stdinText: combinedPrompt });
      const latencyMs = Math.round(performance.now() - began);
      let content = '';
      let errMsg = '';
      for (const line of stdout.split(/\r?\n/)) {
        if (!line.trim()) continue;
        let obj;
        try { obj = JSON.parse(line); } catch { continue; }
        if (obj.type === 'item.completed' && obj.item?.type === 'agent_message' && obj.item?.text) {
          content += obj.item.text;
        } else if (obj.type === 'turn.failed' || obj.type === 'error') {
          errMsg = obj.error?.message || obj.message || 'Codex CLI error';
        }
      }
      if (errMsg) throw new Error(errMsg);
      if (code !== 0 && !content) throw new Error(stderr.trim() || `codex exited with ${code}`);
      return { content, latencyMs };
    } finally {
      if (schemaPath) await fs.unlink(schemaPath).catch(() => {});
    }
  }

  if (provider === 'antigravity-cli') {
    let schemaPath = null;
    try {
      const args = ['--output-format', 'stream-json', '--disable-slash-commands'];
      if (model.trim()) args.push('--model', model.trim());
      if (request.schema) {
        schemaPath = path.join(os.tmpdir(), `proofwrite-bench-agy-${process.pid}-${Math.random().toString(36).slice(2)}.json`);
        await fs.writeFile(schemaPath, JSON.stringify(request.schema), 'utf8');
        args.push('--json-schema', schemaPath);
      }
      args.push('--print', combinedPrompt);
      const { code, stdout, stderr } = await runSubprocess('agy', args);
      const latencyMs = Math.round(performance.now() - began);
      let deltas = '';
      let fallback = '';
      let errMsg = '';
      for (const line of stdout.split(/\r?\n/)) {
        if (!line.trim()) continue;
        let obj;
        try { obj = JSON.parse(line); } catch { continue; }
        if (obj.event === 'step_update' && obj.step_update?.step_type === 'agent_response' && obj.step_update?.text_delta) {
          deltas += obj.step_update.text_delta;
        } else if (obj.event === 'result') {
          if (String(obj.result?.status || '').toUpperCase() === 'ERROR') errMsg = obj.result?.error || 'Antigravity CLI error';
          else if (obj.result?.response) fallback = obj.result.response;
        }
      }
      if (errMsg) throw new Error(errMsg);
      const content = deltas || fallback;
      if (code !== 0 && !content) throw new Error(stderr.trim() || `agy exited with ${code}`);
      return { content, latencyMs };
    } finally {
      if (schemaPath) await fs.unlink(schemaPath).catch(() => {});
    }
  }

  if (provider === 'gemini-cli') {
    const args = ['--output-format', 'stream-json'];
    if (model.trim() && model.trim().toLowerCase() !== 'auto') args.push('-m', model.trim());
    args.push('-p', '');
    const { code, stdout, stderr } = await runSubprocess('gemini', args, { stdinText: combinedPrompt });
    const latencyMs = Math.round(performance.now() - began);
    let deltas = '';
    let fallback = '';
    let errMsg = '';
    for (const line of stdout.split(/\r?\n/)) {
      if (!line.trim()) continue;
      let obj;
      try { obj = JSON.parse(line); } catch { continue; }
      if (obj.type === 'message' && obj.role === 'assistant' && obj.content) {
        if (obj.delta) deltas += obj.content;
        else fallback = obj.content;
      } else if (obj.type === 'error') {
        errMsg = obj.message || obj.error?.message || 'Gemini CLI error';
      } else if (obj.type === 'result') {
        if (obj.status === 'error') errMsg = obj.error?.message || obj.error || 'Gemini CLI failed';
        else if (obj.response) fallback = obj.response;
      }
    }
    if (errMsg) throw new Error(errMsg);
    const content = deltas || fallback;
    if (code !== 0 && !content) throw new Error(stderr.trim() || `gemini exited with ${code}`);
    return { content, latencyMs };
  }

  if (provider === 'grok-cli') {
    const args = [
      '--output-format', 'stream-json',
      '--include-partial-messages',
      '--no-memory', '--no-plan', '--no-subagents', '--disable-web-search',
      '--tools', '',
    ];
    if (model.trim() && model.trim().toLowerCase() !== 'default') args.push('-m', model.trim());
    if (request.effort) args.push('--reasoning-effort', request.effort);
    args.push('-p', combinedPrompt);
    const { code, stdout, stderr } = await runSubprocess('grok', args);
    const latencyMs = Math.round(performance.now() - began);
    let deltas = '';
    let fallback = '';
    let errMsg = '';
    for (const line of stdout.split(/\r?\n/)) {
      if (!line.trim()) continue;
      let obj;
      try { obj = JSON.parse(line); } catch { continue; }
      if (obj.type === 'assistant') {
        const txt = (obj.message?.content ?? []).filter((b) => b.type === 'text').map((b) => b.text).join('');
        if (txt) {
          if ('timestamp_ms' in obj) deltas += txt;
          else fallback = txt;
        }
      } else if (obj.type === 'result') {
        if (obj.is_error) errMsg = obj.result || obj.error || 'Grok CLI error';
        else if (obj.result) fallback = obj.result;
      } else if (obj.type === 'error') {
        errMsg = obj.message || obj.error || 'Grok CLI error';
      }
    }
    if (errMsg) throw new Error(errMsg);
    const content = deltas || fallback;
    if (code !== 0 && !content) throw new Error(stderr.trim() || `grok exited with ${code}`);
    return { content, latencyMs };
  }

  throw new Error(`Unsupported CLI provider: ${provider}`);
}

const OPENROUTER_MODELS_URL = 'https://openrouter.ai/api/v1/models';
const CANONICAL_VENDORS = ['openai/', 'anthropic/', 'google/', 'x-ai/', 'deepseek/', 'moonshotai/', 'z-ai/', 'qwen/', 'mistralai/', 'meta-llama/'];

export const GATE_THRESHOLDS = {
  minPassRate: 0.9,
  minAltAcceptance: 0.95,
  maxSlopHits: 0,
  minTrimCoverage: 0.9,
  maxTrimRejected: 2,
  minTyposRecall: 0.9,
  maxTyposDomainFp: 1,
  minMarksValidRate: 0.95,
  maxDialogueFp: 0,
  minMarksLangMatch: 0.85,
};

/** Evaluates a benchmark summary against Proofwrite's quality gates for recommended models. */
export function evaluateGate(summary, thresholds = GATE_THRESHOLDS) {
  const failures = [];
  const passRate = summary.totalCases > 0 ? summary.succeeded / summary.totalCases : 0;
  if (passRate < thresholds.minPassRate) {
    failures.push(`completion ${summary.succeeded}/${summary.totalCases} (${Math.round(passRate * 100)}% < ${Math.round(thresholds.minPassRate * 100)}%)`);
  }
  if (summary.alternatives.cases > 0) {
    if ((summary.alternatives.avgAcceptanceRate ?? 0) < thresholds.minAltAcceptance) {
      failures.push(`alternatives acceptance ${summary.alternatives.avgAcceptanceRate} < ${thresholds.minAltAcceptance}`);
    }
    if (summary.alternatives.totalSlopHits > thresholds.maxSlopHits) {
      failures.push(`alternatives slop hits ${summary.alternatives.totalSlopHits} > ${thresholds.maxSlopHits}`);
    }
  }
  if (summary.trim.cases > 0) {
    if ((summary.trim.avgCoverage ?? 0) < thresholds.minTrimCoverage) {
      failures.push(`trim coverage ${summary.trim.avgCoverage} < ${thresholds.minTrimCoverage}`);
    }
    if (summary.trim.totalRejected > thresholds.maxTrimRejected) {
      failures.push(`trim rejected cuts ${summary.trim.totalRejected} > ${thresholds.maxTrimRejected}`);
    }
  }
  if (summary.typos.cases > 0) {
    if (summary.typos.avgRecall !== null && summary.typos.avgRecall < thresholds.minTyposRecall) {
      failures.push(`typos recall ${summary.typos.avgRecall} < ${thresholds.minTyposRecall}`);
    }
    if (summary.typos.domainFalsePositives > thresholds.maxTyposDomainFp) {
      failures.push(`typos domain FP ${summary.typos.domainFalsePositives} > ${thresholds.maxTyposDomainFp}`);
    }
  }
  if (summary.marks.cases > 0) {
    if ((summary.marks.avgValidRate ?? 0) < thresholds.minMarksValidRate) {
      failures.push(`marks valid rate ${summary.marks.avgValidRate} < ${thresholds.minMarksValidRate}`);
    }
    if (summary.marks.dialogueFalsePositives > thresholds.maxDialogueFp) {
      failures.push(`marks dialogue FP ${summary.marks.dialogueFalsePositives} > ${thresholds.maxDialogueFp}`);
    }
    if (summary.marks.avgLangMatchRate !== null && summary.marks.avgLangMatchRate < thresholds.minMarksLangMatch) {
      failures.push(`marks lang match ${summary.marks.avgLangMatchRate} < ${thresholds.minMarksLangMatch}`);
    }
  }
  return { passed: failures.length === 0, failures };
}

/**
 * Picks the cleanest OpenRouter model ID matching a normalized family slug (e.g.
 * `gpt-6-2-astra` -> `openai/gpt-6.2-astra`), preferring untagged canonical vendor IDs.
 */
export function pickOpenRouterModelId(family, models) {
  const target = toModelFamily(family) ?? String(family || '').trim().toLowerCase();
  if (!target) return null;
  const matches = [];
  for (const entry of models || []) {
    const id = typeof entry === 'string' ? entry : entry?.id;
    if (!id || typeof id !== 'string') continue;
    // Skip tagged routing aliases like `:free`, `:exacto`, `:nitro`, `:floor`, `:beta`.
    if (id.includes(':')) continue;
    if (toModelFamily(id) !== target) continue;
    const afterSlash = id.includes('/') ? id.slice(id.lastIndexOf('/') + 1) : id;
    const normalizedBase = afterSlash.toLowerCase().replace(/[._\s]+/g, '-');
    const exactBase = normalizedBase === target ? 0 : 1;
    const canonicalVendor = CANONICAL_VENDORS.some((v) => id.toLowerCase().startsWith(v)) ? 0 : 1;
    const nonPreview = /-(preview|exp|beta|latest)$/i.test(normalizedBase) ? 1 : 0;
    const nonTier = /-(pro|prime)$/i.test(normalizedBase) ? 1 : 0;
    matches.push({ id, rank: [canonicalVendor, exactBase, nonPreview, nonTier, id.length] });
  }
  if (matches.length === 0) return null;
  matches.sort((a, b) => {
    for (let i = 0; i < a.rank.length; i++) {
      if (a.rank[i] !== b.rank[i]) return a.rank[i] - b.rank[i];
    }
    return a.id.localeCompare(b.id);
  });
  return matches[0].id;
}

/** Fetches the live OpenRouter model catalog once. */
export async function fetchOpenRouterModels({ apiKey = '' } = {}) {
  const headers = { 'User-Agent': 'proofwrite-benchmark/1.0 (+https://proofwrite.app)' };
  const key = apiKey || process.env.OPENROUTER_API_KEY;
  if (key) headers.authorization = `Bearer ${key}`;
  const res = await fetch(OPENROUTER_MODELS_URL, { headers, signal: AbortSignal.timeout(20000) });
  if (!res.ok) throw new Error(`HTTP ${res.status} fetching OpenRouter models`);
  const json = await res.json();
  return Array.isArray(json?.data) ? json.data : [];
}

function rateLimitWaitMs(res, bodyText, attempt) {
  const retryAfter = Number(res.headers.get('retry-after'));
  if (Number.isFinite(retryAfter) && retryAfter > 0) return Math.min(retryAfter * 1000 + 500, 65000);
  let resetRaw = res.headers.get('x-ratelimit-reset');
  if (!resetRaw) {
    try {
      const parsed = JSON.parse(bodyText);
      resetRaw = parsed?.error?.metadata?.headers?.['X-RateLimit-Reset'] ?? parsed?.error?.metadata?.headers?.['x-ratelimit-reset'];
    } catch {
      // ignore non-JSON error bodies
    }
  }
  const resetNum = Number(resetRaw);
  if (Number.isFinite(resetNum) && resetNum > 0) {
    // OpenRouter sends epoch milliseconds; standard headers may send epoch seconds.
    const resetMs = resetNum > 1e12 ? resetNum : resetNum * 1000;
    const delta = resetMs - Date.now();
    if (delta > 0 && delta <= 65000) return delta + 750;
  }
  return Math.min(2000 * 2 ** (attempt - 1), 20000);
}

async function callModel({ provider, model, apiKey, baseUrl, request }) {
  if (CLI_PROVIDERS.has(provider)) {
    return callCliModel({ provider, model, request });
  }
  const cfg = PROVIDER_CONFIG[provider] ?? { wire: 'openai', url: baseUrl, env: [] };
  const url = baseUrl || cfg.url;
  const key = apiKey || cfg.env.map((name) => process.env[name]).find(Boolean);
  if (!url) throw new Error(`Missing endpoint URL for provider "${provider}" (pass --base-url)`);
  if (!key) throw new Error(`Missing API key for provider "${provider}" (set ${cfg.env.join(' or ')} or pass --api-key)`);

  let body;
  let headers;
  if (cfg.wire === 'anthropic') {
    const system = request.messages.filter((m) => m.role === 'system').map((m) => m.content);
    const messages = request.messages.filter((m) => m.role !== 'system');
    const outputConfig = {};
    if (request.effort) outputConfig.effort = request.effort;
    if (request.schema) {
      outputConfig.format = { type: 'json_schema', schema: request.schema };
      system.push(`Answer with one JSON object and nothing else: no words before or after it, and no code fence. It must fit this JSON schema: ${JSON.stringify(request.schema)}`);
    }
    body = {
      model,
      max_tokens: request.maxTokens,
      messages,
      ...(system.length ? { system: system.join('\n\n') } : {}),
      ...(Object.keys(outputConfig).length ? { output_config: outputConfig } : {}),
    };
    headers = {
      'content-type': 'application/json',
      'x-api-key': key,
      'anthropic-version': '2023-06-01',
    };
  } else {
    body = {
      model,
      messages: request.messages,
      max_tokens: request.maxTokens,
      ...(request.effort ? { reasoning_effort: request.effort } : {}),
      ...(request.schema
        ? {
            response_format: {
              type: 'json_schema',
              json_schema: { name: 'answer', strict: true, schema: request.schema },
            },
          }
        : {}),
    };
    headers = {
      'content-type': 'application/json',
      authorization: `Bearer ${key}`,
      ...(provider === 'openrouter' ? { 'HTTP-Referer': 'https://proofwrite.app', 'X-Title': 'Proofwrite Benchmark' } : {}),
    };
  }

  let lastError;
  for (let attempt = 1; attempt <= 4; attempt++) {
    try {
      const began = performance.now();
      const res = await fetch(url, { method: 'POST', headers, body: JSON.stringify(body), signal: AbortSignal.timeout(90000) });
      const text = await res.text();
      const latencyMs = Math.round(performance.now() - began);
      if (!res.ok) {
        // Adapt around providers/models that reject reasoning_effort or max_tokens.
        if (res.status === 400 || res.status === 422) {
          if (body.reasoning_effort && /reasoning_effort/i.test(text)) {
            delete body.reasoning_effort;
            continue;
          }
          if (body.max_tokens && /max_completion_tokens/i.test(text)) {
            body.max_completion_tokens = body.max_tokens;
            delete body.max_tokens;
            continue;
          }
        }
        const err = new Error(`HTTP ${res.status}: ${text.slice(0, 300)}`);
        if (res.status === 429 || res.status >= 500) {
          lastError = err;
          if (attempt < 4) {
            const waitMs = res.status === 429 ? rateLimitWaitMs(res, text, attempt) : 1500 * 2 ** (attempt - 1);
            await new Promise((r) => setTimeout(r, waitMs));
            continue;
          }
        }
        throw err;
      }

      const json = JSON.parse(text);
      const content =
        cfg.wire === 'anthropic'
          ? (json.content ?? []).filter((b) => b.type === 'text').map((b) => b.text).join('')
          : json.choices?.[0]?.message?.content ?? '';
      return { content, latencyMs };
    } catch (err) {
      lastError = err;
      const transient = err?.name === 'TimeoutError' || err?.name === 'AbortError' || /fetch failed|ECONNRESET|ETIMEDOUT/i.test(String(err?.message));
      if (!transient || attempt === 4) break;
      await new Promise((r) => setTimeout(r, 1500 * 2 ** (attempt - 1)));
    }
  }
  throw lastError;
}

/** Runs all `cases` against `provider`/`model` with bounded concurrency and returns `{ summary, gate, results }`. */
export async function runBenchmark({ cases, provider, model, apiKey = '', baseUrl = '', concurrency = 4, quiet = false }) {
  const results = new Array(cases.length);
  let cursor = 0;
  const worker = async () => {
    while (cursor < cases.length) {
      const idx = cursor++;
      const spec = cases[idx];
      try {
        const { content, latencyMs } = await callModel({
          provider,
          model,
          apiKey,
          baseUrl,
          request: spec.request,
        });
        const score = spec.family === 'alternatives' ? scoreAlternatives(spec, content) : scoreProof(spec, content);
        results[idx] = { id: spec.id, docId: spec.docId, lang: spec.lang, family: spec.family, task: spec.task, latencyMs, score, raw: content };
        if (!quiet) process.stderr.write(`[${idx + 1}/${cases.length}] ${spec.id}: ${score.ok ? 'ok' : 'FAIL'} (${latencyMs} ms)\n`);
      } catch (error) {
        results[idx] = { id: spec.id, docId: spec.docId, lang: spec.lang, family: spec.family, task: spec.task, latencyMs: null, score: { ok: false, error: error.message } };
        if (!quiet) process.stderr.write(`[${idx + 1}/${cases.length}] ${spec.id}: ERROR ${error.message}\n`);
      }
    }
  };
  await Promise.all(Array.from({ length: Math.min(concurrency, cases.length) }, worker));

  const summary = summarizeResults(results);
  const gate = evaluateGate(summary);
  return { summary, gate, results };
}

function parseArgs(argv) {
  const flags = {
    live: false,
    gate: false,
    provider: 'openrouter',
    model: '',
    apiKey: '',
    baseUrl: '',
    doc: null,
    task: null,
    limit: Infinity,
    concurrency: 4,
    out: null,
    compare: null,
    json: false,
  };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === '--live') flags.live = true;
    else if (arg === '--dry-run') flags.live = false;
    else if (arg === '--gate') flags.gate = true;
    else if (arg === '--json') flags.json = true;
    else if (arg === '--provider' && argv[i + 1]) flags.provider = argv[++i];
    else if (arg === '--model' && argv[i + 1]) flags.model = argv[++i];
    else if (arg === '--api-key' && argv[i + 1]) flags.apiKey = argv[++i];
    else if (arg === '--base-url' && argv[i + 1]) flags.baseUrl = argv[++i];
    else if (arg === '--doc' && argv[i + 1]) flags.doc = argv[++i];
    else if (arg === '--task' && argv[i + 1]) flags.task = argv[++i];
    else if (arg === '--limit' && argv[i + 1]) flags.limit = Number(argv[++i]);
    else if (arg === '--concurrency' && argv[i + 1]) flags.concurrency = Math.max(1, Number(argv[++i]) || 1);
    else if (arg === '--out' && argv[i + 1]) flags.out = argv[++i];
    else if (arg === '--compare' && argv[i + 1] && argv[i + 2]) flags.compare = [argv[++i], argv[++i]];
  }
  return flags;
}

async function main() {
  const flags = parseArgs(process.argv.slice(2));

  if (flags.compare) {
    const [baseRaw, candRaw] = await Promise.all(flags.compare.map((p) => fs.readFile(p, 'utf8')));
    const base = JSON.parse(baseRaw).summary;
    const cand = JSON.parse(candRaw).summary;
    console.log(compareSummaries(base, cand));
    return;
  }

  let cases = buildBenchmarkCases(BENCHMARK_CORPUS);
  if (flags.doc) cases = cases.filter((c) => c.docId === flags.doc);
  if (flags.task) cases = cases.filter((c) => c.task === flags.task || c.family === flags.task);
  if (Number.isFinite(flags.limit)) cases = cases.slice(0, flags.limit);

  if (!flags.live) {
    if (flags.json) {
      console.log(JSON.stringify({ mode: 'dry-run', count: cases.length, cases: cases.map(({ id, lang, family, task, hasContext, headings, request }) => ({ id, lang, family, task, hasContext: Boolean(hasContext), headings: headings?.length ?? 0, effort: request.effort, maxTokens: request.maxTokens })) }, null, 2));
      return;
    }
    console.log(formatDryRunTable(cases));
    console.log(`\nDry run: ${cases.length} cases across ${BENCHMARK_CORPUS.length} drafts validated. Pass --live --provider <name> --model <id> to run against a model.`);
    return;
  }

  if (!flags.model && !CLI_PROVIDERS.has(flags.provider)) {
    throw new Error('Pass --model <id> with --live (e.g. --provider openrouter --model openai/gpt-6-luna)');
  }

  let resolvedModel = flags.model;
  if (flags.provider === 'openrouter' && resolvedModel && !resolvedModel.includes('/')) {
    const catalog = await fetchOpenRouterModels({ apiKey: flags.apiKey });
    const picked = pickOpenRouterModelId(resolvedModel, catalog);
    if (!picked) {
      throw new Error(`Could not resolve family "${resolvedModel}" in OpenRouter's live model catalog`);
    }
    process.stderr.write(`Resolved OpenRouter family "${resolvedModel}" -> "${picked}"\n`);
    resolvedModel = picked;
  }

  const { summary, gate, results } = await runBenchmark({
    cases,
    provider: flags.provider,
    model: resolvedModel,
    apiKey: flags.apiKey,
    baseUrl: flags.baseUrl,
    concurrency: flags.concurrency,
  });

  const payload = { date: new Date().toISOString(), provider: flags.provider, model: resolvedModel, summary, gate, results };
  if (flags.out) await fs.writeFile(flags.out, `${JSON.stringify(payload, null, 2)}\n`, 'utf8');

  if (flags.json) {
    console.log(JSON.stringify(payload, null, 2));
  } else {
    console.log(`\n${formatScorecard(summary, { provider: flags.provider, model: resolvedModel })}`);
    if (flags.gate) {
      console.log(`\nGate: ${gate.passed ? 'PASS' : `FAIL (${gate.failures.join('; ')})`}`);
    }
  }
  if (flags.gate && !gate.passed) {
    process.exitCode = 2;
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch((err) => {
    console.error(`benchmark-prompts failed: ${err.message}`);
    process.exitCode = 1;
  });
}
