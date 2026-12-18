import { test } from 'node:test';
import assert from 'node:assert/strict';
import { diffWords } from '../../src/doc/diff.js';

const rebuildBefore = (runs) =>
  runs
    .filter((r) => r.kind !== 'add')
    .map((r) => r.text)
    .join('');

const rebuildAfter = (runs) =>
  runs
    .filter((r) => r.kind !== 'del')
    .map((r) => r.text)
    .join('');

test('identical and empty strings produce minimal diff runs', () => {
  assert.deepEqual(diffWords('', ''), []);
  assert.deepEqual(diffWords('Plain prose.', 'Plain prose.'), [{ kind: 'same', text: 'Plain prose.' }]);
  assert.deepEqual(diffWords('', 'Added text.'), [{ kind: 'add', text: 'Added text.' }]);
  assert.deepEqual(diffWords('Removed text.', ''), [{ kind: 'del', text: 'Removed text.' }]);
});

test('word replacement isolates the changed word and preserves surrounding prose', () => {
  const before = 'Most of the tension in a first draft comes from rushing.';
  const after = 'Most of the friction in a first draft comes from rushing.';
  const runs = diffWords(before, after);
  assert.deepEqual(runs, [
    { kind: 'same', text: 'Most of the ' },
    { kind: 'del', text: 'tension' },
    { kind: 'add', text: 'friction' },
    { kind: 'same', text: ' in a first draft comes from rushing.' },
  ]);
  assert.equal(rebuildBefore(runs), before);
  assert.equal(rebuildAfter(runs), after);
});

test('multi-sentence paragraph rewrite preserves exact reconstruction in EN and ES', () => {
  const pairs = [
    [
      'Growth matters because without a larger economy there is nothing left to redistribute.',
      'Economic growth comes first: without a larger pie, redistribution runs out of fuel fast.',
    ],
    [
      'Casi toda la tensión de un primer borrador nace de querer que cada frase suene definitiva.',
      'La presión en un borrador inicial surge al exigir que cada oración suene final desde el arranque.',
    ],
    [
      "Don't stop at every clause—keep moving, even if the phrasing feels rough.",
      "Keep moving instead of stopping at every clause, even when the wording feels rough.",
    ],
  ];
  for (const [before, after] of pairs) {
    const runs = diffWords(before, after);
    assert.equal(rebuildBefore(runs), before);
    assert.equal(rebuildAfter(runs), after);
    assert.ok(runs.some((r) => r.kind === 'same'), 'shares unchanged tokens');
    assert.ok(runs.some((r) => r.kind === 'del'), 'records removed tokens');
    assert.ok(runs.some((r) => r.kind === 'add'), 'records added tokens');
  }
});

test('very long rewritten inputs fall back safely without losing exactness', () => {
  const before = Array.from({ length: 600 }, (_, i) => `old${i}`).join(' ');
  const after = Array.from({ length: 600 }, (_, i) => `new${i}`).join(' ');
  const runs = diffWords(before, after);
  assert.equal(rebuildBefore(runs), before);
  assert.equal(rebuildAfter(runs), after);
});

test('readBlock ignores data-diff="del" text nodes and keeps data-diff="add" text cleanly', async () => {
  const prevDoc = globalThis.document;
  const prevFilter = globalThis.NodeFilter;
  try {
    const p = { tagName: 'P', dataset: { vid: 'v1' } };
    const delSpan = { tagName: 'SPAN', dataset: { diff: 'del' }, parentElement: p };
    const addSpan = { tagName: 'SPAN', dataset: { diff: 'add' }, parentElement: p };
    const textNodes = [
      { data: 'Most of the ', parentElement: p },
      { data: 'tension', parentElement: delSpan },
      { data: 'friction', parentElement: addSpan },
      { data: ' stays.', parentElement: p },
    ];
    let idx = 0;
    globalThis.NodeFilter = { SHOW_TEXT: 4 };
    globalThis.document = {
      createTreeWalker: () => ({ nextNode: () => textNodes[idx++] ?? null }),
    };
    const { readBlock } = await import('../../src/editor/dom.js');
    const block = readBlock(p);
    assert.deepEqual(block, {
      kind: 'p',
      vid: 'v1',
      runs: [{ text: 'Most of the friction stays.' }],
    });
  } finally {
    globalThis.document = prevDoc;
    globalThis.NodeFilter = prevFilter;
  }
});
