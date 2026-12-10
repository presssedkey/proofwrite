const tauri = globalThis.__TAURI__;
const invoke = tauri?.core?.invoke;
const currentWindow = tauri?.window?.getCurrentWindow?.();

const statusDot = document.getElementById('status-dot');
const statusTitle = document.getElementById('status-title');
const statusSub = document.getElementById('status-sub');
const testBtn = document.getElementById('test-btn');
const refreshBtn = document.getElementById('refresh-btn');
const testNote = document.getElementById('test-note');
const autoBtn = document.getElementById('auto-btn');
const providerList = document.getElementById('provider-list');
const cliDisclosure = document.getElementById('cli-disclosure');
const cliHiddenList = document.getElementById('cli-hidden-list');

const detailCard = document.getElementById('detail-card');
const detailTitle = document.getElementById('detail-title');
const detailDesc = document.getElementById('detail-desc');
const helpLink = document.getElementById('help-link');
const oauthRow = document.getElementById('oauth-row');
const openrouterBtn = document.getElementById('openrouter-connect-btn');
const keyBlock = document.getElementById('key-block');
const keyInput = document.getElementById('api-key');
const forgetBtn = document.getElementById('forget-key');
const customBlock = document.getElementById('custom-block');
const customAddress = document.getElementById('custom-address');
const customFormat = document.getElementById('custom-format');
const modelBlock = document.getElementById('model-block');
const modelSelect = document.getElementById('model-select');
const modelInput = document.getElementById('model-input');
const modelDatalist = document.getElementById('model-datalist');
const refreshModelsBtn = document.getElementById('refresh-models-btn');

const soundToggle = document.getElementById('sound-toggle');
const shortcutNote = document.getElementById('shortcut-note');

let snapshot = null;
let viewingProvider = null;
let modelsSerial = 0;

function showNote(text, tone = '') {
  if (!text) {
    testNote.hidden = true;
    testNote.textContent = '';
    testNote.className = 'test-note';
    return;
  }
  testNote.hidden = false;
  testNote.textContent = text;
  testNote.className = `test-note${tone ? ` is-${tone}` : ''}`;
}

function activeProviderInfo() {
  if (!snapshot) return null;
  const target = viewingProvider || snapshot.effectiveProvider || 'openrouter';
  return snapshot.providers.find((p) => p.id === target) ?? snapshot.providers[0] ?? null;
}

function makeProviderCard(p, selectedId) {
  const btn = document.createElement('button');
  btn.type = 'button';
  btn.className = `provider-card${p.id === selectedId ? ' is-selected' : ''}`;
  btn.setAttribute('role', 'radio');
  btn.setAttribute('aria-checked', String(p.id === selectedId));

  const top = document.createElement('div');
  top.className = 'provider-top';
  const name = document.createElement('span');
  name.className = 'provider-name';
  name.textContent = p.name;
  const badge = document.createElement('span');
  badge.className = `badge${p.ready ? ' is-ready' : ''}`;
  badge.textContent = p.statusText;
  top.append(name, badge);

  const sub = document.createElement('div');
  sub.className = 'provider-sub';
  sub.textContent = p.subtitle;

  btn.append(top, sub);
  btn.addEventListener('click', () => void selectProvider(p.id));
  return btn;
}

