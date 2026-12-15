import { native } from './native.js';
import { applyTheme } from './theme.js';
import { ui } from './state.js';
import { commands } from './commands.js';
import { createEditor } from './editor/editor.js';
import { createDecor } from './editor/decor.js';
import { initReadMode } from './features/readmode.js';
import { initAutoFade } from './features/autofade.js';
import { initTooltips } from './features/tooltips.js';
import { createAlternatives } from './features/alternatives.js';
import { createPanel } from './features/panel.js';
import { createContextMenu } from './features/contextmenu.js';
import { initShortcuts } from './features/shortcuts.js';
import { createCards } from './features/cards.js';
import { initAIAlternatives } from './features/ai-alternatives.js';
import { initGhost } from './features/ghost.js';
import { initEmphasis } from './features/emphasis.js';
import { createOverflow } from './features/overflow.js';
import { createSourceView } from './features/sourceview.js';
import { createProof } from './features/proof.js';
import { initSharing } from './features/share.js';
import { initReach } from './features/reach.js';
import { createFiles } from './features/files.js';
import { createAIClient } from './ai/client.js';
import { createSound } from './fx/sound.js';
import { createExplosions } from './fx/explosion.js';

// What the shell keeps between launches.
const REMEMBERED = ['read', 'alternates', 'sound'];
const TEXT_SIZE_DEFAULT = 20;
const TEXT_SIZE_MIN = 14;
const TEXT_SIZE_MAX = 32;
const TEXT_SIZE_STEP = 2;

let textSize = TEXT_SIZE_DEFAULT;
let decor = null;

function clampTextSize(size) {
  if (typeof size !== 'number' || !Number.isFinite(size)) return TEXT_SIZE_DEFAULT;
  return Math.max(TEXT_SIZE_MIN, Math.min(TEXT_SIZE_MAX, Math.round(size / TEXT_SIZE_STEP) * TEXT_SIZE_STEP));
}

function applyTextSize(size) {
  const next = clampTextSize(size);
  textSize = next;
  const panelSize = next === TEXT_SIZE_DEFAULT ? 15 : Math.max(12, Math.min(20, Math.round(15 * (next / TEXT_SIZE_DEFAULT))));
  const panelLine = next === TEXT_SIZE_DEFAULT ? 22 : Math.round(panelSize * 1.46);
  const root = document.documentElement.style;
  root.setProperty('--text-size', `${next}px`);
  root.setProperty('--line', `${Math.round(next * 1.8)}px`);
  root.setProperty('--column', `${Math.round(780 * (next / TEXT_SIZE_DEFAULT))}px`);
  root.setProperty('--panel-text-size', `${panelSize}px`);
  root.setProperty('--panel-line', `${panelLine}px`);
  decor?.refresh();
  return next;
}

function setTextSize(size) {
  const prev = textSize;
  const next = applyTextSize(size);
  if (next !== prev) native.call('settings.set', { textSize: next }).catch(() => {});
}

const editor = createEditor(document.getElementById('editor'));
// Keep native red spellcheck squiggles out of the way of Proofwrite's own underlines.
document.documentElement.spellcheck = false;

// Start as the app was left, with the document the shell has for this window. The controls
// stay out of sight until this is known, so that none of them flashes by on the way into
// read mode.
const [saved, start, initialTheme, info] = await Promise.all([
  native.call('settings.get').catch(() => ({})),
  native.call('doc.start').catch(() => ({ kind: 'welcome' })),
  native.call('theme.get').catch(() => null),
  native.call('app.info').catch(() => ({})),
]);
applyTheme(document.documentElement, initialTheme);
ui.set(Object.fromEntries(REMEMBERED.filter((name) => typeof saved?.[name] === 'boolean').map((name) => [name, saved[name]])));
if (typeof saved?.textSize === 'number') applyTextSize(saved.textSize);
ui.paint();
document.body.classList.remove('is-booting');
ui.on((flags, patch) => {
  const changed = Object.fromEntries(REMEMBERED.filter((name) => name in patch).map((name) => [name, flags[name]]));
  if (Object.keys(changed).length) native.call('settings.set', changed).catch(() => {});
});

decor = createDecor({ svg: document.getElementById('decor'), underlay: document.getElementById('underlay'), editor });
const sound = createSound({ enabled: () => ui.get('sound') });
const explosions = createExplosions({ canvas: document.getElementById('fx') });
const alternatives = createAlternatives({ editor, ui, decor, sound, explosions });
const panel = createPanel({ editor, ui, alternatives, commands, decor });
const menu = createContextMenu({ editor, ui, alternatives, commands });
const cards = createCards({ editor, native, version: info?.version ?? '' });
const ai = createAIClient(native);
initAIAlternatives({ editor, panel, alternatives, ai, commands });
initGhost({ editor, commands });
initEmphasis({ editor, commands });
const overflow = createOverflow({ editor, ui, commands });
// While a trim is out, the Markdown tab and Post to X use the piece with the trim's cuts made.
const trimmed = () => proof.trimmed();
const source = createSourceView({ editor, ui, commands, native, trimmed });
const proof = createProof({ editor, ui, ai, commands, cards });
initReadMode({ editor, ui, commands });
const tooltips = initTooltips();
initReach({ editor });
initSharing({ editor, ui, commands, native, tooltips, sound, explosions, trimmed });
// Wired after sharing so the waking mousemove does not also trigger LinkedIn flee while faded.
initAutoFade({ editor, ui, proof, cards, tooltips });
const files = createFiles({ editor, ui, commands, native, tooltips });
const shortcuts = initShortcuts({ ui, commands });
// The menu bar's items run the same commands as the keys.
native.on('menu.command', ({ name }) => shortcuts.perform(name));
// Shared settings (sound, text size) stay in sync across all open windows.
native.on('settings.changed', ({ sound, textSize: nextSize }) => {
  if (typeof sound === 'boolean') ui.set({ sound });
  if (typeof nextSize === 'number') applyTextSize(nextSize);
});
native.on('theme.changed', (palette) => applyTheme(document.documentElement, palette));

// Undo is the document's own: the browser's history knows nothing of groups.
commands.register('undo', () => editor.undo());
commands.register('redo', () => editor.redo());
commands.register('zoom-in', () => setTextSize(textSize + TEXT_SIZE_STEP));
commands.register('zoom-out', () => setTextSize(textSize - TEXT_SIZE_STEP));
commands.register('zoom-reset', () => setTextSize(TEXT_SIZE_DEFAULT));
commands.register('shortcuts', () => cards.toggle('shortcuts'));
commands.register('about', () => cards.toggle('about'));
commands.register('settings', () => void native.call('settings.open').catch(() => {}));
commands.register('menu-toggle', () => void native.call('menu.toggle').catch(() => {}));
commands.register('new', () => void native.call('window.action', { action: 'new' }).catch(() => {}));
commands.register('close', () => void native.call('window.action', { action: 'close' }).catch(() => {}));
commands.register('quit', () => void native.call('window.action', { action: 'quit' }).catch(() => {}));
document.getElementById('open-shortcuts').addEventListener('click', () => commands.run('shortcuts'));

// One handle on the running app, for the console and for UI scenarios.
window.proofwrite = { editor, ui, native, commands, ai, decor, sound, explosions, alternatives, panel, menu, cards, overflow, source, proof, tooltips, files };

// Everything is listening: now the document.
files.show(start);

document.fonts.ready.then(() => native.call('app.ready'));
