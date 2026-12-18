// Cards: a small sheet of text over the page. The keyboard icon opens the one that
// lists the shortcuts.

import { SHORTCUTS } from './shortcuts.js';

const el = (tag, className, text) => {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
};

function shortcutsCard() {
  const isMac = /mac/i.test(globalThis.navigator?.platform ?? globalThis.navigator?.userAgent ?? '');
  const settingsKey = isMac ? 'Cmd+,' : 'Ctrl+,';
  const zoomKeys = isMac ? 'Cmd+ / Cmd- / Cmd+0' : 'Ctrl+ / Ctrl- / Ctrl+0';
  const list = el('div', 'list');
  for (const { keys, label } of [
    ...SHORTCUTS.filter((shortcut) => !shortcut.hidden),
    { keys: 'Ctrl+D', label: 'In Alternatives: compare with original' },
    { keys: 'Ctrl+Return', label: 'In Overflow: use it in the page' },
    { keys: zoomKeys, label: 'Text size (bigger, smaller, reset)' },
    { keys: settingsKey, label: 'Settings (AI service, key, model, sounds)' },
    ...(!isMac ? [{ keys: 'F10', label: 'Menu bar (show or hide)' }] : []),
  ]) {
    const row = el('div', 'shortcut');
    row.append(el('span', 'label', label), el('span', 'keys', keys));
    list.append(row);
  }
  const note = el('p', 'note', 'With the pointer on anything underlined, the arrow keys show its other versions and Delete removes the one showing.');
  return [el('h2', 'title', 'Shortcuts'), list, note];
}

const ABOUT_LINKS = {
  jason: 'https://x.com/jasonfried/status/2105403067793584590',
  joey: 'https://github.com/joeysim/write-on-replica',
  website: 'https://proofwrite.app',
  repo: 'https://github.com/presssedkey/proofwrite',
  license: 'https://github.com/presssedkey/proofwrite/blob/main/LICENSE',
};

function makeExternalLink(text, url, native) {
  const link = el('a', 'card-link', text);
  link.href = url;
  link.target = '_blank';
  link.rel = 'noopener noreferrer';
  link.addEventListener('click', (event) => {
    event.preventDefault();
    if (native) {
      void native.call('browser.open', { url }).catch(() => {});
    } else {
      window.open(url, '_blank', 'noopener');
    }
  });
  return link;
}

function makeBrandMark() {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('class', 'about-mark');
  svg.setAttribute('viewBox', '0 0 1024 1024');
  svg.setAttribute('aria-hidden', 'true');

  const bg = document.createElementNS(ns, 'rect');
  bg.setAttribute('x', '48');
  bg.setAttribute('y', '48');
  bg.setAttribute('width', '928');
  bg.setAttribute('height', '928');
  bg.setAttribute('rx', '210');
  bg.setAttribute('class', 'about-mark-bg');

  const letter = document.createElementNS(ns, 'text');
  letter.setAttribute('x', '512');
  letter.setAttribute('y', '600');
  letter.setAttribute('text-anchor', 'middle');
  letter.setAttribute('class', 'about-mark-letter');
  letter.textContent = 'P';

  const wave = document.createElementNS(ns, 'path');
  wave.setAttribute('d', 'M360 670 C490 656 600 676 664 664');
  wave.setAttribute('class', 'about-mark-wave');

  const dots = [
    [412, true],
    [512, false],
    [612, false],
  ].map(([cx, solid]) => {
    const c = document.createElementNS(ns, 'circle');
    c.setAttribute('cx', String(cx));
    c.setAttribute('cy', '760');
    c.setAttribute('r', '28');
    c.setAttribute('class', solid ? 'about-mark-dot solid' : 'about-mark-dot');
    return c;
  });

  svg.append(bg, letter, wave, ...dots);
  return svg;
}

function aboutCard({ native, version }) {
  const head = el('div', 'about-head');
  const titleWrap = el('div', 'about-title-wrap');
  const nameRow = el('div', 'about-name-row');
  const name = el('h2', 'about-name', 'Proofwrite');
  nameRow.append(name);
  if (version && version !== 'browser') {
    nameRow.append(el('span', 'about-version', `v${version}`));
  }
  const tagline = el('p', 'about-tagline', 'A calm desktop writing studio for macOS and Linux.');
  titleWrap.append(nameRow, tagline);
  head.append(makeBrandMark(), titleWrap);

  const creditsHeading = el('h3', 'title about-section-title', 'Credits');

  const jasonEntry = el('div', 'entry');
  const jasonLabel = el('span', 'label');
  jasonLabel.append('Jason Fried · ', makeExternalLink('Write_On on X ↗', ABOUT_LINKS.jason, native));
  const jasonAbout = el(
    'span',
    'about',
    'Inspired the visual design, inline alternatives, ghosted lines, Overflow, and Proof.',
  );
  jasonEntry.append(jasonLabel, jasonAbout);

  const joeyEntry = el('div', 'entry');
  const joeyLabel = el('span', 'label');
  joeyLabel.append('Joey Simhon · ', makeExternalLink('write-on-replica ↗', ABOUT_LINKS.joey, native));
  const joeyAbout = el(
    'span',
    'about',
    'Built the vanilla JavaScript editor and plain Markdown file format that Proofwrite grew from.',
  );
  joeyEntry.append(joeyLabel, joeyAbout);

  const independence = el(
    'p',
    'note about-independence',
    'Independent open-source software, not affiliated with 37signals.',
  );

  const footer = el('div', 'about-footer');
  footer.append(
    makeExternalLink('proofwrite.app ↗', ABOUT_LINKS.website, native),
    el('span', 'about-sep', '·'),
    makeExternalLink('Source code ↗', ABOUT_LINKS.repo, native),
    el('span', 'about-sep', '·'),
    makeExternalLink('MIT License ↗', ABOUT_LINKS.license, native),
  );

  return [head, creditsHeading, jasonEntry, joeyEntry, independence, footer];
}

export function createCards({ editor, native, version = '' }) {
  const card = document.getElementById('card');
  const scrim = document.getElementById('scrim');
  const makers = {
    shortcuts: shortcutsCard,
    about: () => aboutCard({ native, version }),
  };
  const openListeners = new Set();
  let showing = null;

  function close() {
    if (!showing) return;
    showing = null;
    document.body.classList.remove('is-card');
    editor.focus();
  }

  function open(name) {
    card.replaceChildren(...makers[name]());
    card.dataset.card = name;
    showing = name;
    document.body.classList.add('is-card');
    for (const listener of openListeners) listener(name);
  }

  scrim.addEventListener('mousedown', (event) => {
    event.preventDefault();
    close();
  });
  window.addEventListener(
    'keydown',
    (event) => {
      if (!showing || event.key !== 'Escape') return;
      event.preventDefault();
      event.stopImmediatePropagation();
      close();
    },
    true,
  );

  return {
    /** Adds a kind of card: `make()` returns its contents. */
    define(name, make) {
      makers[name] = make;
    },
    open,
    close,
    /** Opens the card, or closes it if it is the one showing. */
    toggle: (name) => (showing === name ? close() : open(name)),
    showing: () => showing,
    onOpen(listener) {
      openListeners.add(listener);
      return () => openListeners.delete(listener);
    },
  };
}
