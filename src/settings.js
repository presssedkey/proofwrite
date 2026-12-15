import { applyTheme } from './theme.js';

const tauri = globalThis.__TAURI__;
const invoke = tauri?.core?.invoke;
const listen = tauri?.event?.listen;
const currentWindow = tauri?.window?.getCurrentWindow?.();

// Title & Provider custom dropdown
const settingsTitle = document.getElementById('settings-title');
const providerPicker = document.getElementById('provider-picker');
const providerTrigger = document.getElementById('provider-trigger');
const providerTriggerDot = document.getElementById('provider-trigger-dot');
const providerTriggerName = document.getElementById('provider-trigger-name');
const providerMenu = document.getElementById('provider-menu');
const providerDetail = document.getElementById('provider-detail');
const providerDetailLinks = document.getElementById('provider-detail-links');
const editProviderBtn = document.getElementById('edit-provider-btn');
const removeKeyBtn = document.getElementById('remove-key-btn');

// Active panel
const activePanel = document.getElementById('active-panel');
const modelPicker = document.getElementById('model-picker');
const modelTrigger = document.getElementById('model-trigger');
const modelTriggerName = document.getElementById('model-trigger-name');
const modelMenu = document.getElementById('model-menu');
const modelInput = document.getElementById('model-input');
const modelDatalist = document.getElementById('model-datalist');
const testBtn = document.getElementById('test-btn');
const testNote = document.getElementById('test-note');

// Setup panel
const setupPanel = document.getElementById('setup-panel');
const setupCustomBlock = document.getElementById('setup-custom-block');
const customAddress = document.getElementById('custom-address');
const formatPicker = document.getElementById('format-picker');
const formatTrigger = document.getElementById('format-trigger');
const formatTriggerName = document.getElementById('format-trigger-name');
const formatMenu = document.getElementById('format-menu');
const setupBuiltinBlock = document.getElementById('setup-builtin-block');
const builtinTiersEl = document.getElementById('builtin-tiers');
const builtinProgressEl = document.getElementById('builtin-progress');
const builtinProgressBar = builtinProgressEl?.querySelector('.download-bar') ?? null;
const builtinProgressFill = document.getElementById('builtin-progress-fill');
const builtinProgressText = document.getElementById('builtin-progress-text');
const setupKeyBlock = document.getElementById('setup-key-block');
const setupKeyLabel = document.getElementById('setup-key-label');
const setupHelpLink = document.getElementById('setup-help-link');
const setupKey = document.getElementById('setup-key');
const setupNote = document.getElementById('setup-note');
const setupSubmitBtn = document.getElementById('setup-submit-btn');
const setupKeyToggleBtn = document.getElementById('setup-key-toggle-btn');
const setupCancelBtn = document.getElementById('setup-cancel-btn');
const setupDownloadLink = document.getElementById('setup-download-link');

// Footer
const soundToggle = document.getElementById('sound-toggle');
const omarchyThemeRow = document.getElementById('omarchy-theme-row');
const omarchyThemeToggle = document.getElementById('omarchy-theme-toggle');
const aboutBtn = document.getElementById('about-btn');

const LIVE_CLI_MODEL_PROVIDERS = new Set(['antigravity-cli', 'gemini-cli', 'grok-cli']);

let snapshot = null;
let selectedId = null;
let editingActive = false;
let showOpenRouterKey = false;
let loadingModels = false;
let modelsSerial = 0;
let menuOpen = false;
let focusedOptionIdx = -1;
let orderedOptionIds = [];

let modelMenuOpen = false;
let focusedModelIdx = -1;
let currentModelOptions = [];
let modelNavItems = [];
let firstOtherModelIdx = 0;
let currentModelId = '';
let showAllModels = false;

let formatMenuOpen = false;
let focusedFormatIdx = -1;
let selectedCustomFormat = '';
let selectedBuiltinTierId = '';
let builtinDownload = null;
let formatOptions = [
  { value: '', label: 'Automatic: OpenAI-style' },
  { value: 'openai', label: 'OpenAI-style' },
  { value: 'anthropic', label: 'Anthropic-style' },
];

function createTypeahead(getLabels, getCurrentIdx, onMatch) {
  let query = '';
  let timer = 0;

  function reset() {
    query = '';
    clearTimeout(timer);
    timer = 0;
  }

  function handle(e) {
    if (e.ctrlKey || e.metaKey || e.altKey || e.key.length !== 1) return false;
    if (e.key === ' ' && !query) return false;
    const labels = getLabels();
    if (!labels.length) return false;

    clearTimeout(timer);
    timer = setTimeout(reset, 600);

    const ch = e.key.toLowerCase();
    const repeated = query.length === 1 && query === ch;
    query = repeated ? ch : query + ch;

    const current = getCurrentIdx();
    const start = repeated ? (current + 1) % labels.length : 0;

    for (let offset = 0; offset < labels.length; offset += 1) {
      const idx = (start + offset) % labels.length;
      if (labels[idx].toLowerCase().startsWith(query)) {
        e.preventDefault();
        onMatch(idx);
        return true;
      }
    }
    for (let offset = 0; offset < labels.length; offset += 1) {
      const idx = (start + offset) % labels.length;
      if (labels[idx].toLowerCase().includes(query)) {
        e.preventDefault();
        onMatch(idx);
        return true;
      }
    }
    return false;
  }

  return { handle, reset };
}

function setNote(el, text, tone = '') {
  if (!text) {
    el.hidden = true;
    el.textContent = '';
    el.className = 'test-note';
    return;
  }
  el.hidden = false;
  el.textContent = text;
  el.className = `test-note${tone ? ` is-${tone}` : ''}`;
}

function providerById(id) {
  return (snapshot?.providers ?? []).find((p) => p.id === id) ?? null;
}

function fallbackReadyId() {
  if (!snapshot) return null;
  const eff = providerById(snapshot.effectiveProvider);
  if (eff?.ready) return eff.id;
  const { ready } = sortedProviders();
  return ready[0]?.id ?? null;
}

function returnToReadyProvider() {
  const readyId = fallbackReadyId();
  if (!readyId) return false;
  selectedId = readyId;
  editingActive = false;
  setupKey.value = '';
  setNote(setupNote, '');
  setNote(testNote, '');
  render();
  return true;
}

