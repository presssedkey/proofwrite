// What the app asks the model. Pure functions: they take text and return the messages,
// limits and (for Proof) the JSON shape the answer must have. Nothing here talks to the
// network; the shell does that with the key the page never sees.

import { countWords } from '../doc/text.js';
import { trimUnits } from '../doc/trim.js';

export const SUGGESTION_COUNTS = { word: 5, sentence: 3, paragraph: 3 };
const TOKEN_FLOORS = { word: 120, sentence: 400, paragraph: 1500 };
const ALTERNATIVES_EFFORT = { word: 'low', sentence: 'low', paragraph: 'medium' };
// A model that reasons thinks before it answers, and its thinking counts against the same
// limit. `muse-spark-open` thought past 480 tokens before it gave five words for one word.
// So a request for alternatives has room to think as well, scaled up for medium-effort calls.
const ALTERNATIVES_THINKING = (words, effort) => (effort === 'medium' ? 2000 + 6 * words : 1000 + 4 * words);

export const TRIM_LEVELS = [
  { id: 'slight', label: 'Slight trim', percent: 10 },
  { id: 'tighten', label: 'Tighten more', percent: 20 },
  { id: 'sharper', label: 'Even sharper', percent: 30 },
  { id: 'half', label: 'Cut in half', percent: 50 },
];

export const PROOF_KINDS = ['typos', 'weak', 'long', 'convoluted', 'tone', 'filler', 'trim'];
const PROOF_EFFORT = {
  trim: 'medium',
  typos: 'low',
  weak: 'medium',
  long: 'low',
  convoluted: 'low',
  tone: 'medium',
  filler: 'low',
};

// --- alternatives -------------------------------------------------------------------------

const ALTERNATIVES_SYSTEM =
  'You help a writer try other ways to say something. Write in the exact language and regional register of the draft. Prefer plain, concrete, natural phrasing in the writer’s own voice — never generic AI clichés, inflated vocabulary, or stock transitions. Reply with the alternatives only: one per line, with no numbering, no bullets, no quotation marks and no commentary.';

// The target is marked with double square brackets, so any already in the text are opened
// up first and cannot be mistaken for the mark.
const defuse = (text) => text.replace(/\[\[/g, '[ [').replace(/\]\]/g, '] ]');

function alreadyHave(existing, omit = null) {
  const skip = omit === null ? null : omit.trim().toLowerCase();
  const others = existing
    .map((v) => v.trim())
    .filter((v) => Boolean(v) && (skip === null || v.toLowerCase() !== skip));
  return others.length ? `\nThe writer already has these, so do not repeat them:\n${others.map((v) => `- ${v}`).join('\n')}` : '';
}

function surroundingContext(context) {
  if (!context) return '';
  const parts = [];
  if (context.title) parts.push(`Title:\n${defuse(context.title)}`);
  if (context.before?.length) parts.push(`Preceding:\n${context.before.map(defuse).join('\n\n')}`);
  if (context.after?.length) parts.push(`Following:\n${context.after.map(defuse).join('\n\n')}`);
  if (!parts.length) return '';
  return [
    'Surrounding context from the draft (read-only — use it to match voice, meaning, and flow; do not rewrite it):',
    '',
    parts.join('\n\n'),
    '',
  ].join('\n');
}

/**
 * A request for alternatives to `paragraph.slice(start, end)`.
 * @param scope 'word' | 'sentence' | 'paragraph'
 * @param existing the variants the group already holds, including the one showing
 * @param context optional read-only surrounding document context `{ title?, before?, after?, isHeading? }`
 * @returns {{messages: Array<{role, content}>, maxTokens: number, effort: string, count: number}}
 */
