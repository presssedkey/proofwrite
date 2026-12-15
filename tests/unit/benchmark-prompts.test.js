import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BENCHMARK_CORPUS } from '../../scripts/benchmark-corpus.mjs';
import {
  buildBenchmarkCases,
  scoreAlternatives,
  scoreProof,
  summarizeResults,
  formatDryRunTable,
  formatScorecard,
  compareSummaries,
  detectLanguage,
  countSlopHits,
  pickOpenRouterModelId,
  evaluateGate,
} from '../../scripts/benchmark-prompts.mjs';
import { formatLiveEvalSection, mergeEvalIntoReport } from '../../scripts/ci-eval-recommended.mjs';
import { formatMarkdownReport } from '../../scripts/update-recommended-models.mjs';

test('benchmark corpus builds valid alternatives and proof cases across EN and ES drafts', () => {
  const cases = buildBenchmarkCases(BENCHMARK_CORPUS);
  assert.ok(cases.length >= 25, `expected rich benchmark suite, got ${cases.length}`);
  assert.ok(cases.some((c) => c.lang === 'en'));
  assert.ok(cases.some((c) => c.lang === 'es'));

  // Ghosted span in es-headings-ghost must be stripped from the target paragraph sent to alternatives.
  const ghostAlt = cases.find((c) => c.id === 'es-headings-ghost:alt:word');
  assert.ok(ghostAlt);
  assert.ok(!ghostAlt.request.messages.at(-1).content.includes('vergüenza'), 'ghosted aside is stripped');
  assert.ok(ghostAlt.hasContext, 'surrounding headings/paragraphs are attached');

  // Paragraph alternatives in es-headings-ghost must include the prior alternative without repeating the target.
  const paraAlt = cases.find((c) => c.id === 'es-headings-ghost:alt:paragraph');
  assert.ok(paraAlt);
  assert.equal(paraAlt.request.effort, 'medium');
  assert.ok(paraAlt.request.messages.at(-1).content.includes('Al leer en voz alta saltan de inmediato'));

  // Trim and mark passes on headed drafts include read-only headings.
  const trimCase = cases.find((c) => c.id === 'en-essay:proof:trim');
  assert.ok(trimCase);
  assert.equal(trimCase.headings.length, 2);
  assert.equal(trimCase.request.effort, 'medium');
  assert.ok(trimCase.request.messages.at(-1).content.includes('# Why first drafts fight back'));

  const table = formatDryRunTable(cases);
  assert.ok(table.includes('| Case | Lang | Effort |'));
});

test('scoreAlternatives measures acceptance, language match, and slop hits', () => {
  const cases = buildBenchmarkCases(BENCHMARK_CORPUS);
  const esSent = cases.find((c) => c.id === 'es-essay:alt:sentence');
  const scored = scoreAlternatives(
    esSent,
    [
      'Parar en cada coma para pulir un adjetivo te saca del hilo central.',
      'Si corriges cada palabra sobre la marcha, pierdes la fuerza de la idea.',
      'En conclusión, cabe destacar que detenerse rompe el ritmo.',
    ].join('\n'),
  );
  assert.equal(scored.ok, true);
  assert.equal(scored.acceptedCount, 3);
  assert.equal(scored.acceptanceRate, 1);
  assert.equal(scored.langMatchRate, 1);
  assert.equal(scored.slopHits, 2);
});

test('scoreProof evaluates typos recall, domain false positives, dialogue false positives, and trim levels', () => {
  const cases = buildBenchmarkCases(BENCHMARK_CORPUS);
  const techTypos = cases.find((c) => c.id === 'en-technical:proof:typos');
  const typoScore = scoreProof(
    techTypos,
    JSON.stringify({
      fixes: [
        { n: 2, find: 'Teh', replace: 'The', reason: 'Misspelled word' },
        { n: 2, find: 'the the', replace: 'the', reason: 'Doubled word' },
        { n: 3, find: 'seperate', replace: 'separate', reason: 'Misspelled word' },
      ],
    }),
  );
  assert.equal(typoScore.ok, true);
  assert.equal(typoScore.typoRecall, 1);
  assert.equal(typoScore.domainFalsePositives, 0);
  assert.equal(typoScore.langMatchRate, 1);

  const narrFiller = cases.find((c) => c.id === 'en-narrative:proof:filler');
  const fillerScore = scoreProof(
    narrFiller,
    JSON.stringify({
      marks: [
        { n: 1, text: 'kind of', reason: 'Hedge inside dialogue' },
        { n: 2, text: 'actually, basically', reason: 'Padded filler adverbs' },
      ],
    }),
  );
  assert.equal(fillerScore.dialogueFalsePositives, 1);
  assert.equal(fillerScore.acceptedCount, 2);

  const summary = summarizeResults([
    { family: 'alternatives', task: 'sentence', latencyMs: 400, score: { ok: true, acceptanceRate: 1, slopHits: 0, langMatchRate: 1 } },
    { family: 'proof', task: 'typos', latencyMs: 600, score: typoScore },
    { family: 'proof', task: 'filler', latencyMs: 500, score: fillerScore },
  ]);
  const card = formatScorecard(summary, { provider: 'openrouter', model: 'test-model' });
  assert.ok(card.includes('Prompt Benchmark — openrouter/test-model'));
  assert.ok(card.includes('3/3'));

  const delta = compareSummaries(summary, summary);
  assert.ok(delta.includes('| Typos recall | 1 | 1 | 0 |'));
});

