const demo = document.querySelector('[data-workbench]');
const find = (selector) => demo.querySelector(selector);
const page = find('.workbench-page');
const panel = find('[data-alternatives]');
const rows = find('[data-rows]');
const input = find('.demo-add input');
const note = find('#demo-note');
const extra = find('[data-extra]');
const overflow = find('[data-overflow-panel]');
const proofCard = find('[data-proofcard]');
const sourceDialog = find('[data-source]');
const sourceBody = find('[data-source-body]');
const line = find('[data-line]');
const cuts = [...demo.querySelectorAll('[data-cut]')];
const proofBtn = find('[data-proof]');
const overflowBtn = find('[data-overflow]');
const alternatesBtn = find('[data-toggle-alternates]');
const sourceBtn = find('[data-toggle-source]');
const readBtn = find('[data-read]');
const resetBtn = find('[data-reset]');
const promptWrap = find('[data-prompt-wrap]');
const promptEl = find('[data-prompt]');
const motion = matchMedia('(prefers-reduced-motion: no-preference)');

const ROBOT_SVG =
  '<svg class="demo-ai-icon" viewBox="20 -11 13 12" aria-hidden="true">' +
  '<rect x="22.4" y="-6" width="8.2" height="6" rx="1.6" />' +
  '<path d="M26.4 -8.5V-6" />' +
  '<circle class="solid" cx="26.4" cy="-8.5" r=".8" />' +
  '<circle class="solid" cx="24.9" cy="-3.1" r=".75" />' +
  '<circle class="solid" cx="27.9" cy="-3.1" r=".75" />' +
  '</svg>';

const alternatives = {
  word: ['velvet', 'empty'],
  sentence: ['I stole my father’s camera.', 'The camera arrived in the mail.'],
  paragraph: [
    'In the last one, my mother sat there. She was younger than I am now.',
    'The twelfth was a picture of me taking the first.',
  ],
};

const aiIdeas = {
  word: ['wicker', 'faded'],
  sentence: ['A dollar bought me a camera and a roll of film.', 'Someone left a camera on my porch.'],
  paragraph: [
    'The twelfth showed the chair from behind, with someone standing in the doorway.',
    'In the twelfth, the chair was empty and the window was open.',
  ],
};

const prompts = {
  sentence: 'Try another opening',
  word: 'Try another word',
  paragraph: 'Try another ending',
};

const groups = {};
let scope = 'sentence';
let readMode = false;
let showAlternates = true;
let sourceOpen = false;
let sourceView = 'markdown';
let proofMode = null; // null | 'trim' | 'revive'
let dirty = false;
let aiTimer = 0;

for (const [name, others] of Object.entries(alternatives)) {
  const button = find(`[data-group="${name}"]`);
  const text = button.querySelector('[data-text]');
  const dots = document.createElement('span');
  dots.className = 'demo-dots';
  dots.setAttribute('aria-hidden', 'true');
  button.append(dots);
  const original = [text.textContent, ...others].map((value) => ({ text: value, ai: false }));
  groups[name] = { button, text, dots, original, versions: [], index: 0, draft: '', aiAdded: false };
  button.addEventListener('click', () => {
    markDirty();
    step(name, 1);
  });
}

function markDirty() {
  if (dirty) return;
  dirty = true;
  resetBtn.hidden = false;
  requestAnimationFrame(positionArrow);
}

function countWords(text) {
  return text.trim().split(/\s+/).filter(Boolean).length;
}

function showVersion(name) {
  const { button, text, dots, versions, index } = groups[name];
  const current = versions[index].text;
  text.textContent = current;
  button.setAttribute('aria-label', `${current} Next ${name} version, ${index + 1} of ${versions.length}`);
  dots.replaceChildren(
    ...versions.map((_, i) => {
      const dot = document.createElement('i');
      if (i === index) dot.className = 'on';
      return dot;
    }),
  );
}

function showRows() {
  const group = groups[scope];
  for (const tab of demo.querySelectorAll('[data-scope]')) {
    tab.setAttribute('aria-pressed', String(tab.dataset.scope === scope));
  }
  for (const [name, item] of Object.entries(groups)) {
    item.button.classList.toggle('current', name === scope && !panel.hidden && !readMode && !proofMode && !sourceOpen);
  }
  rows.replaceChildren(
    ...group.versions.map((entry, index) => {
      const row = document.createElement('button');
      row.type = 'button';
      if (entry.ai) {
        row.className = 'is-ai';
        row.innerHTML = ROBOT_SVG;
        row.append(document.createTextNode(entry.text));
      } else {
        row.textContent = entry.text;
      }
      row.setAttribute('aria-pressed', String(index === group.index));
      row.addEventListener('click', () => {
        markDirty();
        choose(index, true);
      });
      return row;
    }),
  );
  input.value = group.draft;
  input.maxLength = scope === 'word' ? 24 : 120;
}