function setupBucket(p) {
  if (p.id === 'builtin') return 0;
  if (p.id === 'openrouter') return 1;
  if (p.group === 'subscription') return 2;
  if (p.id === 'custom') return 5;
  if (p.group === 'local') return 4;
  return 3;
}

function sortedProviders() {
  const byName = (a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base' });
  const all = snapshot?.providers ?? [];
  const ready = all.filter((p) => p.ready).sort(byName);
  const inactive = all
    .filter((p) => !p.ready && !(p.group === 'subscription' && !p.installed))
    .sort((a, b) => setupBucket(a) - setupBucket(b) || byName(a, b));
  return { ready, inactive };
}

function setupHintFor(p) {
  if (p.id === 'builtin') return 'offline';
  if (p.group === 'subscription') return 'CLI login';
  if (p.id === 'openrouter') return 'browser sign-in';
  if (p.id === 'custom') return 'custom URL';
  if (p.group === 'local') return 'local';
  return 'API key';
}

function builtinInfo() {
  return snapshot?.builtin ?? null;
}

function builtinTiers() {
  return builtinInfo()?.tiers ?? [];
}

function isBuiltinDownloading() {
  return Boolean(
    builtinDownload &&
      (builtinDownload.stage === 'downloading' || builtinDownload.stage === 'verifying'),
  );
}

function formatBytes(bytes) {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 MB';
  if (bytes < 100_000_000) return `${Math.round(bytes / 1_000_000)} MB`;
  return `${(bytes / 1_000_000_000).toFixed(1)} GB`;
}

function ensureSelectedBuiltinTier({ preferUninstalled = false } = {}) {
  const tiers = builtinTiers();
  if (!tiers.length) return null;
  if (selectedBuiltinTierId && tiers.some((t) => t.id === selectedBuiltinTierId)) {
    return tiers.find((t) => t.id === selectedBuiltinTierId);
  }
  const info = builtinInfo();
  if (info?.activeDownloadId && tiers.some((t) => t.id === info.activeDownloadId)) {
    selectedBuiltinTierId = info.activeDownloadId;
    return tiers.find((t) => t.id === selectedBuiltinTierId);
  }
  if (preferUninstalled) {
    const missing = tiers.find((t) => !t.installed);
    if (missing) {
      selectedBuiltinTierId = missing.id;
      return missing;
    }
  }
  const rec = tiers.find((t) => t.id === info?.recommendedTierId) ?? tiers[0];
  selectedBuiltinTierId = rec.id;
  return rec;
}

function renderBuiltinProgress() {
  const active = isBuiltinDownloading();
  builtinProgressEl.hidden = !active;
  if (!active || !builtinDownload) return;

  const tier = builtinTiers().find((t) => t.id === builtinDownload.modelId);
  const label = tier?.name ?? 'model';
  if (builtinDownload.stage === 'verifying') {
    builtinProgressFill.style.width = '100%';
    builtinProgressBar?.setAttribute('aria-valuenow', '100');
    builtinProgressText.textContent = `Verifying ${label}…`;
    return;
  }

  const total = builtinDownload.totalBytes || tier?.sizeBytes || 1;
  const done = Math.min(builtinDownload.downloadedBytes || 0, total);
  const pct = Math.max(0, Math.min(100, Math.round((done / total) * 100)));
  builtinProgressFill.style.width = `${pct}%`;
  builtinProgressBar?.setAttribute('aria-valuenow', String(pct));
  builtinProgressText.textContent = `Downloading ${label}… ${pct}% (${formatBytes(done)} / ${formatBytes(total)})`;
}

function renderBuiltinSetup() {
  const tiers = builtinTiers();
  const chosen = ensureSelectedBuiltinTier({ preferUninstalled: editingActive });
  const busy = isBuiltinDownloading();
  const nodes = tiers.map((tier) => {
    const selected = chosen?.id === tier.id;
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.role = 'radio';
    btn.className = `tier-card${selected ? ' is-selected' : ''}`;
    btn.setAttribute('aria-checked', String(selected));
    btn.disabled = busy;

    const head = document.createElement('span');
    head.className = 'tier-head';

    const left = document.createElement('span');
    left.className = 'tier-head-left';
    const radio = document.createElement('span');
    radio.className = 'tier-radio';
    radio.setAttribute('aria-hidden', 'true');
    const name = document.createElement('span');
    name.className = 'tier-name';
    name.textContent = tier.name;
    const model = document.createElement('span');
    model.className = 'tier-model';
    model.textContent = tier.modelName;
    left.append(radio, name, model);

    const size = document.createElement('span');
    size.className = `tier-size${tier.installed ? ' is-installed' : ''}`;
    size.textContent = tier.installed ? 'Installed' : tier.sizeLabel;
    head.append(left, size);

    const meta = document.createElement('span');
    meta.className = 'tier-meta';
    meta.append(document.createTextNode(tier.tagline));
    if (tier.fitNote) {
      meta.append(document.createTextNode(' · '));
      const fit = document.createElement('span');
      fit.className = `tier-fit${tier.recommended ? ' is-recommended' : ''}`;
      fit.textContent = tier.fitNote;
      meta.append(fit);
    }

    btn.append(head, meta);
    btn.addEventListener('click', () => {
      if (isBuiltinDownloading()) return;
      selectedBuiltinTierId = tier.id;
      setNote(setupNote, '');
      render();
    });
    return btn;
  });

  builtinTiersEl.replaceChildren(...nodes);
  renderBuiltinProgress();
}

function cleanModelLabel(m) {
  return (m.label || m.id).replace(/\s*\(recommended\)\s*$/i, '');
}

function makeModelOptionEl(m, idx) {
  const btn = document.createElement('button');
  btn.type = 'button';
  btn.role = 'option';
  btn.dataset.id = m.id;
  btn.dataset.idx = String(idx);
  const isSelected = m.id === currentModelId;
  btn.className = `picker-option is-ready${isSelected ? ' is-selected' : ''}`;
  btn.setAttribute('aria-selected', String(isSelected));

  const left = document.createElement('span');
  left.className = 'picker-option-left';
  const dot = document.createElement('span');
  dot.className = 'model-dot';
  dot.setAttribute('aria-hidden', 'true');
  const name = document.createElement('span');
  name.className = 'picker-option-name';
  name.textContent = cleanModelLabel(m);
  left.append(dot, name);
  btn.append(left);

  btn.addEventListener('click', () => {
    closeModelMenu();
    void saveModel(m.id);
  });
  return btn;
}

function renderModelMenu() {
  const provider = providerById(selectedId);
  const isLocalOrCustom = provider?.group === 'local' || provider?.id === 'custom';

  const sentinels = [];
  const goodForWriting = [];
  const others = [];

  for (const m of currentModelOptions) {
    if (m.id === 'default' || m.id === 'auto') {
      sentinels.push(m);
    } else if (m.recommended) {
      goodForWriting.push(m);
    } else {
      others.push(m);
    }
  }

  const canFilter = !isLocalOrCustom && goodForWriting.length > 0 && others.length > 0;
  const nodes = [];
  const nav = [];
  firstOtherModelIdx = sentinels.length + goodForWriting.length;

  const pushItems = (items) => {
    for (const m of items) {
      const idx = nav.length;
      nav.push({ type: 'model', model: m, label: cleanModelLabel(m) });
      nodes.push(makeModelOptionEl(m, idx));
    }
  };

  if (canFilter && !showAllModels) {
    // Show curated writing models by default (plus sentinels and the active selection if outside).
    const compact = [...sentinels, ...goodForWriting];
    const selectedOther = others.find((m) => m.id === currentModelId);
    if (selectedOther) compact.push(selectedOther);
    pushItems(compact);

    const hiddenCount = others.length - (selectedOther ? 1 : 0);
    if (hiddenCount > 0) {
      const hr = document.createElement('hr');
      hr.className = 'picker-divider';
      nodes.push(hr);

      const moreIdx = nav.length;
      nav.push({ type: 'more', label: 'Show all models' });
      const moreBtn = document.createElement('button');
      moreBtn.type = 'button';
      moreBtn.className = 'picker-more';
      moreBtn.dataset.idx = String(moreIdx);
      const label = document.createElement('span');
      label.textContent = 'Show all models';
      const count = document.createElement('span');
      count.textContent = String(currentModelOptions.length);
      moreBtn.append(label, count);
      moreBtn.addEventListener('click', (e) => {
        e.stopPropagation();
        expandAllModels({ focusFirstOther: false });
      });
      nodes.push(moreBtn);
    }
  } else if (canFilter && showAllModels) {
    if (sentinels.length) {
      pushItems(sentinels);
      const hr = document.createElement('hr');
      hr.className = 'picker-divider';
      nodes.push(hr);
    }
    const recLabel = document.createElement('div');
    recLabel.className = 'picker-group-label';
    recLabel.textContent = 'Good for writing';
    nodes.push(recLabel);
    pushItems(goodForWriting);

    const hr = document.createElement('hr');
    hr.className = 'picker-divider';
    nodes.push(hr);

    const otherLabel = document.createElement('div');
    otherLabel.className = 'picker-group-label';
    otherLabel.textContent = 'Other models';
    nodes.push(otherLabel);
    pushItems(others);
  } else {
    pushItems(currentModelOptions);
  }

  modelNavItems = nav;
  modelMenu.replaceChildren(...nodes);
}

function expandAllModels({ focusFirstOther = false } = {}) {
  showAllModels = true;
  renderModelMenu();
  if (focusFirstOther && firstOtherModelIdx < modelNavItems.length) {
    focusedModelIdx = firstOtherModelIdx;
  } else {
    focusedModelIdx = Math.max(
      0,
      modelNavItems.findIndex((item) => item.type === 'model' && item.model.id === currentModelId),
    );
  }
  syncModelFocus();
  modelTrigger.focus();
}

function syncModelFocus({ scroll = true } = {}) {
  const options = modelMenu.querySelectorAll('.picker-option, .picker-more');
  options.forEach((opt, i) => {
    const focused = i === focusedModelIdx;
    opt.classList.toggle('is-focused', focused);
    if (focused && scroll) opt.scrollIntoView({ block: 'nearest' });
  });
}

function openModelMenu() {
  if (loadingModels || !currentModelOptions.length) return;
  closeMenu();
  closeFormatMenu();
  showAllModels = false;
  modelMenuOpen = true;
  modelPicker.classList.add('is-open');
  modelTrigger.setAttribute('aria-expanded', 'true');
  modelTrigger.focus();
  renderModelMenu();
  modelMenu.hidden = false;
  focusedModelIdx = Math.max(
    0,
    modelNavItems.findIndex((item) => item.type === 'model' && item.model.id === currentModelId),
  );
  syncModelFocus();
}

function closeModelMenu() {
  if (!modelMenuOpen) return;
  modelMenuOpen = false;
  showAllModels = false;
  modelTypeahead.reset();
  modelPicker.classList.remove('is-open');
  modelTrigger.setAttribute('aria-expanded', 'false');
  modelMenu.hidden = true;
  focusedModelIdx = -1;
}

function renderModels(provider, options) {
  const isCustom = provider.id === 'custom';
  const selected = provider.selectedModel || '';
  const list = options?.length ? options : provider.models || [];

  if (loadingModels) {
    closeModelMenu();
    modelInput.hidden = true;
    modelPicker.hidden = false;
    modelTrigger.disabled = true;
    modelTriggerName.textContent = 'Loading models…';
    currentModelOptions = [];
    currentModelId = '';
    return;
  }

  modelTrigger.disabled = false;
  modelInput.disabled = false;

  if (isCustom || list.length === 0) {
    closeModelMenu();
    modelPicker.hidden = true;
    modelInput.hidden = false;
    if (document.activeElement !== modelInput) modelInput.value = selected;
    modelInput.placeholder = isCustom ? 'glm-5.3' : 'Enter a model';
    modelDatalist.replaceChildren(
      ...list.map((m) => {
        const opt = document.createElement('option');
        opt.value = m.id;
        return opt;
      }),
    );
    return;
  }

  modelInput.hidden = true;
  modelPicker.hidden = false;
  const all = [...list];
  if (selected && !all.some((m) => m.id === selected)) {
    all.unshift({ id: selected, label: selected, recommended: false });
  }
  currentModelOptions = all;
  currentModelId = selected || all[0].id;
  const activeOpt = all.find((m) => m.id === currentModelId) ?? all[0];
  modelTriggerName.textContent = cleanModelLabel(activeOpt);
  if (modelMenuOpen) renderModelMenu();
}

function makeOptionEl(p, idx) {
  const btn = document.createElement('button');
  btn.type = 'button';
  btn.role = 'option';
  btn.dataset.id = p.id;
  btn.dataset.idx = String(idx);
  const isSelected = p.id === selectedId;
  btn.className = `picker-option${p.ready ? ' is-ready' : ''}${isSelected ? ' is-selected' : ''}`;
  btn.setAttribute('aria-selected', String(isSelected));

  const left = document.createElement('span');
  left.className = 'picker-option-left';
  const dot = document.createElement('span');
  dot.className = `status-dot${p.ready ? ' is-ready' : ''}`;
  dot.setAttribute('aria-hidden', 'true');
  const name = document.createElement('span');
  name.className = 'picker-option-name';
  name.textContent = p.name;
  left.append(dot, name);

  const meta = document.createElement('span');
  if (p.ready) {
    meta.className = 'picker-option-meta is-ready';
    meta.textContent = p.statusText || 'ready';
  } else {
    meta.className = 'picker-option-meta';
    meta.textContent = setupHintFor(p);
  }

  btn.append(left, meta);
  btn.addEventListener('click', () => {
    closeMenu();
    void handleSelectProvider(p.id);
  });
  return btn;
}

function renderProviderMenu() {
  const { ready, inactive } = sortedProviders();
  const nodes = [];
  orderedOptionIds = [];

  if (ready.length) {
    const label = document.createElement('div');
    label.className = 'picker-group-label';
    label.textContent = 'Ready';
    nodes.push(label);
    for (const p of ready) {
      const idx = orderedOptionIds.length;
      orderedOptionIds.push(p.id);
      nodes.push(makeOptionEl(p, idx));
    }
  }

  if (ready.length && inactive.length) {
    const hr = document.createElement('hr');
    hr.className = 'picker-divider';
    nodes.push(hr);
  }

  if (inactive.length) {
    const label = document.createElement('div');
    label.className = 'picker-group-label';
    label.textContent = 'Set up';
    nodes.push(label);
    for (const p of inactive) {
      const idx = orderedOptionIds.length;
      orderedOptionIds.push(p.id);
      nodes.push(makeOptionEl(p, idx));
    }
  }

  providerMenu.replaceChildren(...nodes);
}

function syncOptionFocus({ scroll = true } = {}) {
  const options = providerMenu.querySelectorAll('.picker-option');
  options.forEach((opt, i) => {
    const focused = i === focusedOptionIdx;
    opt.classList.toggle('is-focused', focused);
    if (focused && scroll) opt.scrollIntoView({ block: 'nearest' });
  });
}

function openMenu() {
  if (!snapshot) return;
  closeModelMenu();
  closeFormatMenu();
  menuOpen = true;
  providerPicker.classList.add('is-open');
  providerTrigger.setAttribute('aria-expanded', 'true');
  providerTrigger.focus();
  renderProviderMenu();
  providerMenu.hidden = false;
  focusedOptionIdx = Math.max(0, orderedOptionIds.indexOf(selectedId));
  syncOptionFocus();
}

function closeMenu() {
  if (!menuOpen) return;
  menuOpen = false;
  providerTypeahead.reset();
  providerPicker.classList.remove('is-open');
  providerTrigger.setAttribute('aria-expanded', 'false');
  providerMenu.hidden = true;
  focusedOptionIdx = -1;
}

function renderFormatMenu() {
  const nodes = formatOptions.map((opt, idx) => {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.role = 'option';
    btn.dataset.value = opt.value;
    btn.dataset.idx = String(idx);
    const isSelected = opt.value === selectedCustomFormat;
    btn.className = `picker-option is-ready${isSelected ? ' is-selected' : ''}`;
    btn.setAttribute('aria-selected', String(isSelected));

    const left = document.createElement('span');
    left.className = 'picker-option-left';
    const dot = document.createElement('span');
    dot.className = 'model-dot';
    dot.setAttribute('aria-hidden', 'true');
    const name = document.createElement('span');
    name.className = 'picker-option-name';
    name.textContent = opt.label;
    left.append(dot, name);
    btn.append(left);

    btn.addEventListener('click', () => {
      selectedCustomFormat = opt.value;
      formatTriggerName.textContent = opt.label;
      closeFormatMenu();
    });
    return btn;
  });
  formatMenu.replaceChildren(...nodes);
}

function syncFormatFocus({ scroll = true } = {}) {
  const options = formatMenu.querySelectorAll('.picker-option');
  options.forEach((opt, i) => {
    const focused = i === focusedFormatIdx;
    opt.classList.toggle('is-focused', focused);
    if (focused && scroll) opt.scrollIntoView({ block: 'nearest' });
  });
}

function openFormatMenu() {
  closeMenu();
  closeModelMenu();
  formatMenuOpen = true;
  formatPicker.classList.add('is-open');
  formatTrigger.setAttribute('aria-expanded', 'true');
  formatTrigger.focus();
  renderFormatMenu();
  formatMenu.hidden = false;
  focusedFormatIdx = Math.max(
    0,
    formatOptions.findIndex((o) => o.value === selectedCustomFormat),
  );
  syncFormatFocus();
}

function closeFormatMenu() {
  if (!formatMenuOpen) return;
  formatMenuOpen = false;
  formatTypeahead.reset();
  formatPicker.classList.remove('is-open');
  formatTrigger.setAttribute('aria-expanded', 'false');
  formatMenu.hidden = true;
  focusedFormatIdx = -1;
}

function syncSetupSubmitState(p) {
  if (!p) return;
  if (p.id === 'builtin') {
    const info = builtinInfo();
    const tier = ensureSelectedBuiltinTier({ preferUninstalled: editingActive });
    if (isBuiltinDownloading()) {
      setupSubmitBtn.disabled = true;
      setupSubmitBtn.textContent =
        builtinDownload?.stage === 'verifying' ? 'Verifying…' : 'Downloading…';
    } else if (!info?.runtimeAvailable) {
      setupSubmitBtn.disabled = true;
      setupSubmitBtn.textContent = 'Unavailable in dev build';
    } else if (tier?.installed) {
      setupSubmitBtn.disabled = false;
      setupSubmitBtn.textContent = `Use ${tier.name}`;
    } else if (tier?.partialBytes > 0) {
      setupSubmitBtn.disabled = false;
      setupSubmitBtn.textContent = `Resume download (${tier.sizeLabel})`;
    } else if (tier) {
      setupSubmitBtn.disabled = false;
      setupSubmitBtn.textContent = `Download & use (${tier.sizeLabel})`;
    } else {
      setupSubmitBtn.disabled = true;
      setupSubmitBtn.textContent = 'Download';
    }
  } else if (p.id === 'openrouter') {
    setupSubmitBtn.disabled = false;
    setupSubmitBtn.textContent =
      showOpenRouterKey && setupKey.value.trim()
        ? 'Save key'
        : p.ready
          ? 'Reconnect OpenRouter'
          : 'Sign in with OpenRouter';
  } else if (p.group === 'api' && p.id !== 'custom') {
    setupSubmitBtn.disabled = !setupKey.value.trim();
  } else {
    setupSubmitBtn.disabled = false;
  }
}

function renderSetupPanel(p) {
  const isBuiltin = p.id === 'builtin';
  const isCustom = p.id === 'custom';
  const isOpenRouter = p.id === 'openrouter';
  const isApiKey = p.group === 'api' || p.group === 'custom';
  const isLocal = p.group === 'local' && !isBuiltin;
  const isCli = p.group === 'subscription';

  setupBuiltinBlock.hidden = !isBuiltin;
  setupCustomBlock.hidden = !isCustom;
  setupKeyBlock.hidden = !(isApiKey || (isOpenRouter && showOpenRouterKey));
  setupKeyToggleBtn.hidden = !(isOpenRouter && !showOpenRouterKey);
  setupCancelBtn.hidden = !((isBuiltin && isBuiltinDownloading()) || editingActive || Boolean(fallbackReadyId()));
  setupCancelBtn.textContent = isBuiltin && isBuiltinDownloading() ? 'Cancel' : 'Nevermind';

  if (isBuiltin) {
    setupHelpLink.hidden = true;
    setupDownloadLink.hidden = true;
    renderBuiltinSetup();
  } else if (isOpenRouter) {
    setupKeyLabel.textContent = 'API key';
    setupKey.placeholder = p.hasSavedKey ? 'Paste a new key' : 'Paste your OpenRouter key';
    setupHelpLink.hidden = false;
    setupHelpLink.dataset.url = p.keyHelpUrl || 'https://openrouter.ai/keys';
    setupDownloadLink.hidden = true;
  } else if (isCustom) {
    if (document.activeElement !== customAddress) customAddress.value = snapshot.customAddress || '';
    customAddress.placeholder = snapshot.customAddressPlaceholder || 'https://gw.lunaroute.com/v1';
    formatOptions[0].label = snapshot.customAutomaticFormatTitle || 'Automatic: OpenAI-style';
    selectedCustomFormat = snapshot.customFormat || '';
    const activeFmt = formatOptions.find((o) => o.value === selectedCustomFormat) ?? formatOptions[0];
    formatTriggerName.textContent = activeFmt.label;
    if (formatMenuOpen) renderFormatMenu();
    setupKeyLabel.textContent = 'API key';
    setupKey.placeholder = 'Optional for local addresses';
    setupHelpLink.hidden = true;
    setupSubmitBtn.textContent = 'Connect';
    setupDownloadLink.hidden = true;
  } else if (isApiKey) {
    setupKeyLabel.textContent = 'API key';
    setupKey.placeholder = p.hasSavedKey ? 'Paste a new key' : 'Paste key';
    if (p.keyHelpUrl) {
      setupHelpLink.hidden = false;
      setupHelpLink.dataset.url = p.keyHelpUrl;
    } else {
      setupHelpLink.hidden = true;
    }
    setupSubmitBtn.textContent = 'Connect';
    setupDownloadLink.hidden = true;
  } else if (isLocal) {
    setupSubmitBtn.textContent = 'Check again';
    if (p.keyHelpUrl) {
      setupDownloadLink.hidden = false;
      setupDownloadLink.dataset.url = p.keyHelpUrl;
      setupDownloadLink.textContent = p.installed ? 'Browse models ↗' : `Download ${p.name} ↗`;
    } else {
      setupDownloadLink.hidden = true;
    }
  } else if (isCli) {
    setupSubmitBtn.textContent = 'Check again';
    setupDownloadLink.hidden = true;
  }

  syncSetupSubmitState(p);
}

function render() {
  if (!snapshot) return;

  soundToggle.checked = Boolean(snapshot.sound);
  if (omarchyThemeRow && omarchyThemeToggle) {
    const showOmarchy = Boolean(snapshot.omarchyAvailable);
    omarchyThemeRow.hidden = !showOmarchy;
    omarchyThemeToggle.checked = Boolean(snapshot.omarchyTheme);
  }

  const { ready, inactive } = sortedProviders();
  if (!selectedId || !providerById(selectedId)) {
    const eff = providerById(snapshot.effectiveProvider);
    selectedId = eff?.ready
      ? eff.id
      : ready[0]?.id ?? inactive[0]?.id ?? snapshot.providers[0]?.id ?? null;
  }

  const p = providerById(selectedId);
  if (!p) return;

  const showSetup = !p.ready || editingActive;
  settingsTitle.textContent = showSetup ? 'Connect an AI' : 'Proofwriting with';

  providerTriggerDot.className = `status-dot${p.ready ? ' is-ready' : ''}`;
  providerTriggerName.textContent = p.name;

  if (p.id === 'openrouter' && !p.ready) {
    providerDetail.textContent = 'One click in your browser — no keys to copy.';
  } else {
    providerDetail.textContent = p.detail;
  }

  const canEdit =
    p.ready &&
    !editingActive &&
    (p.group === 'api' || p.group === 'custom' || p.id === 'openrouter' || p.id === 'builtin');
  editProviderBtn.hidden = !canEdit;
  editProviderBtn.textContent =
    p.id === 'custom' ? 'Edit' : p.id === 'builtin' ? 'Other size' : 'Change key';
  removeKeyBtn.hidden = !(p.ready && !editingActive && (p.hasSavedKey || p.id === 'builtin'));
  providerDetailLinks.hidden = editProviderBtn.hidden && removeKeyBtn.hidden;

  activePanel.hidden = showSetup;
  setupPanel.hidden = !showSetup;

  if (showSetup) {
    renderSetupPanel(p);
  } else {
    renderModels(p, p.models);
    testBtn.disabled = loadingModels;
  }

  if (menuOpen) renderProviderMenu();
}

async function loadSnapshot({ initial = false, reloadModels = false } = {}) {
  if (!invoke) return;
  try {
    snapshot = await invoke('settings_snapshot');
    if (initial) {
      const eff = providerById(snapshot.effectiveProvider);
      const { ready, inactive } = sortedProviders();
      selectedId = eff?.ready ? eff.id : ready[0]?.id ?? inactive[0]?.id ?? null;
    }
    render();
    if (reloadModels) void refreshModelsForSelected();
    if (initial) {
      // Quietly refresh probes in the background so newly signed-in CLIs or local servers appear.
      void invoke('settings_refresh_providers')
        .then((fresh) => {
          snapshot = fresh;
          render();
        })
        .catch(() => {});
    }
  } catch (err) {
    setNote(testNote, String(err), 'error');
  }
}

async function refreshModelsForSelected() {
  const p = providerById(selectedId);
  if (!invoke || !p || !p.ready || editingActive) return;

  const fetchesLive = p.group !== 'subscription' && p.group !== 'local';
  if (!fetchesLive) {
    loadingModels = false;
    render();
    return;
  }

  modelsSerial += 1;
  const mine = modelsSerial;
  try {
    const models = await invoke('ai_list_models_for', { provider: p.id });
    if (mine !== modelsSerial) return;
    loadingModels = false;
    const current = providerById(selectedId);
    if (current?.id === p.id && current.ready && !editingActive) {
      current.models = models;
      render();
    }
  } catch {
    if (mine !== modelsSerial) return;
    loadingModels = false;
    render();
  }
}

async function handleSelectProvider(id) {
  const target = providerById(id);
  if (!target) return;
  if (id === selectedId && !editingActive && target.ready && !loadingModels) return;

  selectedId = id;
  editingActive = false;
  showOpenRouterKey = false;
  setupKey.value = '';
  setNote(testNote, '');
  setNote(setupNote, '');

  if (!target.ready) {
    loadingModels = false;
    render();
    if (!setupKeyBlock.hidden && target.id !== 'openrouter' && target.id !== 'custom') {
      setupKey.focus();
    } else if (!setupCustomBlock.hidden) {
      customAddress.focus();
    }
    return;
  }

  // Active provider selected: disable Model dropdown while switching and loading its models.
  loadingModels = true;
  render();

  modelsSerial += 1;
  const mine = modelsSerial;
  try {
    snapshot = await invoke('settings_select_provider', { provider: id });
    if (mine !== modelsSerial) return;
    const updated = providerById(id);
    const needsLiveFetch =
      updated &&
      updated.group !== 'subscription' &&
      updated.group !== 'local';
    if (needsLiveFetch || (updated && updated.models.length === 0 && LIVE_CLI_MODEL_PROVIDERS.has(id))) {
      try {
        const models = await invoke('ai_list_models_for', { provider: id });
        if (mine !== modelsSerial) return;
        updated.models = models;
      } catch {
        // Fall back to snapshot models if live list fails.
      }
    }
  } catch (err) {
    if (mine === modelsSerial) setNote(testNote, String(err), 'error');
  } finally {
    if (mine === modelsSerial) {
      loadingModels = false;
      render();
    }
  }
}

async function submitSetup() {
  const p = providerById(selectedId);
  if (!invoke || !p) return;

  setupSubmitBtn.disabled = true;
  setNote(setupNote, '');

  try {
    if (p.id === 'builtin') {
      const tier = ensureSelectedBuiltinTier({ preferUninstalled: editingActive });
      if (!tier) return;
      if (tier.installed) {
        snapshot = await invoke('settings_save_provider_model', {
          provider: 'builtin',
          model: tier.id,
        });
        snapshot = await invoke('settings_select_provider', { provider: 'builtin' });
        editingActive = false;
        setNote(setupNote, '');
        render();
        return;
      }

      builtinDownload = {
        modelId: tier.id,
        stage: 'downloading',
        downloadedBytes: tier.partialBytes || 0,
        totalBytes: tier.sizeBytes,
        message: null,
      };
      render();
      try {
        snapshot = await invoke('settings_download_local_model', { modelId: tier.id });
        builtinDownload = null;
        editingActive = false;
        setNote(setupNote, '');
        render();
      } catch (err) {
        builtinDownload = null;
        const msg = String(err);
        try {
          snapshot = await invoke('settings_snapshot');
        } catch {
          // keep previous snapshot
        }
        render();
        if (msg.toLowerCase().includes('cancelled')) {
          setNote(setupNote, 'Download paused — you can resume anytime.');
        } else {
          setNote(setupNote, msg, 'error');
        }
      }
      return;
    }

    if (p.id === 'openrouter') {
      const typed = setupKey.value.trim();
      if (typed) {
        snapshot = await invoke('settings_save_provider_key', { provider: 'openrouter', key: typed });
        setupKey.value = '';
      } else {
        setNote(setupNote, 'Opening OpenRouter in your browser…');
        snapshot = await invoke('settings_connect_openrouter');
      }
      editingActive = false;
      setNote(setupNote, '');
      loadingModels = true;
      render();
      await refreshModelsForSelected();
      return;
    }

    if (p.id === 'custom') {
      snapshot = await invoke('settings_save_custom', {
        address: customAddress.value,
        format: selectedCustomFormat,
      });
      const typed = setupKey.value.trim();
      if (typed) {
        snapshot = await invoke('settings_save_provider_key', { provider: 'custom', key: typed });
        setupKey.value = '';
      }
      const updated = providerById('custom');
      if (updated?.ready) {
        snapshot = await invoke('settings_select_provider', { provider: 'custom' });
        editingActive = false;
        loadingModels = true;
        render();
        await refreshModelsForSelected();
      } else {
        setNote(setupNote, 'Enter a local address or paste a key.', 'error');
      }
      return;
    }

    if (p.group === 'api') {
      const typed = setupKey.value.trim();
      if (!typed) {
        setNote(setupNote, 'Paste a key first.', 'error');
        setupKey.focus();
        return;
      }
      snapshot = await invoke('settings_save_provider_key', { provider: p.id, key: typed });
      setupKey.value = '';
      editingActive = false;
      loadingModels = true;
      render();
      await refreshModelsForSelected();
      return;
    }

    // CLI or Local: re-check fresh and activate if ready.
    snapshot = await invoke('settings_refresh_providers');
    const refreshed = providerById(p.id);
    if (refreshed?.ready) {
      await handleSelectProvider(p.id);
    } else {
      render();
      setNote(setupNote, 'Not ready yet.');
    }
  } catch (err) {
    setNote(setupNote, String(err), 'error');
  } finally {
    setupSubmitBtn.disabled = false;
  }
}

async function saveModel(value) {
  const p = providerById(selectedId);
  if (!invoke || !p || !p.ready) return;
  try {
    snapshot = await invoke('settings_save_provider_model', { provider: p.id, model: value });
    render();
  } catch (err) {
    setNote(testNote, String(err), 'error');
  }
}

async function removeSavedKey() {
  const p = providerById(selectedId);
  if (!invoke || !p) return;
  setNote(testNote, '');
  try {
    if (p.id === 'builtin') {
      const modelId = p.selectedModel || currentModelId;
      if (!modelId) return;
      snapshot = await invoke('settings_delete_local_model', { modelId });
      selectedBuiltinTierId = '';
      editingActive = false;
      const readyId = fallbackReadyId();
      if (readyId && !providerById(selectedId)?.ready) {
        selectedId = readyId;
      }
      render();
      if (providerById(selectedId)?.ready) {
        void refreshModelsForSelected();
      }
      return;
    }
    snapshot = await invoke('settings_save_provider_key', { provider: p.id, key: null });
    editingActive = false;
    const readyId = fallbackReadyId();
    if (readyId && !providerById(selectedId)?.ready) {
      selectedId = readyId;
    }
    render();
    if (providerById(selectedId)?.ready) {
      void refreshModelsForSelected();
    }
  } catch (err) {
    setNote(testNote, `Could not remove key: ${err}`, 'error');
  }
}

async function testConnection() {
  if (!invoke) return;
  testBtn.disabled = true;
  setNote(testNote, 'Asking…');
  try {
    const report = await invoke('ai_test_connection');
    const ok = typeof report === 'string' && report.startsWith('Connected:');
    setNote(testNote, report, ok ? 'ok' : 'error');
  } catch (err) {
    setNote(testNote, String(err), 'error');
  } finally {
    testBtn.disabled = false;
  }
}

// Dropdown interactions
const providerTypeahead = createTypeahead(
  () => orderedOptionIds.map((id) => providerById(id)?.name ?? id),
  () => focusedOptionIdx,
  (idx) => {
    focusedOptionIdx = idx;
    syncOptionFocus();
  },
);
const modelTypeahead = createTypeahead(
  () => modelNavItems.map((item) => item.label),
  () => focusedModelIdx,
  (idx) => {
    focusedModelIdx = idx;
    syncModelFocus();
  },
);
const formatTypeahead = createTypeahead(
  () => formatOptions.map((opt) => opt.label),
  () => focusedFormatIdx,
  (idx) => {
    focusedFormatIdx = idx;
    syncFormatFocus();
  },
);

providerMenu.addEventListener('mousemove', (e) => {
  const opt = e.target.closest('.picker-option');
  if (!opt) return;
  const idx = Number(opt.dataset.idx);
  if (Number.isInteger(idx) && idx !== focusedOptionIdx) {
    focusedOptionIdx = idx;
    syncOptionFocus({ scroll: false });
  }
});

modelMenu.addEventListener('mousemove', (e) => {
  const opt = e.target.closest('.picker-option, .picker-more');
  if (!opt) return;
  const idx = Number(opt.dataset.idx);
  if (Number.isInteger(idx) && idx !== focusedModelIdx) {
    focusedModelIdx = idx;
    syncModelFocus({ scroll: false });
  }
});

formatMenu.addEventListener('mousemove', (e) => {
  const opt = e.target.closest('.picker-option');
  if (!opt) return;
  const idx = Number(opt.dataset.idx);
  if (Number.isInteger(idx) && idx !== focusedFormatIdx) {
    focusedFormatIdx = idx;
    syncFormatFocus({ scroll: false });
  }
});

providerTrigger.addEventListener('click', () => {
  if (menuOpen) closeMenu();
  else openMenu();
});

document.addEventListener('mousedown', (e) => {
  if (menuOpen && !providerPicker.contains(e.target)) {
    closeMenu();
  }
  if (modelMenuOpen && !modelPicker.contains(e.target)) {
    closeModelMenu();
  }
  if (formatMenuOpen && !formatPicker.contains(e.target)) {
    closeFormatMenu();
  }
});

formatTrigger.addEventListener('click', () => {
  if (formatMenuOpen) closeFormatMenu();
  else openFormatMenu();
});

formatTrigger.addEventListener('keydown', (e) => {
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp' || e.key === 'Enter' || e.key === ' ') {
    if (!formatMenuOpen) {
      e.preventDefault();
      openFormatMenu();
      return;
    }
  }
  if (!formatMenuOpen) return;
  if (formatTypeahead.handle(e)) return;
  if (e.key === 'ArrowDown') {
    e.preventDefault();
    focusedFormatIdx = (focusedFormatIdx + 1) % formatOptions.length;
    syncFormatFocus();
  } else if (e.key === 'ArrowUp') {
    e.preventDefault();
    focusedFormatIdx = (focusedFormatIdx - 1 + formatOptions.length) % formatOptions.length;
    syncFormatFocus();
  } else if (e.key === 'Home') {
    e.preventDefault();
    focusedFormatIdx = 0;
    syncFormatFocus();
  } else if (e.key === 'End') {
    e.preventDefault();
    focusedFormatIdx = formatOptions.length - 1;
    syncFormatFocus();
  } else if (e.key === 'Enter' || e.key === ' ') {
    e.preventDefault();
    const chosen = formatOptions[focusedFormatIdx];
    if (chosen) {
      selectedCustomFormat = chosen.value;
      formatTriggerName.textContent = chosen.label;
    }
    closeFormatMenu();
  }
});

