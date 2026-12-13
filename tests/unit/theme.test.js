import { test } from 'node:test';
import assert from 'node:assert/strict';
import { deriveThemeTokens, applyTheme, clearTheme, THEME_VARS } from '../../web/src/theme.js';

test('deriveThemeTokens builds every CSS variable for dark and light Omarchy palettes', () => {
  const dark = deriveThemeTokens({
    background: '#1a1b26',
    foreground: '#c0caf5',
    accent: '#7aa2f7',
    red: '#f7768e',
    yellow: '#e0af68',
    magenta: '#bb9af7',
  });
  assert.equal(dark.light, false);
  for (const key of THEME_VARS) assert.ok(dark.vars[key], `missing ${key}`);
  assert.equal(dark.vars['--bg'], '#1a1b26');
  assert.equal(dark.vars['--text-rgb'], '192, 202, 245');
  assert.equal(dark.vars['--accent-rgb'], '122, 162, 247');
  assert.equal(dark.vars['--lab'], '#f7768e');

  const light = deriveThemeTokens({
    background: '#eff1f5',
    foreground: '#4c4f69',
    accent: '#1e66f5',
  });
  assert.equal(light.light, true);
  assert.equal(light.vars['--bg'], '#eff1f5');
});

test('applyTheme sets variables and clears cleanly when palette is null', () => {
  const props = new Map();
  const root = {
    style: {
      setProperty: (k, v) => props.set(k, v),
      removeProperty: (k) => props.delete(k),
    },
  };

  assert.equal(applyTheme(root, { background: '#111111', foreground: '#eeeeee', accent: '#7aa2f7' }), true);
  assert.equal(props.get('--bg'), '#111111');
  assert.equal(props.get('color-scheme'), 'dark');

  assert.equal(applyTheme(root, null), false);
  assert.equal(props.size, 0);

  clearTheme(root);
  assert.equal(props.size, 0);
});
