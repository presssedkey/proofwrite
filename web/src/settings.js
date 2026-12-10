const tauri = globalThis.__TAURI__;
const invoke = tauri?.core?.invoke;
const currentWindow = tauri?.window?.getCurrentWindow?.();

const keyInput = document.getElementById('api-key');
const keyNote = document.getElementById('key-note');
const forgetBtn = document.getElementById('forget-key');
const addressInput = document.getElementById('ai-address');
const formatSelect = document.getElementById('ai-format');
const modelInput = document.getElementById('ai-model');
const modelOptions = document.getElementById('model-options');
const testBtn = document.getElementById('test-btn');
const refreshModelsBtn = document.getElementById('refresh-models-btn');
const testNote = document.getElementById('test-note');
const soundToggle = document.getElementById('sound-toggle');

let listingSerial = 0;

function applySnapshot(snap) {
  if (!snap) return;
  if (document.activeElement !== addressInput) addressInput.value = snap.aiAddress ?? '';
  if (document.activeElement !== modelInput) modelInput.value = snap.aiModel ?? '';
  addressInput.placeholder = snap.addressPlaceholder || 'https://gw.lunaroute.com/v1';
  modelInput.placeholder = snap.modelPlaceholder || 'glm-5.3';
  formatSelect.options[0].textContent = snap.automaticFormatTitle || 'Automatic: OpenAI-style';
  formatSelect.value = snap.aiFormat || '';
  keyNote.textContent = snap.keyNote || '';
  forgetBtn.hidden = !snap.hasSavedKey;
  soundToggle.checked = Boolean(snap.sound);
}

async function refreshSnapshot() {
  if (!invoke) return;
  try {
    const snap = await invoke('settings_snapshot');
    applySnapshot(snap);
  } catch (err) {
    keyNote.textContent = String(err);
  }
}

async function refreshModels() {
  if (!invoke) return;
  listingSerial += 1;
  const mine = listingSerial;
  refreshModelsBtn.disabled = true;
  try {
    const models = await invoke('ai_list_models');
    if (mine !== listingSerial) return;
    modelOptions.replaceChildren(
      ...(models ?? []).map((name) => {
        const option = document.createElement('option');
        option.value = name;
        return option;
      }),
    );
  } catch {
    // Ignore listing errors; user can still type any model ID freely.
  } finally {
    if (mine === listingSerial) refreshModelsBtn.disabled = false;
  }
}

async function saveKey() {
  if (!invoke) return;
  const typed = keyInput.value.trim();
  if (!typed) return;
  try {
    const snap = await invoke('settings_save_key', { key: typed });
    keyInput.value = '';
    applySnapshot(snap);
    void refreshModels();
  } catch (err) {
    keyNote.textContent = `Could not save key: ${err}`;
  }
}

async function forgetKey() {
  if (!invoke) return;
  try {
    const snap = await invoke('settings_save_key', { key: null });
    applySnapshot(snap);
    void refreshModels();
  } catch (err) {
    keyNote.textContent = `Could not remove key: ${err}`;
  }
}

async function saveAiFields({ reloadModels = false } = {}) {
  if (!invoke) return;
  try {
    const snap = await invoke('settings_save_ai', {
      address: addressInput.value,
      model: modelInput.value,
      format: formatSelect.value,
    });
    applySnapshot(snap);
    if (reloadModels) void refreshModels();
  } catch (err) {
    testNote.textContent = String(err);
  }
}

async function testConnection() {
  if (!invoke) return;
  await saveKey();
  await saveAiFields();
  testBtn.disabled = true;
  testNote.textContent = 'Asking…';
  try {
    const report = await invoke('ai_test_connection');
    testNote.textContent = report;
  } catch (err) {
    testNote.textContent = String(err);
  } finally {
    testBtn.disabled = false;
    void refreshSnapshot();
  }
}

keyInput.addEventListener('blur', () => void saveKey());
keyInput.addEventListener('keydown', (e) => {
  if (e.key === 'Enter') {
    e.preventDefault();
    void saveKey();
  }
});

forgetBtn.addEventListener('click', () => void forgetKey());

addressInput.addEventListener('change', () => void saveAiFields({ reloadModels: true }));
addressInput.addEventListener('blur', () => void saveAiFields({ reloadModels: true }));

formatSelect.addEventListener('change', () => void saveAiFields({ reloadModels: true }));

modelInput.addEventListener('change', () => void saveAiFields());
modelInput.addEventListener('blur', () => void saveAiFields());

testBtn.addEventListener('click', () => void testConnection());
refreshModelsBtn.addEventListener('click', () => void refreshModels());

soundToggle.addEventListener('change', async () => {
  if (!invoke) return;
  try {
    const snap = await invoke('settings_save_sound', { sound: soundToggle.checked });
    applySnapshot(snap);
  } catch (err) {
    testNote.textContent = String(err);
  }
});

window.addEventListener('keydown', (e) => {
  if (e.key === 'Escape' || ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'w')) {
    e.preventDefault();
    currentWindow?.close?.().catch(() => {});
  }
});

void refreshSnapshot().then(() => refreshModels());
