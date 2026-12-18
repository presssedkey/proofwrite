import test from 'node:test';
import assert from 'node:assert/strict';
import { readdir, readFile } from 'node:fs/promises';
import path from 'node:path';
import { createFocusRules } from '../../src/features/panel.js';

const ROOT = path.resolve(import.meta.dirname, '../..');

async function walk(dir) {
  const entries = await readdir(dir, { withFileTypes: true });
  const files = [];
  for (const entry of entries) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) files.push(...(await walk(full)));
    else files.push(full);
  }
  return files;
}

test('Tauri CSP disallows unsafe-inline and unsafe-eval', async () => {
  const conf = JSON.parse(await readFile(path.join(ROOT, 'src-tauri/tauri.conf.json'), 'utf8'));
  const csp = conf.app?.security?.csp ?? '';
  assert.ok(csp.includes("style-src 'self'"), 'CSP keeps style-src restricted to self');
  assert.doesNotMatch(csp, /'unsafe-inline'/);
  assert.doesNotMatch(csp, /'unsafe-eval'/);
});

test('frontend sources avoid inline style tags, style attributes, and style.cssText', async () => {
  const files = await walk(path.join(ROOT, 'src'));
  for (const file of files) {
    const rel = path.relative(ROOT, file);
    if (file.endsWith('.html')) {
      const html = await readFile(file, 'utf8');
      assert.doesNotMatch(html, /<style\b/i, `${rel} must not contain <style> tags`);
      assert.doesNotMatch(html, /\sstyle\s*=/i, `${rel} must not contain inline style attributes`);
    } else if (file.endsWith('.js')) {
      const js = await readFile(file, 'utf8');
      assert.doesNotMatch(js, /createElement\(\s*['"]style['"]\s*\)/, `${rel} must not inject <style> elements`);
      assert.doesNotMatch(js, /\.style\.cssText\b/, `${rel} must not assign style.cssText`);
      assert.doesNotMatch(js, /setAttribute\(\s*['"]style['"]/, `${rel} must not call setAttribute('style', ...)`);
    }
  }
});

test('panel focus rules manage CSSOM rules on an existing stylesheet and clean up on close', () => {
  const baseRule = { cssText: 'body { margin: 0; }' };
  const rules = [baseRule];
  let inserts = 0;
  const localSheet = {
    cssRules: rules,
    insertRule(text, index) {
      inserts += 1;
      if (text.includes(':has(') && localSheet.rejectHas) throw new SyntaxError('unsupported');
      rules.splice(index, 0, { cssText: text });
      return index;
    },
    deleteRule(index) {
      rules.splice(index, 1);
    },
  };
  const crossOriginSheet = {
    get cssRules() {
      throw new Error('SecurityError');
    },
  };
  const setFocusVid = createFocusRules(
    { styleSheets: [localSheet, crossOriginSheet] },
    (value) => value.replace(/"/g, '\\"'),
  );

  setFocusVid('v1');
  assert.equal(rules.length, 4);
  assert.equal(rules[0], baseRule);
  assert.match(rules[2].cssText, /\[data-vid="v1"\]/);
  const insertsAfterFirst = inserts;

  // Same vid is a no-op.
  setFocusVid('v1');
  assert.equal(inserts, insertsAfterFirst);

  // Switching vid replaces only the focus rules, leaving existing rules intact.
  setFocusVid('v2');
  assert.equal(rules.length, 4);
  assert.equal(rules[0], baseRule);
  assert.match(rules[3].cssText, /\[data-vid="v2"\]/);

  // Closing removes all focus rules.
  setFocusVid(null);
  assert.deepEqual(rules, [baseRule]);

  // Unsupported :has() selector degrades gracefully without losing the other two rules.
  localSheet.rejectHas = true;
  setFocusVid('v3');
  assert.equal(rules.length, 3);
  assert.match(rules[2].cssText, /\[data-vid="v3"\]/);
  setFocusVid(null);
  assert.deepEqual(rules, [baseRule]);
});