function renderModels(provider, options) {
  const isCustom = provider.id === 'custom';
  const selected = provider.selectedModel || '';
  const list = options?.length ? options : provider.models || [];

  if (isCustom || list.length === 0) {
    modelSelect.hidden = true;
    modelInput.hidden = false;
    if (document.activeElement !== modelInput) modelInput.value = selected;
    modelInput.placeholder = isCustom ? 'glm-5.3' : 'No models detected yet';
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
  modelSelect.hidden = false;
  const all = [...list];
  if (selected && !all.some((m) => m.id === selected)) {
    all.unshift({ id: selected, label: selected });
  }
  modelSelect.replaceChildren(
    ...all.map((m) => {
      const opt = document.createElement('option');
      opt.value = m.id;
      opt.textContent = m.label || m.id;
      return opt;
    }),
  );
  modelSelect.value = selected || all[0].id;
}

function render() {
  if (!snapshot) return;

  statusDot.classList.toggle('is-ready', Boolean(snapshot.effectiveReady));
  if (snapshot.effectiveReady) {
    const modelPart = snapshot.effectiveModel && snapshot.effectiveModel !== 'default'
      ? ` · ${snapshot.effectiveModel}`
      : '';
    statusTitle.textContent = `${snapshot.effectiveLabel}${modelPart}`;
    statusSub.textContent = snapshot.selectedProvider === 'auto'
      ? 'Ready (selected automatically)'
      : 'Ready';
  } else {
    statusTitle.textContent = 'Not connected';
    statusSub.textContent = 'Choose a provider below to enable AI Alternatives & Proof';
  }

  autoBtn.classList.toggle('is-active', snapshot.selectedProvider === 'auto');
  soundToggle.checked = Boolean(snapshot.sound);
  shortcutNote.textContent = snapshot.shortcutHint ? `Settings (${snapshot.shortcutHint})` : '';

  const selectedId = snapshot.selectedProvider === 'auto'
    ? (viewingProvider || snapshot.effectiveProvider || 'openrouter')
    : snapshot.selectedProvider;
  viewingProvider = selectedId;

  const mainProviders = [];
  const hiddenCli = [];
  for (const p of snapshot.providers) {
    if (p.group === 'subscription' && !p.installed && p.id !== selectedId) {
      hiddenCli.push(p);
    } else {
      mainProviders.push(p);
    }
  }

  providerList.replaceChildren(...mainProviders.map((p) => makeProviderCard(p, selectedId)));
  if (hiddenCli.length) {
    cliDisclosure.hidden = false;
    cliHiddenList.replaceChildren(...hiddenCli.map((p) => makeProviderCard(p, selectedId)));
  } else {
    cliDisclosure.hidden = true;
    cliHiddenList.replaceChildren();
  }

  const info = activeProviderInfo();
  if (!info) {
    detailCard.hidden = true;
    return;
  }

  detailCard.hidden = false;
  detailTitle.textContent = info.name;
  detailDesc.textContent = info.detail;

  if (info.keyHelpUrl) {
    helpLink.hidden = false;
    helpLink.dataset.url = info.keyHelpUrl;
    helpLink.textContent = info.group === 'local' ? `Download ${info.name} →` : 'Get a key →';
  } else {
    helpLink.hidden = true;
    delete helpLink.dataset.url;
  }

  oauthRow.hidden = !info.supportsOauth;
  if (info.supportsOauth) {
    openrouterBtn.textContent = info.ready ? 'Reconnect OpenRouter' : 'Connect with OpenRouter';
  }

  const showsKey = ['browser', 'api', 'custom'].includes(info.group);
  keyBlock.hidden = !showsKey;
  forgetBtn.hidden = !info.hasSavedKey;
  keyInput.placeholder = info.supportsOauth
    ? 'Or paste an OpenRouter key manually'
    : 'Paste an API key to save in your keyring';

  const isCustom = info.id === 'custom';
  customBlock.hidden = !isCustom;
  if (isCustom) {
    if (document.activeElement !== customAddress) customAddress.value = snapshot.customAddress || '';
    customAddress.placeholder = snapshot.customAddressPlaceholder || 'https://gw.lunaroute.com/v1';
    customFormat.options[0].textContent = snapshot.customAutomaticFormatTitle || 'Automatic: OpenAI-style';
    customFormat.value = snapshot.customFormat || '';
  }

  const canRefreshModels = ['browser', 'api', 'local', 'custom'].includes(info.group);
  refreshModelsBtn.hidden = !canRefreshModels;
  modelBlock.hidden = false;
  renderModels(info, info.models);
}

async function loadSnapshot({ reloadModels = false } = {}) {
  if (!invoke) return;
  refreshBtn.disabled = true;
  try {
    snapshot = await invoke('settings_snapshot');
    render();
    if (reloadModels) void loadModelsForActive();
  } catch (err) {
    showNote(String(err), 'error');
  } finally {
    refreshBtn.disabled = false;
  }
}

async function loadModelsForActive() {
  const info = activeProviderInfo();
  if (!invoke || !info) return;
  if (info.group === 'subscription') return;
  modelsSerial += 1;
  const mine = modelsSerial;
  refreshModelsBtn.disabled = true;
  try {
    const models = await invoke('ai_list_models_for', { provider: info.id });
    if (mine !== modelsSerial) return;
    if (activeProviderInfo()?.id === info.id) renderModels(info, models);
  } catch {
    // Keep curated/existing models if listing fails.
  } finally {
    if (mine === modelsSerial) refreshModelsBtn.disabled = false;
  }
}

async function selectProvider(id) {
  if (!invoke) return;
  viewingProvider = id;
  showNote('');
  try {
    snapshot = await invoke('settings_select_provider', { provider: id });
    render();
    void loadModelsForActive();
  } catch (err) {
    showNote(String(err), 'error');
  }
}

async function saveKey() {
  const info = activeProviderInfo();
  if (!invoke || !info) return;
  const typed = keyInput.value.trim();
  if (!typed) return;
  try {
    snapshot = await invoke('settings_save_provider_key', { provider: info.id, key: typed });
    keyInput.value = '';
    render();
    void loadModelsForActive();
  } catch (err) {
    showNote(`Could not save key: ${err}`, 'error');
  }
}

async function forgetKey() {
  const info = activeProviderInfo();
  if (!invoke || !info) return;
  try {
    snapshot = await invoke('settings_save_provider_key', { provider: info.id, key: null });
    render();
  } catch (err) {
    showNote(`Could not remove key: ${err}`, 'error');
  }
}

async function saveModel(value) {
  const info = activeProviderInfo();
  if (!invoke || !info) return;
  try {
    snapshot = await invoke('settings_save_provider_model', { provider: info.id, model: value });
    render();
  } catch (err) {
    showNote(String(err), 'error');
  }
}

async function saveCustom({ reloadModels = false } = {}) {
  if (!invoke) return;
  try {
    snapshot = await invoke('settings_save_custom', {
      address: customAddress.value,
      format: customFormat.value,
    });
    render();
    if (reloadModels) void loadModelsForActive();
  } catch (err) {
    showNote(String(err), 'error');
  }
}

async function connectOpenRouter() {
  if (!invoke) return;
  openrouterBtn.disabled = true;
  showNote('Opening OpenRouter in your browser — approve access to finish connecting…');
  try {
    snapshot = await invoke('settings_connect_openrouter');
    viewingProvider = 'openrouter';
    render();
    showNote('Connected to OpenRouter. You are ready to write.', 'ok');
    void loadModelsForActive();
  } catch (err) {
    showNote(String(err), 'error');
  } finally {
    openrouterBtn.disabled = false;
  }
}

async function testConnection() {
  if (!invoke) return;
  await saveKey();
  if (activeProviderInfo()?.id === 'custom') await saveCustom();
  testBtn.disabled = true;
  showNote('Asking…');
  try {
    const report = await invoke('ai_test_connection');
    const ok = typeof report === 'string' && report.startsWith('Connected:');
    showNote(report, ok ? 'ok' : 'error');
  } catch (err) {
    showNote(String(err), 'error');
  } finally {
    testBtn.disabled = false;
    void loadSnapshot();
  }
}

autoBtn.addEventListener('click', () => void selectProvider('auto'));
refreshBtn.addEventListener('click', () => void loadSnapshot({ reloadModels: true }));
testBtn.addEventListener('click', () => void testConnection());
openrouterBtn.addEventListener('click', () => void connectOpenRouter());
forgetBtn.addEventListener('click', () => void forgetKey());
refreshModelsBtn.addEventListener('click', () => void loadModelsForActive());

helpLink.addEventListener('click', (e) => {
  e.preventDefault();
  const url = helpLink.dataset.url;
  if (invoke && url) invoke('settings_open_help_url', { url }).catch((err) => showNote(String(err), 'error'));
});

keyInput.addEventListener('blur', () => void saveKey());
keyInput.addEventListener('keydown', (e) => {
  if (e.key === 'Enter') {
    e.preventDefault();
    void saveKey();
  }
});

customAddress.addEventListener('change', () => void saveCustom({ reloadModels: true }));
customAddress.addEventListener('blur', () => void saveCustom({ reloadModels: true }));
customFormat.addEventListener('change', () => void saveCustom({ reloadModels: true }));

modelSelect.addEventListener('change', () => void saveModel(modelSelect.value));
modelInput.addEventListener('change', () => void saveModel(modelInput.value));
modelInput.addEventListener('blur', () => void saveModel(modelInput.value));

soundToggle.addEventListener('change', async () => {
  if (!invoke) return;
  try {
    snapshot = await invoke('settings_save_sound', { sound: soundToggle.checked });
    render();
  } catch (err) {
    showNote(String(err), 'error');
  }
});

window.addEventListener('keydown', (e) => {
  if (e.key === 'Escape' || ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'w')) {
    e.preventDefault();
    currentWindow?.close?.().catch(() => {});
  }
});

void loadSnapshot({ reloadModels: true });