export function alternativesRequest({ scope, paragraph, start, end, existing = [], context = null }) {
  const count = SUGGESTION_COUNTS[scope];
  const effort = ALTERNATIVES_EFFORT[scope] ?? 'low';
  const target = paragraph.slice(start, end);
  const marked = `${defuse(paragraph.slice(0, start))}[[${defuse(target)}]]${defuse(paragraph.slice(end))}`;
  const around = surroundingContext(context);
  const headingNote = context?.isHeading ? ' The marked text is a heading or title — write heading/title options, not full sentences.' : '';
  let content;

  if (scope === 'word') {
    content = [
      ...(around ? [around] : []),
      `A ${context?.isHeading ? 'heading' : 'paragraph'} from a draft. The writer wants alternatives for the part marked with double square brackets.${headingNote}`,
      '',
      marked,
      '',
      `Give ${count} alternatives for the marked part.`,
      '- Each must drop into its place with no other change to the sentence: same part of speech, same tense, gender, and number.',
      '- Keep the meaning the sentence needs, and the register and language of the writing around it. Prefer plain, natural words over showy or textbook synonyms.',
      '- Spread the options across distinct nuances (e.g. more direct, more concrete, slightly sharper or softer) rather than near-identical synonyms. A short phrase is fine where a single word will not do.',
      '- Use lower case unless the marked part is capitalized.',
      alreadyHave(existing),
    ].join('\n');
  } else if (scope === 'sentence') {
    content = [
      ...(around ? [around] : []),
      `A ${context?.isHeading ? 'heading' : 'paragraph'} from a draft. The writer wants other ways to write the sentence marked with double square brackets.${headingNote}`,
      '',
      marked,
      '',
      `Give ${count} other versions of the marked sentence.`,
      '- Keep its meaning, its role between the sentences around it, and the writer’s voice and language.',
      '- Keep roughly its length. If it is a title or heading, write a title, not a full sentence.',
      '- Make the versions clearly different in structure or cadence: e.g. one tighter and more direct, one with a different opening or syntax, one more concrete or rhythmic.',
      '- Avoid AI clichés, melodrama, and stock transitions.',
      alreadyHave(existing),
    ].join('\n');
  } else {
    content = [
      ...(around ? [around] : []),
      `A ${context?.isHeading ? 'heading' : 'paragraph'} from a draft. The writer wants other versions of the whole ${context?.isHeading ? 'heading' : 'paragraph'}, which is marked with double square brackets.${headingNote}`,
      '',
      marked,
      '',
      `Give ${count} other versions of the ${context?.isHeading ? 'heading' : 'paragraph'}.`,
      '- Make the same points in the writer’s own voice and language.',
      '- Keep to about the same length, or shorter.',
      '- Write each version on a single line, with no line breaks inside it.',
      '- Make the versions genuinely distinct in angle or rhythm: e.g. one tighter and punchier, one reordered around its strongest point, one more concrete and natural.',
      '- Avoid AI clichés, generic filler, and over-polished corporate prose.',
      alreadyHave(existing, target),
    ].join('\n');
  }

  // Room for every version of a long target, at roughly four characters per token.
  const needed = Math.ceil(((target.length / 4) * count * 1.4) / 10) * 10 + 80;
  return {
    messages: [
      { role: 'system', content: ALTERNATIVES_SYSTEM },
      { role: 'user', content: content.trimEnd() },
    ],
    maxTokens: Math.max(TOKEN_FLOORS[scope], needed) + ALTERNATIVES_THINKING(countWords(paragraph), effort),
    effort,
    count,
  };
}

// --- Proof --------------------------------------------------------------------------------

const object = (properties) => ({
  type: 'object',
  properties,
  required: Object.keys(properties),
  additionalProperties: false,
});
const listOf = (name, properties) => object({ [name]: { type: 'array', items: object(properties) } });

const SCHEMAS = {
  trim: listOf('sentences', { s: { type: 'integer' }, text: { type: 'string' }, need: { type: 'integer' } }),
  marks: listOf('marks', { n: { type: 'integer' }, text: { type: 'string' }, reason: { type: 'string' } }),
  typos: listOf('fixes', { n: { type: 'integer' }, find: { type: 'string' }, replace: { type: 'string' }, reason: { type: 'string' } }),
};

