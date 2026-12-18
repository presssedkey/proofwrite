// Keyboard shortcuts (design spec 6.13). As in the original they use Control, on the Mac
// too; the menu bar adds the usual Command equivalents and runs the same commands.
//
// Every shortcut is taken here before the text sees the key, whether or not its command
// can run, because WebKit binds some of these keys to editing: Ctrl+O opens a line,
// Ctrl+D deletes forward, Ctrl+B moves back.

/** `feature`: using it turns the tools on, out of read mode. */
export const SHORTCUTS = [
  { keys: 'Ctrl+Shift+R', command: 'read', label: 'Read mode: just the text' },
  { keys: 'Ctrl+Shift+A', command: 'alternatives', label: 'Alternatives for the selection or word', feature: true },
  { keys: 'Ctrl+Shift+G', command: 'ai-alternatives', label: 'AI alternatives for the selection or word', feature: true },
  { keys: 'Ctrl+/', command: 'ghost', label: 'Ghost it, or revive it', feature: true },
  { keys: 'Ctrl+B', command: 'bold', label: 'Bold, or not', feature: true },
  { keys: 'Ctrl+I', command: 'italic', label: 'Italic, or not', feature: true },
  { keys: 'Ctrl+Shift+L', command: 'stash', label: 'Stash in Overflow', feature: true },
  { keys: 'Ctrl+Shift+D', command: 'overflow', label: 'Overflow panel', feature: true },
  { keys: 'Ctrl+P', command: 'proof', label: 'Proof (trim, typos, marks)', feature: true },
  { keys: 'Ctrl+Shift+P', command: 'proof', label: 'Proof (trim, typos, marks)', feature: true, hidden: true },
  { keys: 'Ctrl+U', command: 'source', label: 'The piece as Markdown, and its file', feature: true },
  { keys: 'Ctrl+S', command: 'save', label: 'Save' },
  { keys: 'Ctrl+O', command: 'open', label: 'Open' },
  { keys: 'Ctrl+Shift+H', command: 'copy-html', label: 'Copy as HTML' },
  { keys: 'Ctrl+Shift+X', command: 'post', label: 'Post to X' },
  { keys: 'Ctrl+?', command: 'shortcuts', label: 'Keyboard shortcuts' },
];

const FEATURES = new Set(SHORTCUTS.filter((shortcut) => shortcut.feature).map((shortcut) => shortcut.command));

const CODES = { '/': 'Slash', '?': 'Slash' };

function parse(keys) {
  const parts = keys.split('+');
  const key = parts[parts.length - 1].toLowerCase();
  return { shift: parts.includes('Shift') || key === '?', key, code: CODES[key] ?? `Key${key.toUpperCase()}` };
}

export function initShortcuts({ ui, commands }) {
  const isMac = /mac/i.test(globalThis.navigator?.platform ?? globalThis.navigator?.userAgent ?? '');
  const table = SHORTCUTS.map((shortcut) => ({ ...shortcut, ...parse(shortcut.keys) }));
  // With Control held a key can arrive as a control character; then the physical key decides.
  const pressed = (event, wanted) => event.key.toLowerCase() === wanted.key || event.code === wanted.code;

  window.addEventListener(
    'keydown',
    (event) => {
      if (event.altKey) return;

      // On Linux, F10 toggles the hidden GTK menu bar.
      if (!isMac && !event.ctrlKey && !event.metaKey && !event.shiftKey && event.key === 'F10') {
        event.preventDefault();
        commands.run('menu-toggle');
        return;
      }

      // Settings: Cmd+, on macOS, Ctrl+, on Linux.
      if (event.metaKey !== event.ctrlKey && !event.shiftKey && pressed(event, { key: ',', code: 'Comma' })) {
        event.preventDefault();
        commands.run('settings');
        return;
      }

      // Text size: Cmd+ / Cmd- / Cmd+0 on macOS, Ctrl+ / Ctrl- / Ctrl+0 on Linux.
      if (event.metaKey !== event.ctrlKey) {
        if (event.key === '+' || (!event.shiftKey && (event.key === '=' || event.code === 'Equal' || event.code === 'NumpadAdd'))) {
          event.preventDefault();
          commands.run('zoom-in');
          return;
        }
        if (!event.shiftKey && (event.key === '-' || event.code === 'Minus' || event.code === 'NumpadSubtract')) {
          event.preventDefault();
          commands.run('zoom-out');
          return;
        }
        if (!event.shiftKey && (event.key === '0' || event.code === 'Digit0' || event.code === 'Numpad0')) {
          event.preventDefault();
          commands.run('zoom-reset');
          return;
        }
      }

      // Undo and redo are the document's, with Command or Control, wherever the focus is,
      // except in a field that keeps a history of its own. (The Overflow text is not one:
      // it is part of the document.)
      if (event.metaKey !== event.ctrlKey && pressed(event, { key: 'z', code: 'KeyZ' })) {
        if (event.target.closest?.('textarea, input') && !event.target.closest('#overflow')) return;
        event.preventDefault();
        commands.run(event.shiftKey ? 'redo' : 'undo');
        return;
      }

      if (!event.ctrlKey || event.metaKey) return;

      // On Linux, shortcuts.js owns app-level Ctrl shortcuts so they keep working while the
      // GTK menu bar is hidden and never double-fire when it is shown.
      if (!isMac) {
        if (event.shiftKey && pressed(event, { key: 's', code: 'KeyS' })) {
          event.preventDefault();
          commands.run('save-as');
          return;
        }
        if (!event.shiftKey && pressed(event, { key: 'n', code: 'KeyN' })) {
          event.preventDefault();
          commands.run('new');
          return;
        }
        if (!event.shiftKey && pressed(event, { key: 'w', code: 'KeyW' })) {
          event.preventDefault();
          commands.run('close');
          return;
        }
        if (!event.shiftKey && pressed(event, { key: 'q', code: 'KeyQ' })) {
          event.preventDefault();
          commands.run('quit');
          return;
        }
      }

      const shortcut = table.find((entry) => entry.shift === event.shiftKey && pressed(event, entry));
      if (!shortcut) return;
      event.preventDefault();
      event.stopPropagation();
      perform(shortcut.command);
    },
    true,
  );

  /** Runs a command as its shortcut would. The menu bar comes this way too. */
  function perform(command) {
    // The command first: it may need to know that the tools were off when it was asked for.
    commands.run(command);
    if (FEATURES.has(command)) ui.set({ read: false });
  }

  return { perform };
}
