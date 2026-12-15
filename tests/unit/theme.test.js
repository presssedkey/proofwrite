import { test } from 'node:test';
import assert from 'node:assert/strict';
import { deriveThemeTokens, applyTheme, clearTheme, THEME_VARS } from '../../web/src/theme.js';

function relativeLuminance(hex) {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrastRatio(a, b) {
  const [l1, l2] = [relativeLuminance(a), relativeLuminance(b)].sort((x, y) => y - x);
  return (l1 + 0.05) / (l2 + 0.05);
}

test('deriveThemeTokens builds every CSS variable for dark and light Omarchy palettes', () => {
  const dark = deriveThemeTokens({
    background: '#1a1b26',
    foreground: '#c0caf5',
    accent: '#7aa2f7',
    red: '#f7768e',
    green: '#9ece6a',
    yellow: '#e0af68',
    magenta: '#bb9af7',
  });
  assert.equal(dark.light, false);
  for (const key of THEME_VARS) assert.ok(dark.vars[key], `missing ${key}`);
  assert.equal(dark.vars['--bg'], '#1a1b26');
  assert.equal(dark.vars['--text-rgb'], '192, 202, 245');
  assert.equal(dark.vars['--accent-rgb'], '122, 162, 247');
  assert.equal(dark.vars['--lab'], '#f7768e');
  assert.equal(dark.vars['--ok'], '#9ece6a');

  const light = deriveThemeTokens({
    background: '#eff1f5',
    foreground: '#4c4f69',
    accent: '#1e66f5',
    red: '#d20f39',
    green: '#40a02b',
  });
  assert.equal(light.light, true);
  assert.equal(light.vars['--bg'], '#eff1f5');
  assert.ok(contrastRatio(light.vars['--bg'], light.vars['--ok-text']) >= 4.0, 'ok text readable on light bg');
  assert.ok(contrastRatio(light.vars['--bg'], light.vars['--error-text']) >= 4.5, 'error text readable on light bg');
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