modelTrigger.addEventListener('click', () => {
  if (modelMenuOpen) closeModelMenu();
  else openModelMenu();
});

modelTrigger.addEventListener('keydown', (e) => {
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp' || e.key === 'Enter' || e.key === ' ') {
    if (!modelMenuOpen) {
      e.preventDefault();
      openModelMenu();
      return;
    }
  }
  if (!modelMenuOpen || !modelNavItems.length) return;
  if (modelTypeahead.handle(e)) return;
  if (e.key === 'ArrowDown') {
    e.preventDefault();
    focusedModelIdx = (focusedModelIdx + 1) % modelNavItems.length;
    syncModelFocus();
  } else if (e.key === 'ArrowUp') {
    e.preventDefault();
    focusedModelIdx = (focusedModelIdx - 1 + modelNavItems.length) % modelNavItems.length;
    syncModelFocus();
  } else if (e.key === 'Home') {
    e.preventDefault();
    focusedModelIdx = 0;
    syncModelFocus();
  } else if (e.key === 'End') {
    e.preventDefault();
    focusedModelIdx = modelNavItems.length - 1;
    syncModelFocus();
  } else if (e.key === 'Enter' || e.key === ' ') {
    e.preventDefault();
    const chosen = modelNavItems[focusedModelIdx];
    if (chosen?.type === 'more') {
      expandAllModels({ focusFirstOther: true });
      return;
    }
    closeModelMenu();
    if (chosen?.type === 'model') void saveModel(chosen.model.id);
  }
});