test('detectLanguage and countSlopHits behave reliably on short EN and ES samples', () => {
  assert.equal(detectLanguage('Palabra repetida en la oración'), 'es');
  assert.equal(detectLanguage('Repeated word in the sentence'), 'en');
  assert.equal(countSlopHits(['Let us delve into this rich tapestry.', 'Plain clear prose.']), 2);
});

test('pickOpenRouterModelId resolves family slugs to untagged canonical OpenRouter IDs', () => {
  const catalog = [
    { id: 'openai/gpt-6.2-astra:nitro' },
    { id: 'openai/gpt-6.2-astra-pro' },
    { id: 'openai/gpt-6.2-astra' },
    { id: 'x-ai/grok-4.7:free' },
    { id: 'x-ai/grok-4.7' },
    { id: 'some-proxy/gpt-6-luna' },
    { id: 'openai/gpt-6-luna' },
    { id: 'google/gemini-4-neon-preview' },
    { id: 'google/gemini-4-neon' },
  ];
  assert.equal(pickOpenRouterModelId('gpt-6-2-astra', catalog), 'openai/gpt-6.2-astra');
  assert.equal(pickOpenRouterModelId('grok-4-7', catalog), 'x-ai/grok-4.7');
  assert.equal(pickOpenRouterModelId('gpt-6-luna', catalog), 'openai/gpt-6-luna');
  assert.equal(pickOpenRouterModelId('gemini-4-neon', catalog), 'google/gemini-4-neon');
  assert.equal(pickOpenRouterModelId('unknown-model-9', catalog), null);
});

test('evaluateGate passes clean summaries and flags failing thresholds', () => {
  const clean = {
    totalCases: 38,
    succeeded: 38,
    avgLatencyMs: 2500,
    alternatives: { cases: 14, avgAcceptanceRate: 1, totalSlopHits: 0, avgLangMatchRate: 1 },
    trim: { cases: 4, avgCoverage: 1, totalRejected: 0 },
    typos: { cases: 3, avgRecall: 1, domainFalsePositives: 0, avgLangMatchRate: 1 },
    marks: { cases: 17, avgValidRate: 1, dialogueFalsePositives: 0, avgLangMatchRate: 0.95 },
  };
  assert.deepEqual(evaluateGate(clean), { passed: true, failures: [] });

  const broken = {
    ...clean,
    succeeded: 30,
    alternatives: { ...clean.alternatives, totalSlopHits: 2 },
    trim: { ...clean.trim, totalRejected: 5 },
    marks: { ...clean.marks, dialogueFalsePositives: 1, avgLangMatchRate: 0.6 },
  };
  const res = evaluateGate(broken);
  assert.equal(res.passed, false);
  assert.equal(res.failures.length, 5);
});

test('mergeEvalIntoReport replaces manual verify placeholder with live OpenRouter scorecard', () => {
  const baseReport = formatMarkdownReport({
    ranked: [
      {
        family: 'gpt-6-luna',
        eqRank: null,
        eqElo: null,
        eqSlop: null,
        longformScore: null,
        longformRank: null,
        essaySlop: 23.4,
        conciseness: 1.4,
        humanElo: 1562,
        blendedPrice: 0.3,
        proofwriteScore: 81.2,
      },
    ],
    added: ['gpt-6-luna'],
    removed: [],
    date: '2026-12-15',
  });
  const entries = [
    {
      family: 'gpt-6-luna',
      modelId: 'openai/gpt-6-luna',
      unresolved: false,
      summary: {
        totalCases: 38,
        succeeded: 38,
        avgLatencyMs: 2100,
        alternatives: { cases: 14, avgAcceptanceRate: 1, totalSlopHits: 0, avgLangMatchRate: 1 },
        trim: { cases: 4, avgCoverage: 1, totalRejected: 0 },
        typos: { cases: 3, avgRecall: 1, domainFalsePositives: 0, avgLangMatchRate: 1 },
        marks: { cases: 17, avgValidRate: 1, dialogueFalsePositives: 0, avgLangMatchRate: 0.94 },
      },
      gate: { passed: true, failures: [] },
    },
  ];
  const merged = mergeEvalIntoReport(baseReport, entries);
  assert.ok(merged.includes('### Live Proofwrite eval (OpenRouter)'));
  assert.ok(merged.includes('| `gpt-6-luna` | `openai/gpt-6-luna` | 38/38 | 2.1 s |'));
  assert.ok(merged.includes('**PASS**'));
  assert.ok(!merged.includes('### Verify new candidates before merging'));
  assert.ok(merged.includes('_Generated by `npm run update-models'));

  const unresolved = formatLiveEvalSection([{ family: 'mystery-1', unresolved: true, error: 'not listed' }]);
  assert.ok(unresolved.includes('**FAIL** (not listed)'));
});
