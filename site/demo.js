const demo = document.querySelector('[data-workbench]');
const find = selector => demo.querySelector(selector);
const page = find('.workbench-page');
const panel = find('[data-alternatives]');
const rows = find('[data-rows]');
const input = find('.demo-add input');
const note = find('#demo-note');
const extra = find('[data-extra]');
const overflow = find('.demo-overflow');
const review = find('.demo-review');
const line = find('[data-line]');
const cuts = [...demo.querySelectorAll('[data-cut]')];
const proof = find('[data-proof]');
const motion = matchMedia('(prefers-reduced-motion: no-preference)');
const alternatives = {
  word: ['velvet', 'empty'],
  sentence: ['I stole my father’s camera.', 'The camera arrived in the mail.'],
  paragraph: ['In the last one, my mother sat there. She was younger than I am now.', 'The twelfth was a picture of me taking the first.'],
};
const prompts = {
  sentence: 'Try another opening',
  word: 'Try another word',
  paragraph: 'Try another ending',
};
const groups = {};
let scope;
let reading = false;

for (const [name, others] of Object.entries(alternatives)) {
  const button = find(`[data-group="${name}"]`);
  const text = button.querySelector('[data-text]');
  const dots = document.createElement('span');
  dots.className = 'demo-dots';
  dots.setAttribute('aria-hidden', 'true');
  button.append(dots);
  const original = [text.textContent, ...others];
  groups[name] = { button, text, dots, original };
  button.addEventListener('click', () => step(name, 1));
}

function showVersion(name) {
  const { button, text, dots, versions, index } = groups[name];
  text.textContent = versions[index];
  button.setAttribute('aria-label', `${versions[index]} Next ${name} version, ${index + 1} of ${versions.length}`);
  dots.replaceChildren(...versions.map((_, i) => {
    const dot = document.createElement('i');
    if (i === index) dot.className = 'on';
    return dot;
  }));
}

function showRows() {
  const group = groups[scope];
  for (const tab of demo.querySelectorAll('[data-scope]')) {
    tab.setAttribute('aria-pressed', String(tab.dataset.scope === scope));
  }
  for (const [name, item] of Object.entries(groups)) {
    item.button.classList.toggle('current', name === scope && !panel.hidden);
  }
  rows.replaceChildren(...group.versions.map((version, index) => {
    const row = document.createElement('button');
    row.type = 'button';
    row.textContent = version;
    row.addEventListener('click', () => choose(index));
    return row;
  }));
  input.value = group.draft;
  input.maxLength = scope === 'word' ? 24 : 120;
  find('.demo-add button').disabled = !input.value.trim();
  markRow();
}

function markRow() {
  const { index, versions } = groups[scope];
  [...rows.children].forEach((row, i) => row.setAttribute('aria-pressed', String(i === index)));
  const row = rows.children[index];
  if (!panel.hidden && rows.scrollHeight > rows.clientHeight) {
    const offset = row.getBoundingClientRect().top - rows.getBoundingClientRect().top;
    if (offset < 0 || offset + row.offsetHeight > rows.clientHeight) rows.scrollTop += offset;
  }
  find('[data-position]').textContent = `${index + 1} of ${versions.length}`;
}

function choose(index) {
  const group = groups[scope];
  if (index === group.index) return;
  group.index = index;
  showVersion(scope);
  markRow();
  updateCount();
  find('.demo-status').textContent = `Version ${index + 1}. ${group.versions[index]}`;
  if (motion.matches) {
    group.text.animate([{ opacity: 0.45, filter: 'blur(1.5px)' }, { opacity: 1, filter: 'none' }], 160);
  }
}

function step(name, delta) {
  if (name !== scope || panel.hidden) {
    scope = name;
    showPanel('versions');
  }
  const { index, versions } = groups[scope];
  choose((index + delta + versions.length) % versions.length);
}