providerTrigger.addEventListener('keydown', (e) => {
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp' || e.key === 'Enter' || e.key === ' ') {
    if (!menuOpen) {
      e.preventDefault();
      openMenu();
      return;
    }
  }
  if (!menuOpen) return;
  if (providerTypeahead.handle(e)) return;
  if (e.key === 'ArrowDown') {
    e.preventDefault();
    focusedOptionIdx = (focusedOptionIdx + 1) % orderedOptionIds.length;
    syncOptionFocus();
  } else if (e.key === 'ArrowUp') {
    e.preventDefault();
    focusedOptionIdx = (focusedOptionIdx - 1 + orderedOptionIds.length) % orderedOptionIds.length;
    syncOptionFocus();
  } else if (e.key === 'Home') {
    e.preventDefault();
    focusedOptionIdx = 0;
    syncOptionFocus();
  } else if (e.key === 'End') {
    e.preventDefault();
    focusedOptionIdx = orderedOptionIds.length - 1;
    syncOptionFocus();
  } else if (e.key === 'Enter' || e.key === ' ') {
    e.preventDefault();
    const id = orderedOptionIds[focusedOptionIdx];
    closeMenu();
    if (id) void handleSelectProvider(id);
  }
});

// Panel interactions
editProviderBtn.addEventListener('click', () => {
  editingActive = true;
  if (selectedId === 'builtin') selectedBuiltinTierId = '';
  showOpenRouterKey = selectedId === 'openrouter';
  setupKey.value = '';
  setNote(setupNote, '');
  setNote(testNote, '');
  render();
  if (!setupCustomBlock.hidden) customAddress.focus();
  else if (!setupKeyBlock.hidden) setupKey.focus();
});

