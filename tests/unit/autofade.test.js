import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createAutoFade, TYPING_KEYSTROKES, WAKE_DISTANCE } from '../../web/src/features/autofade.js';

test('fades after consecutive typing edits and ignores non-typing labels', () => {
  const events = [];
  const fade = createAutoFade({ onChange: (v) => events.push(v) });

  fade.onEdit('load');
  fade.onEdit('undo');
  fade.onEdit('redo');
  fade.onEdit('emphasis');
  assert.equal(fade.isFaded(), false);

  fade.onEdit('type');
  assert.equal(fade.isFaded(), false, 'a single keystroke does not fade yet');
  fade.onEdit('type');
  assert.equal(TYPING_KEYSTROKES, 2);
  assert.equal(fade.isFaded(), true);
  assert.deepEqual(events, [true]);

  fade.onEdit('return');
  assert.deepEqual(events, [true], 'already faded does not fire again');
});

test('ignores sub-threshold pointer jitter and wakes on intentional movement', () => {
  const events = [];
  const fade = createAutoFade({ onChange: (v) => events.push(v) });

  fade.onPointerMove(100, 100);
  fade.onEdit('type');
  fade.onPointerMove(104, 102); // small palm nudge between keystrokes
  fade.onEdit('type');
  assert.equal(fade.isFaded(), true);

  fade.onPointerMove(108, 104); // hypot(8, 4) < 12
  assert.equal(fade.isFaded(), true);

  fade.onPointerMove(100 + WAKE_DISTANCE, 100);
  assert.equal(fade.isFaded(), false);
  assert.deepEqual(events, [true, false]);
});

test('anchors on first pointer move when no prior pointer position was seen', () => {
  const fade = createAutoFade();
  fade.onEdit('type');
  fade.onEdit('delete');
  assert.equal(fade.isFaded(), true);

  fade.onPointerMove(300, 200);
  assert.equal(fade.isFaded(), true, 'first move sets anchor without waking');
  fade.onPointerMove(305, 205);
  assert.equal(fade.isFaded(), true, 'within threshold');
  fade.onPointerMove(315, 200);
  assert.equal(fade.isFaded(), false, 'past threshold wakes');
});

test('never fades when canFade is false, and wakes if canFade turns false', () => {
  let allowed = false;
  const fade = createAutoFade({ canFade: () => allowed });

  fade.onEdit('type');
  fade.onEdit('type');
  assert.equal(fade.isFaded(), false);

  allowed = true;
  fade.onEdit('type');
  fade.onEdit('type');
  assert.equal(fade.isFaded(), true);

  allowed = false;
  fade.onEdit('type');
  assert.equal(fade.isFaded(), false);
});

test('deliberate pointer movement resets an unfinished typing streak', () => {
  const fade = createAutoFade();
  fade.onPointerMove(50, 50);
  fade.onEdit('type');
  fade.onPointerMove(80, 50); // resets streak
  fade.onEdit('type');
  assert.equal(fade.isFaded(), false);
  fade.onEdit('type');
  assert.equal(fade.isFaded(), true);
});
