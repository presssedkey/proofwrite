import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BENCHMARK_CORPUS } from '../../scripts/benchmark-corpus.mjs';
import {
  buildBenchmarkCases,
  scoreAlternatives,
  scoreLab,
  summarizeResults,
  formatDryRunTable,
  formatScorecard,
  compareSummaries,
  detectLanguage,
  countSlopHits,
} from '../../scripts/benchmark-prompts.mjs';

test('benchmark corpus builds valid alternatives and lab cases across EN and ES drafts', () => {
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
  const trimCase = cases.find((c) => c.id === 'en-essay:lab:trim');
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

test('scoreLab evaluates typos recall, domain false positives, dialogue false positives, and trim levels', () => {
  const cases = buildBenchmarkCases(BENCHMARK_CORPUS);
  const techTypos = cases.find((c) => c.id === 'en-technical:lab:typos');
  const typoScore = scoreLab(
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

  const narrFiller = cases.find((c) => c.id === 'en-narrative:lab:filler');
  const fillerScore = scoreLab(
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
    { family: 'lab', task: 'typos', latencyMs: 600, score: typoScore },
    { family: 'lab', task: 'filler', latencyMs: 500, score: fillerScore },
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