setupKeyToggleBtn.addEventListener('click', () => {
  showOpenRouterKey = true;
  render();
  setupKey.focus();
});

setupCancelBtn.addEventListener('click', () => {
  if (selectedId === 'builtin' && isBuiltinDownloading()) {
    void invoke?.('settings_cancel_local_download');
    return;
  }
  if (editingActive) {
    editingActive = false;
    showOpenRouterKey = false;
    setNote(setupNote, '');
    render();
  } else {
    showOpenRouterKey = false;
    returnToReadyProvider();
  }
});

removeKeyBtn.addEventListener('click', () => void removeSavedKey());
testBtn.addEventListener('click', () => void testConnection());
setupSubmitBtn.addEventListener('click', () => void submitSetup());

setupKey.addEventListener('input', () => {
  syncSetupSubmitState(providerById(selectedId));
});

customAddress.addEventListener('keydown', (e) => {
  if (e.key === 'Enter') {
    e.preventDefault();
    void submitSetup();
  }
});

setupKey.addEventListener('keydown', (e) => {
  if (e.key === 'Enter') {
    e.preventDefault();
    void submitSetup();
  }
});

for (const link of [setupHelpLink, setupDownloadLink]) {
  link.addEventListener('click', (e) => {
    e.preventDefault();
    const url = link.dataset.url;
    if (invoke && url) {
      invoke('settings_open_help_url', { url }).catch((err) => setNote(setupNote, String(err), 'error'));
    }
  });
}

