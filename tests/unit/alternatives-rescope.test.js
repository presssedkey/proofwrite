import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createAlternatives } from '../../src/features/alternatives.js';
import { normalizeBlocks } from '../../src/doc/blocks.js';
import { cloneGroups } from '../../src/doc/model.js';

function createFakeEditor(text) {
  let blocks = [{ kind: 'p', runs: [{ text }] }];
  let groups = {};
  const history = [];
  const listeners = { change: new Set(), history: new Set() };
  const noop = () => {};
  const root = { addEventListener: noop, contains: () => false };

  return {
    root,
    get blocks() {
      return blocks;
    },
    get groups() {
      return groups;
    },
    get history() {
      return history;
    },
    selection: () => ({ start: { block: 0, offset: 0 }, end: { block: 0, offset: 0 }, collapsed: true }),
    focus: noop,
    elementFor: () => null,
    rangeFor: () => ({ getClientRects: () => [] }),
    positionFromPoint: () => null,
    on(name, fn) {
      listeners[name]?.add(fn);
      return () => listeners[name]?.delete(fn);
    },
    change(label, fn, { meta = null, record = true } = {}) {
      const draft = { blocks, groups: cloneGroups(groups), selection: null };
      fn(draft);
      const tidy = normalizeBlocks(draft.blocks, draft.groups);
      if (record) history.push({ label, meta: meta ?? { label } });
      blocks = tidy.blocks;
      groups = tidy.groups;
      return true;
    },
    forget(match) {
      const last = history[history.length - 1];
      if (last && match(last.meta)) {
        history.pop();
        return true;
      }
      return false;
    },
  };
}

test('tabbing Word -> Sentence -> Paragraph -> Word preserves existing Word alternatives', () => {
  const prevWindow = globalThis.window;
  const prevDoc = globalThis.document;
  globalThis.window = { addEventListener: () => {} };
  globalThis.document = {
    addEventListener: () => {},
    elementFromPoint: () => null,
    getElementById: () => ({ addEventListener: () => {} }),
    documentElement: { addEventListener: () => {} },
  };
  try {
    const editor = createFakeEditor('Growth matters because markets need clear rules. Still, timing counts.');
    const noop = () => {};
    const alternatives = createAlternatives({
      editor,
      ui: { get: () => false, on: noop },
      decor: { setHover: noop, lines: () => [], refresh: noop },
      sound: { tick: noop, boom: noop, thump: noop },
      explosions: { burst: noop, gather: noop },
    });

    const spot = { block: 0, offset: 0 };
    const wordTarget = alternatives.targetAt(spot, 'word');
    const wordVid = alternatives.adopt(wordTarget);
    alternatives.add(wordVid, 'Expansion');
    alternatives.add(wordVid, 'Progress');
    assert.deepEqual(editor.groups[wordVid].variants, ['Growth', 'Expansion', 'Progress']);
    const historyBeforeTab = editor.history.length;

    // Tab to Sentence (no variants added)
    alternatives.release();
    const sentTarget = alternatives.targetAt(spot, 'sentence');
    assert.equal(sentTarget.scope, 'sentence');
    alternatives.adopt(sentTarget);

    // Tab to Paragraph (no variants added)
    alternatives.release();
    const paraTarget = alternatives.targetAt(spot, 'paragraph');
    assert.equal(paraTarget.scope, 'paragraph');
    alternatives.adopt(paraTarget);

    // Tab back to Word: original Word group and all 3 variants must still be intact!
    alternatives.release();
    const backTarget = alternatives.targetAt(spot, 'word');
    assert.equal(backTarget.vid, wordVid);
    assert.deepEqual(editor.groups[wordVid].variants, ['Growth', 'Expansion', 'Progress']);
    assert.equal(editor.history.length, historyBeforeTab, 'tentative scope peeks leave no stray undo steps');
  } finally {
    globalThis.window = prevWindow;
    globalThis.document = prevDoc;
  }
});

test('adding a variant after rescoping to Sentence commits the promotion intentionally', () => {
  const prevWindow = globalThis.window;
  const prevDoc = globalThis.document;
  globalThis.window = { addEventListener: () => {} };
  globalThis.document = {
    addEventListener: () => {},
    elementFromPoint: () => null,
    getElementById: () => ({ addEventListener: () => {} }),
    documentElement: { addEventListener: () => {} },
  };
  try {
    const editor = createFakeEditor('Growth matters because markets need clear rules. Still, timing counts.');
    const noop = () => {};
    const alternatives = createAlternatives({
      editor,
      ui: { get: () => false, on: noop },
      decor: { setHover: noop, lines: () => [], refresh: noop },
      sound: { tick: noop, boom: noop, thump: noop },
      explosions: { burst: noop, gather: noop },
    });

    const spot = { block: 0, offset: 0 };
    const wordVid = alternatives.adopt(alternatives.targetAt(spot, 'word'));
    alternatives.add(wordVid, 'Expansion');

    alternatives.release();
    const sentVid = alternatives.adopt(alternatives.targetAt(spot, 'sentence'));
    alternatives.add(sentVid, 'Clear rules make growth possible.');
    alternatives.release();

    assert.equal(editor.groups[wordVid], undefined);
    assert.equal(editor.groups[sentVid].scope, 'sentence');
    assert.equal(editor.groups[sentVid].variants.length, 2);
  } finally {
    globalThis.window = prevWindow;
    globalThis.document = prevDoc;
  }
});