const MARK_TASKS = {
  weak: {
    task: 'Find the weakest sentences: the ones that say least, repeat what has already been said nearby, or could be dropped without hurting the piece’s meaning or flow. Do not flag short punchy transitions or intentional refrains that earn their keep.',
    unit: 'Quote each whole sentence.',
  },
  long: {
    task: 'Find sentences that run too long and lose the thread: overloaded with clauses, tangents, or nested qualifiers so a reader has to backtrack. Do not flag a long sentence that is well-paced, clear, and easy to follow in one pass.',
    unit: 'Quote each whole sentence.',
  },
  convoluted: {
    task: 'Find convoluted sentences: tangled syntax, buried subjects, double negatives, or stacked prepositional phrases that make a simple point hard to untangle. Do not flag plain sentences just because the idea itself is nuanced.',
    unit: 'Quote each whole sentence.',
  },
  tone: {
    task: 'Find words or short phrases that clash with the register of the rest of the piece: noticeably stiffer, more bureaucratic, more technical, or more casual than the surrounding voice. Do not flag dialogue, direct quotes, or domain terms the topic requires.',
    unit: 'Quote only the word or phrase.',
  },
  filler: {
    task: 'Find hedges and filler that weaken or pad without adding meaning (such as "kind of", "basically", "really", "I think", "in order to", or their equivalents in the draft’s language). Do not flag words inside dialogue/quotes, qualifiers that carry real precision, or frequency/negation words whose removal changes truth or meaning (such as "rarely", "usually", "sometimes", "never").',
    unit: 'Quote only each individual filler word or phrase separately — never span across content words to join two fillers.',
  },
};

const formatHeading = ({ level = 1, text }) => `${'#'.repeat(Math.max(1, level))} ${text}`;

function interleaveHeadings(items, headings, renderItem, separator) {
  if (!headings?.length) return items.map(renderItem).join(separator);
  const byBefore = new Map();
  const trailing = [];
  for (const h of headings) {
    if (!h?.text) continue;
    if (h.before == null) {
      trailing.push(formatHeading(h));
    } else {
      const list = byBefore.get(h.before) ?? [];
      list.push(formatHeading(h));
      byBefore.set(h.before, list);
    }
  }
  const chunks = [];
  for (const item of items) {
    const before = byBefore.get(item.n);
    if (before) chunks.push(...before);
    chunks.push(renderItem(item));
  }
  if (trailing.length) chunks.push(...trailing);
  return chunks.join(separator);
}

const numbered = (paragraphs, headings) => interleaveHeadings(paragraphs, headings, (p) => `[${p.n}] ${p.text}`, '\n');

// What the model thinks before it answers is counted against the same limit as the answer.
// Measured on glm-5.3-flash at low effort: asked what each sentence could lose, it mostly
// answers at once (1 to 11 tokens of thought) and now and then thinks first, 1,281 tokens
// over 491 words; a marking pass over 164 words thought for up to 400; and with no room for
// its thinking it answers nothing. Medium-effort editorial passes get extra thinking budget.
const THINKING = {
  trim: (words) => 3000 + 8 * words,
  mark: (words, effort) => (effort === 'medium' ? 2000 + 6 * words : 1000 + 4 * words),
};
const MOST_TOKENS = 32000;
const room = (answer, thinking) => Math.min(MOST_TOKENS, Math.max(600, answer) + thinking);

/**
 * A request for one Proof pass over the document.
 *
 * A trim is one question whatever the level: of every sentence, what it could lose and how
 * much the piece needs it. How much is then cut is counted by the app (doc/trim.js), so
 * the one answer serves all four levels. Asked instead to cut to a number of words, a
 * model that reasons spends a minute or more on the arithmetic for each level, and on a
 * draft of any length comes back far short.
 *
 * @param kind one of PROOF_KINDS
 * @param paragraphs [{ n, text }]: the paragraphs offered to the model, numbered
 * @param options optional `{ headings?: Array<{ before: number | null, level: number, text: string }> }`
 * @returns {{messages, maxTokens: number, effort: string, schema: object}}
 */
