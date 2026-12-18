// Word-level diff for comparing an alternative against the original variant in place.
// Uses the same Unicode-aware tokenizer as trim.js so words, apostrophes, hyphens,
// whitespace, and punctuation align cleanly in English, Spanish, and other scripts.

import { tokenize } from './trim.js';

const MAX_CELLS = 250000;

function mergeRuns(ops) {
  const runs = [];
  for (const op of ops) {
    if (!op.text) continue;
    const last = runs[runs.length - 1];
    if (last && last.kind === op.kind) last.text += op.text;
    else runs.push({ kind: op.kind, text: op.text });
  }
  return runs;
}

/**
 * Computes a word-level diff between `before` and `after`.
 * @returns {Array<{ kind: 'same' | 'del' | 'add', text: string }>}
 */
export function diffWords(before, after) {
  if (before === after) return before ? [{ kind: 'same', text: before }] : [];
  const a = tokenize(before);
  const b = tokenize(after);
  if (a.length === 0) return [{ kind: 'add', text: after }];
  if (b.length === 0) return [{ kind: 'del', text: before }];

  // Trim shared prefix and suffix first to shrink the DP table on long paragraphs.
  let head = 0;
  const minLen = Math.min(a.length, b.length);
  while (head < minLen && a[head] === b[head]) head += 1;
  let tail = 0;
  while (tail < minLen - head && a[a.length - 1 - tail] === b[b.length - 1 - tail]) tail += 1;

  const prefix = a.slice(0, head).join('');
  const suffix = tail > 0 ? a.slice(a.length - tail).join('') : '';
  const midA = a.slice(head, a.length - tail);
  const midB = b.slice(head, b.length - tail);

  const ops = [];
  if (prefix) ops.push({ kind: 'same', text: prefix });

  if (midA.length === 0) {
    if (midB.length) ops.push({ kind: 'add', text: midB.join('') });
  } else if (midB.length === 0) {
    ops.push({ kind: 'del', text: midA.join('') });
  } else if (midA.length * midB.length > MAX_CELLS) {
    // Extremely long rewritten passages fall back to whole-middle del + add.
    ops.push({ kind: 'del', text: midA.join('') }, { kind: 'add', text: midB.join('') });
  } else {
    const m = midA.length;
    const n = midB.length;
    const cols = n + 1;
    const dp = new Uint32Array((m + 1) * cols);
    for (let i = m - 1; i >= 0; i--) {
      const row = i * cols;
      const nextRow = (i + 1) * cols;
      for (let j = n - 1; j >= 0; j--) {
        if (midA[i] === midB[j]) dp[row + j] = dp[nextRow + j + 1] + 1;
        else {
          const down = dp[nextRow + j];
          const right = dp[row + j + 1];
          dp[row + j] = down >= right ? down : right;
        }
      }
    }
    let i = 0;
    let j = 0;
    while (i < m && j < n) {
      if (midA[i] === midB[j]) {
        ops.push({ kind: 'same', text: midA[i] });
        i += 1;
        j += 1;
      } else if (dp[(i + 1) * cols + j] >= dp[i * cols + j + 1]) {
        ops.push({ kind: 'del', text: midA[i] });
        i += 1;
      } else {
        ops.push({ kind: 'add', text: midB[j] });
        j += 1;
      }
    }
    while (i < m) ops.push({ kind: 'del', text: midA[i++] });
    while (j < n) ops.push({ kind: 'add', text: midB[j++] });
  }

  if (suffix) ops.push({ kind: 'same', text: suffix });
  return mergeRuns(ops);
}
