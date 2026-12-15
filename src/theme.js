// Translates an opt-in Omarchy palette ({ background, foreground, accent, red?, green?,
// yellow?, magenta? }) into Proofwrite's CSS custom properties while preserving readable
// contrast for both dark and light themes. Clearing restores the built-in midnight palette.

export const THEME_VARS = [
  '--bg',
  '--text-rgb',
  '--accent-rgb',
  '--panel',
  '--popover',
  '--popover-edge',
  '--dim-icon',
  '--lit-icon',
  '--dim-text',
  '--edge',
  '--faint',
  '--faint-lit',
  '--tip',
  '--proof-label',
  '--proof-dash',
  '--selection',
  '--hover',
  '--word-line',
  '--sentence-line',
  '--sentence-dot',
  '--paragraph-bar',
  '--paragraph-dot',
  '--ring',
  '--proof',
  '--proof-bg',
  '--ok',
  '--ok-text',
  '--error-text',
  '--link-underline',
];

function parseHex(hex) {
  if (typeof hex !== 'string') return null;
  const clean = hex.trim().replace(/^#/, '');
  if (!/^[0-9a-f]{6}$/i.test(clean)) return null;
  return [
    parseInt(clean.slice(0, 2), 16),
    parseInt(clean.slice(2, 4), 16),
    parseInt(clean.slice(4, 6), 16),
  ];
}

function toHex([r, g, b]) {
  return `#${[r, g, b].map((c) => Math.max(0, Math.min(255, Math.round(c))).toString(16).padStart(2, '0')).join('')}`;
}

function mix(a, b, ratio) {
  return [
    a[0] + (b[0] - a[0]) * ratio,
    a[1] + (b[1] - a[1]) * ratio,
    a[2] + (b[2] - a[2]) * ratio,
  ];
}

function rgbList([r, g, b]) {
  return `${Math.round(r)}, ${Math.round(g)}, ${Math.round(b)}`;
}

function rgba([r, g, b], alpha) {
  return `rgba(${Math.round(r)}, ${Math.round(g)}, ${Math.round(b)}, ${alpha})`;
}

function isLight([r, g, b]) {
  return (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255 > 0.55;
}

/**
 * Derives Proofwrite CSS variables from an Omarchy palette, or null if invalid.
 * @returns {{ light: boolean, vars: Record<string, string> } | null}
 */
export function deriveThemeTokens(palette) {
  if (!palette) return null;
  const bg = parseHex(palette.background);
  const fg = parseHex(palette.foreground);
  if (!bg || !fg) return null;
  const accent = parseHex(palette.accent) ?? fg;
  const light = isLight(bg);
  const red = parseHex(palette.red) ?? (light ? [190, 24, 60] : [200, 16, 66]);
  const green = parseHex(palette.green) ?? (light ? [34, 134, 78] : [125, 201, 164]);
  const yellow = parseHex(palette.yellow) ?? mix(fg, accent, 0.45);
  const magenta = parseHex(palette.magenta) ?? mix(accent, fg, 0.35);

  // Subtle surface elevation: slightly lifted on dark themes, gently shaded on light themes.
  const panel = mix(bg, fg, light ? 0.045 : 0.035);
  const popover = mix(bg, fg, light ? 0.025 : 0.065);
  const popoverEdge = mix(bg, fg, light ? 0.14 : 0.15);
  const edge = mix(bg, fg, light ? 0.12 : 0.12);
  const dimText = mix(bg, fg, light ? 0.52 : 0.48);

  return {
    light,
    vars: {
      '--bg': toHex(bg),
      '--text-rgb': rgbList(fg),
      '--accent-rgb': rgbList(accent),
      '--panel': toHex(panel),
      '--popover': toHex(popover),
      '--popover-edge': toHex(popoverEdge),
      '--dim-icon': toHex(mix(bg, fg, light ? 0.44 : 0.38)),
      '--lit-icon': rgba(fg, light ? 0.72 : 0.62),
      '--dim-text': toHex(dimText),
      '--edge': toHex(edge),
      '--faint': toHex(mix(bg, fg, light ? 0.32 : 0.2)),
      '--faint-lit': toHex(mix(bg, fg, light ? 0.52 : 0.38)),
      '--tip': toHex(mix(bg, fg, light ? 0.48 : 0.4)),
      '--proof-label': toHex(mix(bg, fg, light ? 0.54 : 0.48)),
      '--proof-dash': toHex(mix(bg, fg, light ? 0.38 : 0.35)),
      '--selection': rgba(accent, light ? 0.22 : 0.28),
      '--hover': rgba(accent, light ? 0.12 : 0.14),
      '--word-line': rgba(accent, light ? 0.65 : 0.55),
      '--sentence-line': rgba(magenta, light ? 0.55 : 0.48),
      '--sentence-dot': toHex(magenta),
      '--paragraph-bar': toHex(mix(bg, yellow, light ? 0.72 : 0.58)),
      '--paragraph-dot': toHex(yellow),
      '--ring': toHex(mix(bg, fg, light ? 0.48 : 0.42)),
      '--proof': toHex(red),
      '--proof-bg': rgba(red, light ? 0.16 : 0.22),
      '--ok': toHex(green),
      '--ok-text': toHex(mix(green, fg, light ? 0.55 : 0.45)),
      '--error-text': toHex(mix(red, fg, light ? 0.35 : 0.5)),
      '--link-underline': rgba(dimText, 0.45),
    },
  };
}

export function clearTheme(root) {
  if (!root?.style) return;
  for (const name of THEME_VARS) root.style.removeProperty(name);
  root.style.removeProperty('color-scheme');
}

export function applyTheme(root, palette) {
  if (!root?.style) return false;
  const derived = deriveThemeTokens(palette);
  if (!derived) {
    clearTheme(root);
    return false;
  }
  for (const [name, value] of Object.entries(derived.vars)) root.style.setProperty(name, value);
  root.style.setProperty('color-scheme', derived.light ? 'light' : 'dark');
  return true;
}