export function proofRequest(kind, paragraphs, options = {}) {
  const headings = kind === 'typos' ? [] : (options?.headings ?? []).filter((h) => h?.text);
  const hasHeadings = headings.length > 0;
  const draft = numbered(paragraphs, headings);
  const words = paragraphs.reduce((sum, p) => sum + countWords(p.text), 0);
  const chars = paragraphs.reduce((sum, p) => sum + p.text.length, 0);
  const effort = PROOF_EFFORT[kind] ?? 'low';

  if (kind === 'trim') {
    const units = trimUnits(paragraphs);
    const sentences = interleaveHeadings(
      paragraphs,
      headings,
      (p) => units.filter((unit) => unit.n === p.n).map((unit) => `[${unit.s}] ${unit.text}`).join('\n'),
      '\n\n',
    );
    return {
      messages: [
        { role: 'system', content: 'You are a careful copy editor. You shorten writing only by deleting. You never add, replace or reorder words.' },
        {
          role: 'user',
          content: [
            'Below is a draft, one numbered sentence per line, with a blank line between paragraphs. The writer wants it shorter and has not said by how much: it may be a tenth, it may be half.',
            ...(hasHeadings ? ['Unnumbered lines starting with # are section headings shown for context only — skip them and only return entries for the numbered sentences.'] : []),
            '',
            'Go through it a sentence at a time. For every sentence, in order, give:',
            '- text: the sentence with what it can lose deleted: filler, hedges, throat-clearing, asides, words that say again what has been said. If it can lose nothing, give it as it is.',
            '- need: how much the piece needs the sentence at all, from 1 to 5. 1: the piece is better without it. 2: little would be lost. 3: it adds something, but the piece stands without it. 4: the piece would be poorer without it. 5: the piece does not work without it.',
            '',
            'Rules:',
            '- Deletion only. A shortened sentence is the original with words deleted: every word and punctuation mark it keeps must be exactly as written, in the same language and order. Do not add, change, or move a word. You may change the capital letter of the word that now starts it, and nothing else.',
            '- If removing a word would force changing another word’s grammar (such as verb agreement or an article), keep that phrase intact instead of rewording it.',
            '- A shortened sentence must be grammatical and read naturally, by itself and in its place.',
            '- Be hard on the draft. Most sentences can lose a word or two. To halve it about half of its sentences would have to go, so use the whole scale in every paragraph, and give a 5 to no more than one sentence in three.',
            '- Do not count words. How much goes is worked out afterward, from what you say here.',
            '- Verify every deletion-only sentence before answering, and return a single final JSON object with no commentary or self-correction.',
            '',
            sentences,
          ].join('\n'),
        },
      ],
      // The answer is every sentence over again, with two numbers beside each.
      maxTokens: room(Math.ceil(chars / 3) + 12 * units.length + 400, THINKING.trim(words)),
      effort,
      schema: SCHEMAS.trim,
    };
  }

  if (kind === 'typos') {
    return {
      messages: [
        { role: 'system', content: 'You are a careful proofreader. You point at objective mistakes and give the correction. You do not restyle or rephrase.' },
        {
          role: 'user',
          content: [
            'Below is a draft, one numbered paragraph per line. Find mistakes in spelling and punctuation: typos, misspellings, doubled words, missing or misplaced punctuation, wrong apostrophes or accent marks.',
            '',
            'Do not flag style, word choice, intentional voice, proper nouns, product names, domain/technical terms, or regional spelling variants (e.g. US vs UK English, Latin American vs Iberian Spanish). If there are no mistakes, return an empty list.',
            '',
            'For each mistake give its paragraph number, the smallest passage that contains it copied exactly as written, the corrected passage, and a reason written strictly in the language of the draft itself (English for an English draft, Spanish for a Spanish draft, etc.; at most ten words).',
            '',
            draft,
          ].join('\n'),
        },
      ],
      maxTokens: room(Math.ceil(chars / 6) + 400, THINKING.mark(words, effort)),
      effort,
      schema: SCHEMAS.typos,
    };
  }

  const mark = MARK_TASKS[kind];
  if (!mark) throw new Error(`unknown Proof pass: ${kind}`);
  const limit = Math.max(3, Math.min(12, Math.ceil(paragraphs.length * 0.75)));
  return {
    messages: [
      { role: 'system', content: 'You are a careful editor. You point at passages and say why, in the same language as the draft. You never rewrite them.' },
      {
        role: 'user',
        content: [
          `Below is a draft, one numbered paragraph per line. ${mark.task}`,
          ...(hasHeadings ? ['Unnumbered lines starting with # are section headings shown for context only — do not mark them; only mark passages inside the numbered paragraphs.'] : []),
          '',
          `${mark.unit} Copy each passage exactly as it appears, character for character, and give its paragraph number and a concrete reason written strictly in the language of the draft itself (English for an English draft, Spanish for a Spanish draft, etc.; at most twelve words).`,
          `Mark at most ${limit} passages, choosing only the ones that genuinely matter. Never pad the list — if the draft is clean, return an empty list.`,
          '',
          draft,
        ].join('\n'),
      },
    ],
    maxTokens: room(Math.ceil(chars / 4) + 400, THINKING.mark(words, effort)),
    effort,
    schema: SCHEMAS.marks,
  };
}
