import { test } from 'node:test';
import assert from 'node:assert/strict';
import { SHORTCUTS, initShortcuts } from '../../src/features/shortcuts.js';

function createHarness(platform) {
  const listeners = [];
  const prevWindow = globalThis.window;
  const prevNavigator = globalThis.navigator;
  const ran = [];
  const uiPatches = [];

  globalThis.window = {
    addEventListener(type, fn, capture) {
      listeners.push({ type, fn, capture });
    },
  };
  Object.defineProperty(globalThis, 'navigator', {
    value: { platform },
    configurable: true,
  });

  const ui = { set: (patch) => uiPatches.push(patch) };
  const commands = { run: (cmd) => ran.push(cmd) };
  initShortcuts({ ui, commands });

  const dispatch = (init) => {
    let prevented = false;
    let stopped = false;
    const event = {
      key: '',
      code: '',
      ctrlKey: false,
      metaKey: false,
      shiftKey: false,
      altKey: false,
      target: {},
      preventDefault() {
        prevented = true;
      },
      stopPropagation() {
        stopped = true;
      },
      ...init,
    };
    for (const l of listeners) {
      if (l.type === 'keydown') l.fn(event);
    }
    return { prevented, stopped };
  };

  const restore = () => {
    globalThis.window = prevWindow;
    if (prevNavigator === undefined) delete globalThis.navigator;
    else Object.defineProperty(globalThis, 'navigator', { value: prevNavigator, configurable: true });
  };

  return { dispatch, ran, uiPatches, restore };
}

test('SHORTCUTS has unique key bindings and keeps Ctrl+Shift+P as an unlisted Proof alias', () => {
  const seen = new Set();
  for (const s of SHORTCUTS) {
    assert.ok(!seen.has(s.keys), `duplicate binding ${s.keys}`);
    seen.add(s.keys);
  }
  const byKeys = new Map(SHORTCUTS.map((s) => [s.keys, s]));
  assert.equal(byKeys.get('Ctrl+P')?.command, 'proof');
  assert.ok(!byKeys.get('Ctrl+P')?.hidden);
  assert.equal(byKeys.get('Ctrl+Shift+P')?.command, 'proof');
  assert.equal(byKeys.get('Ctrl+Shift+P')?.hidden, true);
  assert.equal(byKeys.get('Ctrl+Shift+X')?.command, 'post');
  assert.equal(byKeys.get('Ctrl+Shift+L')?.command, 'stash');
  assert.equal(byKeys.get('Ctrl+Shift+H')?.command, 'copy-html');
});

test('all updated and existing shortcuts dispatch cleanly on macOS', () => {
  const h = createHarness('MacIntel');
  try {
    const cases = [
      [{ ctrlKey: true, key: 'p', code: 'KeyP' }, 'proof'],
      [{ ctrlKey: true, shiftKey: true, key: 'P', code: 'KeyP' }, 'proof'],
      [{ ctrlKey: true, shiftKey: true, key: 'X', code: 'KeyX' }, 'post'],
      [{ ctrlKey: true, shiftKey: true, key: 'L', code: 'KeyL' }, 'stash'],
      [{ ctrlKey: true, shiftKey: true, key: 'H', code: 'KeyH' }, 'copy-html'],
      [{ ctrlKey: true, shiftKey: true, key: 'R', code: 'KeyR' }, 'read'],
      [{ ctrlKey: true, shiftKey: true, key: 'A', code: 'KeyA' }, 'alternatives'],
      [{ ctrlKey: true, shiftKey: true, key: 'G', code: 'KeyG' }, 'ai-alternatives'],
      [{ ctrlKey: true, key: '/', code: 'Slash' }, 'ghost'],
      [{ ctrlKey: true, key: 'b', code: 'KeyB' }, 'bold'],
      [{ ctrlKey: true, key: 'i', code: 'KeyI' }, 'italic'],
      [{ ctrlKey: true, shiftKey: true, key: 'D', code: 'KeyD' }, 'overflow'],
      [{ ctrlKey: true, key: 'u', code: 'KeyU' }, 'source'],
      [{ ctrlKey: true, key: 's', code: 'KeyS' }, 'save'],
      [{ ctrlKey: true, key: 'o', code: 'KeyO' }, 'open'],
      [{ ctrlKey: true, shiftKey: true, key: '?', code: 'Slash' }, 'shortcuts'],
      [{ metaKey: true, key: ',', code: 'Comma' }, 'settings'],
      [{ metaKey: true, key: '=', code: 'Equal' }, 'zoom-in'],
      [{ metaKey: true, key: '-', code: 'Minus' }, 'zoom-out'],
      [{ metaKey: true, key: '0', code: 'Digit0' }, 'zoom-reset'],
      [{ metaKey: true, key: 'z', code: 'KeyZ' }, 'undo'],
      [{ metaKey: true, shiftKey: true, key: 'Z', code: 'KeyZ' }, 'redo'],
    ];
    for (const [ev, expected] of cases) {
      h.ran.length = 0;
      const res = h.dispatch(ev);
      assert.equal(res.prevented, true, `expected preventDefault for ${expected}`);
      assert.deepEqual(h.ran, [expected], `expected ${expected}`);
    }
  } finally {
    h.restore();
  }
});

test('all updated shortcuts and Linux app bindings dispatch without collision on Linux', () => {
  const h = createHarness('Linux x86_64');
  try {
    const cases = [
      [{ ctrlKey: true, key: 'p', code: 'KeyP' }, 'proof'],
      [{ ctrlKey: true, shiftKey: true, key: 'P', code: 'KeyP' }, 'proof'],
      [{ ctrlKey: true, shiftKey: true, key: 'X', code: 'KeyX' }, 'post'],
      [{ ctrlKey: true, shiftKey: true, key: 'L', code: 'KeyL' }, 'stash'],
      [{ ctrlKey: true, shiftKey: true, key: 'H', code: 'KeyH' }, 'copy-html'],
      [{ ctrlKey: true, shiftKey: true, key: 'S', code: 'KeyS' }, 'save-as'],
      [{ ctrlKey: true, key: 'n', code: 'KeyN' }, 'new'],
      [{ ctrlKey: true, key: 'w', code: 'KeyW' }, 'close'],
      [{ ctrlKey: true, key: 'q', code: 'KeyQ' }, 'quit'],
      [{ key: 'F10', code: 'F10' }, 'menu-toggle'],
    ];
    for (const [ev, expected] of cases) {
      h.ran.length = 0;
      const res = h.dispatch(ev);
      assert.equal(res.prevented, true, `expected preventDefault for ${expected}`);
      assert.deepEqual(h.ran, [expected], `expected ${expected}`);
    }
  } finally {
    h.restore();
  }
});