function choose(index, announce = false) {
  const group = groups[scope];
  if (index === group.index) return;
  group.index = index;
  showVersion(scope);
  showRows();
  updateCounts();
  if (sourceOpen) renderSource();
  if (announce) {
    find('.demo-status').textContent = `Version ${index + 1}. ${group.versions[index].text}`;
  }
  if (motion.matches) {
    group.text.animate([{ opacity: 0.45 }, { opacity: 1 }], 150);
  }
}

function step(name, delta) {
  if (readMode || proofMode || sourceOpen) return;
  if (name !== scope || panel.hidden) {
    scope = name;
    setPanels({ left: true, right: false });
  }
  const { index, versions } = groups[scope];
  choose((index + delta + versions.length) % versions.length, true);
}

function activeWordCount() {
  const raw = page.textContent.replace(/^\s*#\s*/, '');
  return {
    words: countWords(raw),
    chars: raw.replace(/\s+/g, ' ').trim().length,
  };
}

function cleanWordCount() {
  const clone = page.cloneNode(true);
  for (const el of clone.querySelectorAll('.ghosted, [hidden]')) el.remove();
  return countWords(clone.textContent.replace(/^\s*#\s*/, ''));
}

function updateCounts() {
  const { words } = activeWordCount();
  readBtn.textContent = `${words} ${words === 1 ? 'word' : 'words'}`;

  if (proofMode === 'trim') {
    const before = cleanWordCount();
    const proposed = cuts.filter((el) => el.classList.contains('proposed'));
    const removed = proposed.reduce((n, el) => n + countWords(el.textContent), 0);
    const after = Math.max(0, before - removed);
    const pct = before ? Math.round(((before - after) / before) * 100) : 0;
    find('[data-proof-name]').textContent = 'Tighten more';
    find('[data-summary]').textContent = `${before} → ${after} words · −${pct}%`;
    find('[data-proof-hint]').textContent = 'Faded words would be ghosted. Click one to revive it.';
    find('[data-accept]').textContent = 'Ghost all';
    find('[data-accept]').disabled = !removed;
  } else if (proofMode === 'revive') {
    const ghostedCount = cuts.filter((el) => el.classList.contains('ghosted')).length;
    find('[data-proof-name]').textContent = 'Tighten more';
    find('[data-summary]').textContent = `${ghostedCount} ${ghostedCount === 1 ? 'cut' : 'cuts'} ghosted`;
    find('[data-proof-hint]').textContent = 'Click a faded phrase on the page to revive it, or bring them all back.';
    find('[data-accept]').textContent = 'Revive all';
    find('[data-accept]').disabled = false;
  }
}

function updatePrompt() {
  if (readMode) {
    promptEl.textContent = 'Click the word count to return to editing';
  } else if (sourceOpen) {
    promptEl.textContent = 'Plain Markdown, saved on your machine';
  } else if (proofMode === 'trim') {
    promptEl.textContent = 'Click any faded phrase to keep it';
  } else if (proofMode === 'revive') {
    promptEl.textContent = 'Every cut stays reversible';
  } else if (!overflow.hidden) {
    promptEl.textContent = 'Stash a spare line beside the page';
  } else {
    promptEl.textContent = prompts[scope];
  }
  requestAnimationFrame(positionArrow);
}

function positionArrow() {
  const wbRect = demo.getBoundingClientRect();
  const wrapRect = promptWrap.getBoundingClientRect();
  if (!wbRect.width || !wrapRect.width) return;

  let targetCenter = 150;
  if (readMode) {
    const r = readBtn.getBoundingClientRect();
    targetCenter = r.left + r.width / 2 - wbRect.left;
  } else if (sourceOpen) {
    const r = sourceBtn.getBoundingClientRect();
    targetCenter = r.left + r.width / 2 - wbRect.left;
  } else if (proofMode) {
    const r = find('.workbench-page').getBoundingClientRect();
    targetCenter = r.left + r.width / 2 - wbRect.left;
  } else if (!overflow.hidden) {
    const r = overflow.getBoundingClientRect();
    targetCenter = r.left + r.width / 2 - wbRect.left;
  } else if (!panel.hidden) {
    const activeTab = panel.querySelector('[data-scope][aria-pressed="true"]') || panel;
    const r = activeTab.getBoundingClientRect();
    targetCenter = r.left + r.width / 2 - wbRect.left;
  } else {
    const r = groups[scope].button.getBoundingClientRect();
    targetCenter = r.left + r.width / 2 - wbRect.left;
  }

  const resetReserve = !resetBtn.hidden ? resetBtn.getBoundingClientRect().width + 16 : 8;
  const maxX = Math.max(8, wbRect.width - wrapRect.width - resetReserve);
  const clamped = Math.min(Math.max(8, targetCenter - wrapRect.width / 2), maxX);
  promptWrap.style.setProperty('--prompt-x', `${Math.round(clamped)}px`);
}

function setPanels({ left, right }) {
  panel.hidden = !left;
  overflow.hidden = !right;
  overflowBtn.setAttribute('aria-pressed', String(right));
  syncInteractivity();
  showRows();
  updatePrompt();
}

function syncInteractivity() {
  const locked = readMode || Boolean(proofMode) || sourceOpen;
  demo.dataset.readMode = String(readMode);
  demo.dataset.alternates = String(showAlternates);
  readBtn.setAttribute('aria-pressed', String(readMode));
  alternatesBtn.setAttribute('aria-pressed', String(showAlternates));
  alternatesBtn.classList.toggle('is-on', showAlternates);
  sourceBtn.setAttribute('aria-pressed', String(sourceOpen));
  proofBtn.setAttribute('aria-pressed', String(Boolean(proofMode)));

  line.disabled = locked;
  for (const group of Object.values(groups)) {
    group.button.disabled = locked || !showAlternates;
  }
  for (const cut of cuts) {
    const inTrim = proofMode === 'trim';
    const isGhosted = cut.classList.contains('ghosted');
    cut.disabled = readMode || sourceOpen || (!inTrim && !isGhosted);
    if (!inTrim) cut.classList.remove('proposed');
  }
  proofCard.hidden = !proofMode;
  sourceDialog.hidden = !sourceOpen;
  updateCounts();
}

function renderSource() {
  const title = '# The twelfth frame';
  const s1 = groups.sentence.versions[groups.sentence.index].text;
  const word = groups.word.versions[groups.word.index].text;
  const p3 = groups.paragraph.versions[groups.paragraph.index].text;

  const part = (idx, fallback) => (cuts[idx].classList.contains('ghosted') ? '' : fallback);
  const p2 = [
    `There were${part(0, ' exactly')} twelve pictures${part(1, ' on the roll')}.`,
    `Eleven showed the same ${word} chair${part(2, ' by the window')}.`,
  ]
    .join(' ')
    .replace(/\s+/g, ' ');

  const blocks = [title, s1, p2];
  if (!line.classList.contains('ghosted')) blocks.push(line.textContent);
  blocks.push(p3);
  if (!extra.hidden && extra.textContent.trim()) blocks.push(extra.textContent.trim());

  const cleanMd = blocks.join('\n\n');
  if (sourceView === 'markdown') {
    sourceBody.textContent = cleanMd;
    return;
  }

  const savedParts = [cleanMd];
  const stashText = note.value.trim();
  if (stashText) {
    savedParts.push(`<!-- overflow -->\n\n${stashText}`);
  }
  const meta = {
    version: 1,
    groups: {
      sentence: groups.sentence.versions.map((v) => v.text),
      word: groups.word.versions.map((v) => v.text),
      paragraph: groups.paragraph.versions.map((v) => v.text),
    },
  };
  savedParts.push(`<!-- proofwrite ${JSON.stringify(meta)} -->`);
  sourceBody.textContent = savedParts.join('\n\n');
}

function runAiIdeas() {
  const group = groups[scope];
  clearTimeout(aiTimer);
  const dancing = document.createElement('div');
  dancing.className = 'demo-dancing';
  dancing.innerHTML = '<span>?</span><span>?</span>';
  rows.append(dancing);
  rows.scrollTop = rows.scrollHeight;
  input.value = '';
  group.draft = '';

  aiTimer = setTimeout(() => {
    dancing.remove();
    const fresh = aiIdeas[scope].filter((text) => !group.versions.some((v) => v.text === text));
    if (fresh.length) {
      for (const text of fresh) group.versions.push({ text, ai: true });
      group.aiAdded = true;
      choose(group.versions.length - fresh.length, true);
    } else {
      showRows();
    }
  }, motion.matches ? 520 : 60);
}

for (const tab of demo.querySelectorAll('[data-scope]')) {
  tab.addEventListener('click', () => {
    markDirty();
    scope = tab.dataset.scope;
    showRows();
    updatePrompt();
  });
}

input.addEventListener('input', () => {
  groups[scope].draft = input.value;
});

input.form.addEventListener('submit', (event) => {
  event.preventDefault();
  const value = input.value.trim();
  if (!value) return;
  markDirty();
  if (value === '??') {
    runAiIdeas();
    return;
  }
  const group = groups[scope];
  let idx = group.versions.findIndex((v) => v.text === value);
  if (idx === -1) {
    group.versions.push({ text: value, ai: false });
    idx = group.versions.length - 1;
  }
  group.draft = '';
  choose(idx, true);
  input.focus({ preventScroll: true });
});

line.addEventListener('click', () => {
  if (line.disabled) return;
  markDirty();
  const next = !line.classList.contains('ghosted');
  line.classList.toggle('ghosted', next);
  line.setAttribute('aria-pressed', String(next));
  line.title = next ? 'Click to revive' : 'Click to ghost';
  updateCounts();
  if (sourceOpen) renderSource();
});

readBtn.addEventListener('click', () => {
  markDirty();
  readMode = !readMode;
  if (readMode) {
    proofMode = null;
    sourceOpen = false;
    panel.hidden = true;
    overflow.hidden = true;
  } else {
    panel.hidden = false;
  }
  syncInteractivity();
  updatePrompt();
});

alternatesBtn.addEventListener('click', () => {
  if (readMode) return;
  markDirty();
  showAlternates = !showAlternates;
  syncInteractivity();
});

sourceBtn.addEventListener('click', () => {
  if (readMode) return;
  markDirty();
  sourceOpen = !sourceOpen;
  if (sourceOpen) {
    proofMode = null;
    panel.hidden = true;
    overflow.hidden = true;
    overflowBtn.setAttribute('aria-pressed', 'false');
    renderSource();
  } else {
    panel.hidden = false;
  }
  syncInteractivity();
  showRows();
  updatePrompt();
});

find('[data-source-close]').addEventListener('click', () => {
  sourceOpen = false;
  panel.hidden = false;
  syncInteractivity();
  showRows();
  updatePrompt();
});

for (const tab of demo.querySelectorAll('[data-source-view]')) {
  tab.addEventListener('click', () => {
    sourceView = tab.dataset.sourceView;
    for (const btn of demo.querySelectorAll('[data-source-view]')) {
      btn.setAttribute('aria-selected', String(btn.dataset.sourceView === sourceView));
    }
    renderSource();
  });
}

proofBtn.addEventListener('click', () => {
  if (readMode) return;
  markDirty();
  sourceOpen = false;
  if (proofMode) {
    proofMode = null;
    setPanels({ left: true, right: false });
    return;
  }
  const hasGhosted = cuts.some((c) => c.classList.contains('ghosted'));
  proofMode = hasGhosted ? 'revive' : 'trim';
  if (proofMode === 'trim') {
    for (const cut of cuts) cut.classList.add('proposed');
  }
  setPanels({ left: false, right: false });
});

for (const cut of cuts) {
  cut.addEventListener('click', () => {
    if (cut.disabled) return;
    markDirty();
    if (proofMode === 'trim') {
      cut.classList.toggle('proposed');
    } else if (cut.classList.contains('ghosted')) {
      cut.classList.remove('ghosted');
      cut.disabled = true;
      if (proofMode === 'revive' && !cuts.some((c) => c.classList.contains('ghosted'))) {
        proofMode = null;
        setPanels({ left: true, right: false });
        return;
      }
    }
    updateCounts();
    if (sourceOpen) renderSource();
  });
}

find('[data-accept]').addEventListener('click', () => {
  markDirty();
  if (proofMode === 'trim') {
    for (const cut of cuts) {
      if (cut.classList.contains('proposed')) cut.classList.add('ghosted');
    }
  } else if (proofMode === 'revive') {
    for (const cut of cuts) cut.classList.remove('ghosted');
  }
  proofMode = null;
  setPanels({ left: true, right: false });
  proofBtn.focus({ preventScroll: true });
});

find('[data-cancel]').addEventListener('click', () => {
  proofMode = null;
  setPanels({ left: true, right: false });
  proofBtn.focus({ preventScroll: true });
});

overflowBtn.addEventListener('click', () => {
  if (readMode) return;
  markDirty();
  proofMode = null;
  sourceOpen = false;
  const openRight = overflow.hidden;
  setPanels({ left: !openRight, right: openRight });
});

function updateOverflowUI() {
  extra.hidden = !extra.textContent;
  note.hidden = !extra.hidden;
  find('[data-moved]').hidden = extra.hidden;
  find('[data-move]').textContent = extra.hidden ? 'Insert into draft' : 'Move back to Overflow';
  find('[data-move]').disabled = extra.hidden && !note.value.trim();
  updateCounts();
  if (sourceOpen) renderSource();
}

function toggleOverflowMove() {
  markDirty();
  if (extra.hidden) {
    const text = note.value.trim();
    if (!text) return;
    extra.textContent = text;
    note.value = '';
  } else {
    note.value = extra.textContent;
    extra.textContent = '';
  }
  updateOverflowUI();
}

note.addEventListener('input', () => {
  markDirty();
  updateOverflowUI();
});
note.addEventListener('keydown', (event) => {
  if (event.key === 'Enter' && event.ctrlKey && !event.metaKey && !event.altKey && !event.shiftKey) {
    event.preventDefault();
    toggleOverflowMove();
  }
});
find('[data-move]').addEventListener('click', toggleOverflowMove);

document.addEventListener('keydown', (event) => {
  if (event.defaultPrevented || event.altKey || event.metaKey || event.ctrlKey || event.shiftKey) return;
  if (event.key === 'Escape' && demo.contains(event.target)) {
    if (sourceOpen) {
      sourceOpen = false;
      syncInteractivity();
      updatePrompt();
    } else if (proofMode) {
      proofMode = null;
      setPanels({ left: true, right: false });
    } else if (!overflow.hidden) {
      setPanels({ left: true, right: false });
    } else if (!panel.hidden) {
      setPanels({ left: false, right: false });
    }
    return;
  }
  if (readMode || proofMode || sourceOpen || event.target.matches('input, textarea, [contenteditable]')) return;
  if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
  if (!demo.contains(event.target) && event.target !== document.body) return;
  const target = event.target.closest('[data-group]') || find('[data-group]:hover');
  if (!target && !panel.contains(event.target)) return;
  event.preventDefault();
  stopPreview();
  markDirty();
  step(target?.dataset.group || scope, event.key === 'ArrowLeft' ? -1 : 1);
});

function reset() {
  clearTimeout(aiTimer);
  scope = 'sentence';
  readMode = false;
  showAlternates = true;
  sourceOpen = false;
  sourceView = 'markdown';
  proofMode = null;
  dirty = false;
  resetBtn.hidden = true;

  for (const [name, group] of Object.entries(groups)) {
    group.versions = group.original.map((entry) => ({ ...entry }));
    group.index = 0;
    group.draft = '';
    group.aiAdded = false;
    showVersion(name);
  }
  for (const cut of cuts) cut.classList.remove('ghosted', 'proposed');
  line.classList.remove('ghosted');
  line.setAttribute('aria-pressed', 'false');
  line.title = 'Click to ghost';
  note.value = note.defaultValue;
  extra.textContent = '';
  updateOverflowUI();
  setPanels({ left: true, right: false });
  demo.dataset.ready = 'true';
}

resetBtn.addEventListener('click', reset);
window.addEventListener('resize', () => requestAnimationFrame(positionArrow));
reset();

// One gentle opening swap on first view so visitors notice inline alternatives immediately.
let stopPreview = () => {};
if (motion.matches && 'IntersectionObserver' in window) {
  let timer;
  stopPreview = () => {
    clearTimeout(timer);
    observer.disconnect();
  };
  const observer = new IntersectionObserver(
    ([entry]) => {
      clearTimeout(timer);
      if (entry.isIntersecting && entry.intersectionRatio >= 0.9) {
        timer = setTimeout(() => {
          stopPreview();
          if (!document.hidden && motion.matches && !dirty) choose(1, false);
        }, 1600);
      }
    },
    { threshold: 0.9 },
  );
  observer.observe(groups.sentence.button);
  for (const evt of ['pointerdown', 'focusin', 'click']) {
    demo.addEventListener(evt, stopPreview, { once: true });
  }
}