for (const tab of demo.querySelectorAll('[data-scope]')) {
  tab.addEventListener('click', () => {
    scope = tab.dataset.scope;
    showRows();
    updatePrompt();
  });
}
for (const button of demo.querySelectorAll('[data-step]')) {
  button.addEventListener('click', () => step(scope, Number(button.dataset.step)));
}

input.addEventListener('input', () => {
  groups[scope].draft = input.value;
  find('.demo-add button').disabled = !input.value.trim();
});
input.form.addEventListener('submit', event => {
  event.preventDefault();
  const value = input.value.trim();
  if (!value) return;
  const group = groups[scope];
  if (!group.versions.includes(value)) group.versions.push(value);
  group.draft = '';
  showRows();
  choose(group.versions.indexOf(value));
  input.focus({ preventScroll: true });
});

// Count only the draft. Decorations, panel choices and the scratchpad are outside the text.
function updateCount() {
  const count = text => text.trim().split(/\s+/).filter(Boolean).length;
  const words = count(page.textContent.replace(/^\s*#\s*/, ''));
  const ghosted = [...page.querySelectorAll('.ghosted')].reduce((n, el) => n + count(el.textContent), 0);
  const active = words - ghosted;
  find('[data-words]').textContent = `${active} words in clean copy`;
  if (!review.hidden) {
    const proposed = cuts.filter(el => el.classList.contains('proposed'));
    const removed = proposed.reduce((n, el) => n + count(el.textContent), 0);
    find('[data-summary]').textContent = `Sample trim · ${active} → ${active - removed} words`;
    find('[data-accept]').disabled = !removed;
  }
}

function updatePrompt() {
  find('[data-prompt]').textContent = reading ? 'Read your draft'
    : !review.hidden ? 'You choose what goes'
    : !overflow.hidden ? 'Keep a spare line nearby'
    : prompts[scope];
}

function showPanel(mode) {
  const previous = demo.dataset.mode;
  reading = mode === 'read';
  demo.dataset.mode = mode;
  panel.hidden = mode !== 'versions';
  overflow.hidden = mode !== 'overflow';
  review.hidden = mode !== 'proof';
  find('.demo-tools').hidden = reading || !review.hidden;
  find('[data-overflow]').setAttribute('aria-pressed', String(!overflow.hidden));
  find('[data-read]').setAttribute('aria-pressed', String(reading));
  find('[data-read-label]').textContent = reading ? 'Edit' : 'Read';
  find('[data-read-label]').hidden = !review.hidden;
  find('[data-read]').disabled = !review.hidden;
  line.disabled = reading || !review.hidden;
  for (const group of Object.values(groups)) group.button.disabled = line.disabled;
  for (const cut of cuts) {
    cut.classList.toggle('proposed', !review.hidden);
    cut.disabled = reading || (review.hidden && !cut.classList.contains('ghosted'));
    cut.removeAttribute('aria-pressed');
    if (!cut.disabled) cut.setAttribute('aria-pressed', 'true');
  }
  proof.textContent = page.querySelector('[data-cut].ghosted') ? 'Revive cuts' : 'Proof trim';
  showRows();
  updatePrompt();
  updateCount();
  // On a phone, opening or closing the stacked panel can push the draft offscreen.
  if (previous && previous !== mode && matchMedia('(max-width: 760px)').matches) {
    find('.demo-editor').scrollIntoView({ block: 'nearest', behavior: 'instant' });
  }
}

function setGhost(on) {
  line.classList.toggle('ghosted', on);
  line.setAttribute('aria-pressed', String(on));
  find('[data-ghost] span').textContent = on ? 'Revive line' : 'Ghost line';
  updateCount();
}
for (const button of [line, find('[data-ghost]')]) {
  button.addEventListener('click', () => setGhost(!line.classList.contains('ghosted')));
}

find('[data-read]').addEventListener('click', () => showPanel(reading ? 'versions' : 'read'));

// A fixed set of sample cuts. No draft text goes to a model.
proof.addEventListener('click', () => {
  if (page.querySelector('[data-cut].ghosted')) {
    for (const cut of cuts) cut.classList.remove('ghosted');
    showPanel(demo.dataset.mode);
    return;
  }
  showPanel('proof');
  find('[data-accept]').focus({ preventScroll: true });
});
for (const cut of cuts) {
  cut.addEventListener('click', () => {
    if (review.hidden) {
      cut.classList.remove('ghosted');
      cut.disabled = true;
      if (!page.querySelector('[data-cut].ghosted')) proof.textContent = 'Proof trim';
    } else {
      cut.classList.toggle('proposed');
    }
    cut.setAttribute('aria-pressed', String(cut.classList.contains('proposed')));
    updateCount();
  });
}
function finishProof(accept) {
  if (accept) {
    for (const cut of cuts) {
      if (cut.classList.contains('proposed')) cut.classList.add('ghosted');
    }
  }
  showPanel('versions');
  proof.focus({ preventScroll: true });
}
find('[data-accept]').addEventListener('click', () => finishProof(true));
find('[data-cancel]').addEventListener('click', () => finishProof(false));

find('[data-overflow]').addEventListener('click', () => {
  showPanel(overflow.hidden ? 'overflow' : 'versions');
  if (!overflow.hidden) overflow.scrollIntoView({ block: 'nearest', behavior: 'instant' });
});
function updateOverflow() {
  extra.hidden = !extra.textContent;
  note.hidden = !extra.hidden;
  find('[data-moved]').hidden = extra.hidden;
  find('[data-move]').textContent = extra.hidden ? 'Add to draft' : 'Move back to Overflow';
  find('[data-move]').disabled = extra.hidden && !note.value.trim();
  updateCount();
}
note.addEventListener('input', updateOverflow);
find('[data-move]').addEventListener('click', () => {
  if (extra.hidden) {
    extra.textContent = note.value.trim();
    note.value = '';
  } else {
    note.value = extra.textContent;
    extra.textContent = '';
  }
  updateOverflow();
  overflow.scrollIntoView({ block: 'nearest', behavior: 'instant' });
});

document.addEventListener('keydown', event => {
  if (event.defaultPrevented || event.altKey || event.metaKey || event.ctrlKey || event.shiftKey) return;
  if (event.key === 'Escape' && demo.contains(event.target) && panel.hidden) {
    if (!review.hidden) finishProof(false);
    else {
      showPanel('versions');
      find('[data-read]').focus();
    }
    return;
  }
  if (reading || !review.hidden || event.target.matches('input, textarea, [contenteditable]')) return;
  if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
  if (!demo.contains(event.target) && event.target !== document.body) return;
  const target = event.target.closest('[data-group]') || find('[data-group]:hover');
  if (!target && !panel.contains(event.target)) return;
  event.preventDefault();
  stopPreview();
  step(target?.dataset.group || scope, event.key === 'ArrowLeft' ? -1 : 1);
});

function reset() {
  scope = 'sentence';
  for (const [name, group] of Object.entries(groups)) {
    group.versions = [...group.original];
    group.index = 0;
    group.draft = '';
    showVersion(name);
  }
  for (const cut of cuts) cut.classList.remove('ghosted');
  note.value = note.defaultValue;
  extra.textContent = '';
  updateOverflow();
  setGhost(false);
  showPanel('versions');
}
find('[data-reset]').addEventListener('click', reset);
reset();

// Demonstrate one swap, only while the visitor can see it and before they take over.
let stopPreview = () => {};
if (motion.matches && 'IntersectionObserver' in window) {
  let timer;
  stopPreview = () => {
    clearTimeout(timer);
    observer.disconnect();
  };
  const observer = new IntersectionObserver(([entry]) => {
    clearTimeout(timer);
    if (entry.isIntersecting && entry.intersectionRatio >= 0.99) {
      timer = setTimeout(() => {
        stopPreview();
        if (!document.hidden && motion.matches) choose(1);
      }, 1600);
    }
  }, { threshold: 0.99 });
  observer.observe(groups.sentence.button);
  for (const event of ['pointerdown', 'focusin', 'click']) {
    demo.addEventListener(event, stopPreview, { once: true });
  }
}