modelInput.addEventListener('change', () => void saveModel(modelInput.value));
modelInput.addEventListener('blur', () => void saveModel(modelInput.value));

soundToggle.addEventListener('change', async () => {
  if (!invoke) return;
  try {
    snapshot = await invoke('settings_save_sound', { sound: soundToggle.checked });
    render();
  } catch (err) {
    setNote(testNote, String(err), 'error');
  }
});

omarchyThemeToggle?.addEventListener('change', async () => {
  if (!invoke) return;
  try {
    snapshot = await invoke('settings_save_omarchy_theme', { enabled: omarchyThemeToggle.checked });
    render();
  } catch (err) {
    setNote(testNote, String(err), 'error');
  }
});

aboutBtn?.addEventListener('click', () => {
  if (!invoke) return;
  void invoke('about_open').catch(() => {});
});

if (invoke) {
  invoke('theme_get')
    .then((palette) => applyTheme(document.documentElement, palette))
    .catch(() => {});
}
if (typeof listen === 'function') {
  listen('proofwrite://theme-changed', (event) => applyTheme(document.documentElement, event.payload));
}

window.addEventListener('keydown', (e) => {
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'w') {
    e.preventDefault();
    currentWindow?.close?.().catch(() => {});
    return;
  }
  if (e.key === 'Escape') {
    e.preventDefault();
    if (menuOpen) {
      closeMenu();
      providerTrigger.focus();
    } else if (modelMenuOpen) {
      closeModelMenu();
      modelTrigger.focus();
    } else if (formatMenuOpen) {
      closeFormatMenu();
      formatTrigger.focus();
    } else if (editingActive) {
      editingActive = false;
      setNote(setupNote, '');
      render();
    } else if (!providerById(selectedId)?.ready && returnToReadyProvider()) {
      providerTrigger.focus();
    } else {
      currentWindow?.close?.().catch(() => {});
    }
  }
});

if (typeof listen === 'function') {
  void listen('proofwrite://local-model-progress', (event) => {
    const payload = event?.payload;
    if (!payload || !payload.modelId) return;
    builtinDownload = payload;
    if (selectedId === 'builtin') {
      renderBuiltinProgress();
      syncSetupSubmitState(providerById('builtin'));
    }
  });
}

void loadSnapshot({ initial: true, reloadModels: true });
