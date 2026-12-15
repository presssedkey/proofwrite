// The page's only door to the Tauri desktop shell. Inside the app every call goes over
// Tauri v2 IPC (invoke + Channel for AI streaming + Tauri events); in an ordinary browser
// or Node test a small shim answers instead.

const tauri = globalThis.__TAURI__;
const invoke = tauri?.core?.invoke;
const Channel = tauri?.core?.Channel;
const listen = tauri?.event?.listen;

const inTauri = typeof invoke === 'function';
const listeners = new Map();
const answers = new Map();

const SETTINGS = 'proofwrite.settings';
const stored = () => {
  try {
    return JSON.parse(globalThis.localStorage?.getItem(SETTINGS) ?? 'null') ?? {};
  } catch {
    return {};
  }
};

const emitLocal = (event, payload) => {
  for (const listener of listeners.get(event) ?? []) listener(payload);
};

const shim = {
  'app.info': () => ({ inApp: false, version: 'browser', platform: 'web' }),
  'app.ready': () => null,
  'settings.get': stored,
  'settings.set': (changes) => {
    globalThis.localStorage?.setItem(SETTINGS, JSON.stringify({ ...stored(), ...changes }));
    return null;
  },
  'settings.open': () => null,
  'theme.get': () => null,
  'menu.toggle': () => null,
  'window.action': () => null,
  // A stand-in for the AI when running without the desktop shell.
  'ai.start': ({ id }) => {
    const pieces = ['first idea\n', 'second ', 'idea\n', 'third idea\n', 'fourth idea\n', 'fifth idea\n'];
    pieces.forEach((text, i) => setTimeout(() => emitLocal('ai.delta', { id, text }), 150 + i * 90));
    setTimeout(() => emitLocal('ai.done', { id }), 150 + pieces.length * 90);
    return null;
  },
  'ai.cancel': () => null,
  'ai.model': () => ({ model: null, ready: true }),
  'clipboard.write': async ({ text, html }) => {
    if (html && typeof ClipboardItem === 'function' && navigator.clipboard?.write) {
      await navigator.clipboard.write([
        new ClipboardItem({
          'text/html': new Blob([html], { type: 'text/html' }),
          'text/plain': new Blob([text], { type: 'text/plain' }),
        }),
      ]);
      return null;
    }
    await navigator.clipboard.writeText(text);
    return null;
  },
  'browser.open': ({ url }) => {
    window.open(url, '_blank', 'noopener');
    return null;
  },
  'doc.start': () => ({ kind: 'welcome' }),
  'doc.state': () => null,
  'draft.write': () => null,
  'file.open': () => null,
  'file.save': () => ({ saved: false }),
  log: ({ level, message }) => {
    (level === 'error' ? console.error : console.log)(message);
    return null;
  },
};

async function invokeTauri(method, params = {}) {
  switch (method) {
    case 'app.info':
      return invoke('app_info');
    case 'app.ready':
      return invoke('app_ready');
    case 'settings.get':
      return invoke('settings_get');
    case 'settings.set':
      return invoke('settings_set', { changes: params });
    case 'settings.open':
      return invoke('settings_window_open');
    case 'theme.get':
      return invoke('theme_get');
    case 'menu.toggle':
      return invoke('menu_toggle');
    case 'window.action':
      return invoke('window_action', { action: params.action });
    case 'clipboard.write':
      return invoke('clipboard_write', { text: params.text, html: params.html ?? null });
    case 'browser.open':
      return invoke('browser_open', { url: params.url });
    case 'doc.start':
      return invoke('doc_start');
    case 'doc.state':
      return invoke('doc_state', { payload: params });
    case 'draft.write':
      return invoke('draft_write', { text: params.text });
    case 'file.open':
      return invoke('file_open');
    case 'file.save':
      return invoke('file_save', { text: params.text, saveAs: Boolean(params.as) });
    case 'ai.start': {
      const onEvent = new Channel();
      onEvent.onmessage = (msg) => {
        if (!msg || !msg.event) return;
        if (msg.event === 'delta') emitLocal('ai.delta', { id: msg.data.id, text: msg.data.text });
        else if (msg.event === 'done') emitLocal('ai.done', { id: msg.data.id });
        else if (msg.event === 'error') {
          emitLocal('ai.error', {
            id: msg.data.id,
            message: msg.data.message,
            cutShort: Boolean(msg.data.cutShort),
          });
        }
      };
      return invoke('ai_start', { request: params, onEvent });
    }
    case 'ai.cancel':
      return invoke('ai_cancel', { id: params.id });
    case 'ai.model':
      return invoke('ai_model');
    case 'log':
      return invoke('page_log', { level: params.level ?? 'log', message: String(params.message ?? '') });
    default:
      throw new Error(`unknown bridge method: ${method}`);
  }
}

if (inTauri && typeof listen === 'function') {
  listen('proofwrite://menu-command', (event) => emitLocal('menu.command', event.payload));
  listen('proofwrite://file-opened', (event) => emitLocal('file.opened', event.payload));
  listen('proofwrite://settings-changed', (event) => emitLocal('settings.changed', event.payload));
  listen('proofwrite://theme-changed', (event) => emitLocal('theme.changed', event.payload));
  listen('proofwrite://ask-save', async (event) => {
    const requestId = event.payload?.requestId;
    if (!requestId) return;
    let saved = false;
    try {
      const outcome = await globalThis.__proofwrite.answer('save', {});
      saved = Boolean(outcome?.saved);
    } catch {
      saved = false;
    }
    invoke('doc_save_reply', { requestId, saved }).catch(() => {});
  });

  // Forward uncaught page errors to the Rust stderr log.
  const reportError = (message) => {
    invoke('page_log', { level: 'error', message: String(message) }).catch(() => {});
  };
  globalThis.addEventListener?.('error', (e) => {
    reportError((e.message || 'error') + (e.filename ? ` @ ${e.filename}:${e.lineno}` : ''));
  });
  globalThis.addEventListener?.('unhandledrejection', (e) => {
    const r = e.reason;
    reportError(`unhandled rejection: ${(r && (r.stack || r.message)) || r}`);
  });
}

export const native = {
  inApp: inTauri,

  /** Ask the shell to do something. Rejects with an Error carrying the shell's message. */
  async call(method, params = {}) {
    if (inTauri) {
      try {
        return await invokeTauri(method, params);
      } catch (reason) {
        throw reason instanceof Error ? reason : new Error(String(reason));
      }
    }
    const answer = shim[method];
    if (!answer) throw new Error(`unknown bridge method: ${method}`);
    return answer(params);
  },

  /** Listen for an event pushed by the shell. Returns a function that stops listening. */
  on(event, listener) {
    if (!listeners.has(event)) listeners.set(event, new Set());
    listeners.get(event).add(listener);
    return () => listeners.get(event)?.delete(listener);
  },

  /** Says how to answer a question the shell may ask. */
  answer(question, reply) {
    answers.set(question, reply);
  },

  /** Lets the browser shim answer more methods. */
  provide(method, answer) {
    shim[method] = answer;
  },
};

globalThis.__proofwrite = {
  emit: emitLocal,
  async answer(question, params) {
    const reply = answers.get(question);
    if (!reply) throw new Error(`the page has no answer for: ${question}`);
    return (await reply(params ?? {})) ?? null;
  },
};
