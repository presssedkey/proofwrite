// Auto-fade chrome while typing: once you're writing in the page (and no panel or Proof
// pass is open), the edge controls quietly step aside while #decor and #wordcount stay put.
// Moving the pointer intentionally, clicking, pressing Escape, or opening any tool brings
// them back.

export const TYPING_KEYSTROKES = 2;
export const WAKE_DISTANCE = 12;
export const TYPING_LABELS = new Set(['type', 'return', 'delete', 'join', 'edit']);

const OVERLAY_FLAGS = ['read', 'panel', 'proof', 'overflow', 'source'];

/**
 * Pure state machine for chrome auto-fade so the rules can be tested without a DOM.
 *
 * @param {object} [options]
 * @param {number} [options.keystrokes] consecutive typing edits before fading
 * @param {number} [options.wakeDistance] pointer distance (px) required to wake chrome
 * @param {() => boolean} [options.canFade] whether auto-fade is allowed right now
 * @param {(faded: boolean) => void} [options.onChange] called when the faded state changes
 */
export function createAutoFade({
  keystrokes = TYPING_KEYSTROKES,
  wakeDistance = WAKE_DISTANCE,
  canFade = () => true,
  onChange = () => {},
} = {}) {
  let faded = false;
  let streak = 0;
  let pointer = null; // last known { x, y }
  let anchor = null; // { x, y } where the pointer sat when the typing streak began

  function setFaded(next) {
    if (next === faded) return;
    faded = next;
    onChange(faded);
  }

  /** Resets the typing streak and brings the chrome back. */
  function wake() {
    streak = 0;
    anchor = null;
    setFaded(false);
  }

  /** Records an editor change; fades once enough consecutive typing edits land. */
  function onEdit(label) {
    if (!TYPING_LABELS.has(label)) return;
    if (!canFade()) {
      wake();
      return;
    }
    if (streak === 0) anchor = pointer;
    streak += 1;
    if (streak >= keystrokes) setFaded(true);
  }

  /** Tracks pointer position and wakes once the pointer moves past `wakeDistance`. */
  function onPointerMove(x, y) {
    pointer = { x, y };
    if (streak === 0 && !faded) return;
    if (!anchor) {
      anchor = pointer;
      return;
    }
    if (Math.hypot(x - anchor.x, y - anchor.y) >= wakeDistance) wake();
  }

  return {
    onEdit,
    onPointerMove,
    wake,
    isFaded: () => faded,
  };
}

export function initAutoFade({ editor, ui, proof, cards, tooltips }) {
  const canFade = () =>
    !ui.get('read') &&
    !ui.get('panel') &&
    !ui.get('proof') &&
    !ui.get('overflow') &&
    !ui.get('source') &&
    !proof.pass() &&
    !cards.showing() &&
    document.activeElement === editor.root;

  const controller = createAutoFade({
    canFade,
    onChange: (faded) => ui.set({ typing: faded }),
  });

  editor.on('change', ({ label }) => controller.onEdit(label));
  ui.on((_, patch) => {
    if (OVERLAY_FLAGS.some((name) => name in patch)) controller.wake();
  });
  cards?.onOpen?.(() => controller.wake());
  tooltips?.onNote?.((control) => {
    if (control?.classList?.contains('chrome')) controller.wake();
  });

  document.addEventListener('mousemove', (event) => controller.onPointerMove(event.clientX, event.clientY), { passive: true });
  document.addEventListener('mousedown', () => controller.wake(), true);
  document.addEventListener('keydown', (event) => {
    if (event.key === 'Escape') controller.wake();
  });
  window.addEventListener('blur', () => controller.wake());

  return controller;
}
