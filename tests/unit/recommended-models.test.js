import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import {
  normalizeModelSlug,
  toModelFamily,
  parseEqBenchCsv,
  rankWritingFamilies,
  validateRunHealth,
  familiesChanged,
  replaceRecommendedBlock,
  extractCurrentFamilies,
  formatMarkdownReport,
} from '../../scripts/update-recommended-models.mjs';

describe('update-recommended-models', () => {
  it('normalizes slugs with rule-based family matching and keeps generations distinct', () => {
    assert.equal(normalizeModelSlug('x-ai/grok-4.7:batch'), 'grok-4-7');
    assert.equal(toModelFamily('x-ai/grok-4.7'), 'grok-4-7');
    assert.equal(toModelFamily('openai/gpt-6.2-astra-pro'), 'gpt-6-2-astra');
    assert.equal(toModelFamily('moonshotai/kimi-k3.1-pro'), 'kimi-k3-1');
    assert.equal(toModelFamily('moonshotai/kimi-k3'), 'kimi-k3');
    assert.equal(toModelFamily('*claude-opus-5-5-20260801'), 'claude-opus-5-5');
    assert.equal(toModelFamily('z-ai/glm-5.3-prime'), 'glm-5-3');
    assert.equal(toModelFamily('deepseek/deepseek-v4-pro-0813'), 'deepseek-v4');

    // Non-writing / excluded variants are rejected.
    assert.equal(toModelFamily('z-ai/glm-5.3-flash'), null);
    assert.equal(toModelFamily('z-ai/glm-5.3-flashx-legal'), null);
    assert.equal(toModelFamily('deepseek/deepseek-v4-flash-vision-exp'), null);
    assert.equal(toModelFamily('space-bunny-alpha'), null);
  });

  it('parses embedded EQ-Bench CSV blocks', () => {
    const js = `
let leaderboardDataCreativeWritingV3 = \`
model_name,elo_score,creative_writing_score,avg_length,vocab_complexity,slop_score,repetition_score
grok-4.7,2017.0,15.95,6282,24.64,8.47,3.52
gemini-2.5-flash,1134.1,11.74,7042,42.68,44.71,6.38
\`;`;
    const rows = parseEqBenchCsv(js, 'leaderboardDataCreativeWritingV3');
    assert.equal(rows.length, 2);
    assert.equal(rows[0].model_name, 'grok-4.7');
    assert.equal(rows[0].elo_score, 2017.0);
    assert.equal(rows[0].slop_score, 8.47);
    assert.equal(rows[0].rank, 1);
  });

  it('excludes superseded, high-slop, verbose, and Frankenstein-mixed variants', () => {
    const crowd = [
      { model: 'gpt-6.2-astra-pro', elo: 1605 },
      { model: 'gpt-6-sol-pro', elo: 1571 }, // superseded
      { model: 'gpt-6-luna-pro', elo: 1562 },
      { model: 'grok-4.7', elo: 1529 },
      { model: 'claude-opus-5.5', elo: 1477 }, // verbose & sloppy
      { model: 'gpt-6.2-sol-pro', elo: 1559 }, // high essay slop
      { model: 'gpt-6.2-sol', elo: 1481 }, // below median — must NOT merge with pro's Elo
      { model: 'other-1', elo: 1450 },
      { model: 'other-2', elo: 1440 },
      { model: 'other-3', elo: 1430 },
    ];
    const ranked = rankWritingFamilies({
      eqCwRows: [
        { rank: 1, model_name: 'gpt-6-sol', elo_score: 2120, slop_score: 8.97 },
        { rank: 2, model_name: 'claude-opus-5.5', elo_score: 2134, slop_score: 6.59 },
        { rank: 3, model_name: 'grok-4.7', elo_score: 2017, slop_score: 8.47 },
        { rank: 4, model_name: 'gemini-2.5-flash', elo_score: 1995, slop_score: 44.71 },
      ],
      eqLongformRows: [],
      slopModels: [
        { id: 'gpt-6.2-astra-pro', essay: 22.1, conciseness: 2.2, tells: 20, blended: 24, superseded_by: null },
        { id: 'gpt-6-sol-pro', essay: 25.7, conciseness: 1.1, tells: 20, blended: 6, superseded_by: 'gpt-6.2-sol-pro' },
        { id: 'gpt-6-luna-pro', essay: 23.4, conciseness: 1.4, tells: 20, blended: 0.3, superseded_by: null },
        { id: 'grok-4.7', essay: 27.1, conciseness: 2.7, tells: 25, blended: 4, superseded_by: null },
        { id: 'claude-opus-5.5', essay: 35.2, conciseness: 22.7, tells: 40, blended: 12, superseded_by: null },
        { id: 'gpt-6.2-sol-pro', essay: 32.4, conciseness: 2.0, tells: 30, blended: 6, superseded_by: null },
        { id: 'gpt-6.2-sol', essay: 26.0, conciseness: 2.0, tells: 25, blended: 6, superseded_by: null },
      ],
      slopCrowdRows: crowd,
    });

    const families = ranked.map((r) => r.family);
    assert.deepEqual(families, ['gpt-6-2-astra', 'gpt-6-luna', 'grok-4-7']);
  });

  it('detects family list changes while ignoring comment-only jitter', () => {
    assert.equal(familiesChanged(['a', 'b'], ['a', 'b']), false);
    assert.equal(familiesChanged(['a', 'b'], ['b', 'a']), true);
    assert.equal(familiesChanged(['a', 'b'], ['a', 'b', 'c']), true);
  });

  it('enforces source row floors and excessive-churn circuit breakers', () => {
    const okRows = Array.from({ length: 30 }, (_, i) => ({ id: `m-${i}` }));
    assert.throws(
      () =>
        validateRunHealth({
          eqCwRows: okRows.slice(0, 5),
          slopModels: okRows,
          slopCrowdRows: okRows,
          previous: ['a', 'b', 'c', 'd'],
          next: ['a', 'b', 'c', 'd'],
        }),
      /EQ-Bench CW returned only 5 rows/,
    );
    assert.throws(
      () =>
        validateRunHealth({
          eqCwRows: okRows,
          slopModels: okRows,
          slopCrowdRows: okRows,
          previous: ['a', 'b', 'c', 'd', 'e'],
          next: ['a', 'x', 'y', 'z'],
        }),
      /Excessive churn/,
    );
    assert.doesNotThrow(() =>
      validateRunHealth({
        eqCwRows: okRows,
        slopModels: okRows,
        slopCrowdRows: okRows,
        previous: ['a', 'b', 'c', 'd', 'e'],
        next: ['a', 'x', 'y', 'z'],
        allowLargeChurn: true,
      }),
    );
  });

  it('replaces only the marked RECOMMENDED_WRITING_FAMILIES block and formats PR reports', () => {
    const src = [
      'const BEFORE = 1;',
      '// BEGIN RECOMMENDED_WRITING_FAMILIES',
      'pub const RECOMMENDED_WRITING_FAMILIES: &[&str] = &[',
      '    "old-model",',
      '];',
      '// END RECOMMENDED_WRITING_FAMILIES',
      'const AFTER = 2;',
    ].join('\n');

    const ranked = [
      {
        family: 'grok-4-7',
        eqRank: 10,
        eqElo: 2017,
        eqSlop: 8.47,
        longformScore: null,
        longformRank: null,
        essaySlop: 27.1,
        conciseness: 2.7,
        humanElo: 1529,
        blendedPrice: 4.0,
        proofwriteScore: 75.3,
      },
    ];
    const updated = replaceRecommendedBlock(src, ranked);
    assert.ok(updated.includes('const BEFORE = 1;'));
    assert.ok(updated.includes('const AFTER = 2;'));
    assert.deepEqual(extractCurrentFamilies(updated), ['grok-4-7']);

    const report = formatMarkdownReport({
      ranked,
      added: ['grok-4-7'],
      removed: ['old-model'],
      date: '2026-12-10',
    });
    assert.ok(report.includes('`grok-4-7`'));
    assert.ok(report.includes('`old-model`'));
    assert.ok(report.includes('npm run bench:prompts -- --live --provider <provider> --model grok-4-7'));

    const unchangedReport = formatMarkdownReport({
      ranked,
      added: [],
      removed: ['old-model'],
      date: '2026-12-10',
    });
    assert.ok(!unchangedReport.includes('bench:prompts'));
  });
});
