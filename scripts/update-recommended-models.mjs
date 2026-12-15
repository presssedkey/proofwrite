#!/usr/bin/env node
/**
 * Fetches live writing benchmark data from EQ-Bench (Creative Writing v3 &
 * Longform) and The Slop Index (mechanical slop + blind human Elo), applies
 * strict high-precision filters suited to Proofwrite, and optionally updates
 * `RECOMMENDED_WRITING_FAMILIES` in `src-tauri/src/providers.rs`.
 *
 * Philosophy: precision over recall — better to recommend fewer models (or none
 * for a given provider) than to recommend a sloppy, bloated, or superseded one.
 *
 * Usage:
 *   node scripts/update-recommended-models.mjs                     # dry-run table & diff
 *   node scripts/update-recommended-models.mjs --write             # update providers.rs if families changed
 *   node scripts/update-recommended-models.mjs --write --force-write  # refresh comments even if families unchanged
 *   node scripts/update-recommended-models.mjs --write --report-file /tmp/report.md
 *   node scripts/update-recommended-models.mjs --json              # machine-readable JSON output
 */

import fs from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..');
const PROVIDERS_RS = path.join(REPO_ROOT, 'src-tauri', 'src', 'providers.rs');

const SOURCES = {
  eqBenchCw: 'https://eqbench.com/creative_writing.js',
  eqBenchLongform: 'https://eqbench.com/creative_writing_longform.js',
  slopBench: 'https://theslopindex.com/bench.json',
  slopCrowd: 'https://theslopindex.com/api/leaderboard?mode=v1',
};

const BEGIN_MARKER = '// BEGIN RECOMMENDED_WRITING_FAMILIES';
const END_MARKER = '// END RECOMMENDED_WRITING_FAMILIES';

/** Hard cap on curated writing families so dropdowns stay focused. */
export const MAX_RECOMMENDED = 10;

/** Minimum row floors per upstream source to catch broken scrapes or blocks. */
export const MIN_SOURCE_ROWS = {
  eqCw: 25,
  slopModels: 25,
  slopCrowd: 25,
};

/** Recognized model family prefixes shipped or routed by Proofwrite. */
const RECOGNIZED_PREFIXES = [
  'claude-',
  'gpt-',
  'gemini-',
  'grok-',
  'glm-',
  'kimi-',
  'deepseek-',
  'qwen',
  'mistral-',
  'llama-',
];

/** Excluded variant tokens that should never qualify as interactive writing models. */
const EXCLUDED_TOKENS = new Set([
  'batch',
  'tee',
  'exacto',
  'vision',
  'orchestrator',
  'legal',
  'flashx',
  'audio',
  'image',
  'embed',
  'embedding',
  'realtime',
  'transcribe',
  'tts',
  'moderation',
  'antislop',
  'thinking',
]);

const clamp = (lo, hi, value) => Math.max(lo, Math.min(hi, value));

/**
 * Strips vendor prefixes, leading `*`, and `:tag` suffixes, normalizing separators to `-`.
 */
export function normalizeModelSlug(raw) {
  const cleaned = String(raw || '')
    .trim()
    .replace(/^\*/, '');
  const afterSlash = cleaned.includes('/') ? cleaned.slice(cleaned.lastIndexOf('/') + 1) : cleaned;
  const base = afterSlash.split(':')[0];
  return base
    .toLowerCase()
    .replace(/[._\s]+/g, '-')
    .replace(/-+/g, '-')
    .replace(/^-|-$/g, '');
}

/**
 * Rule-based family normalization (no hardcoded version numbers): strips dated
 * snapshots, preview/latest tags, and `-pro`/`-prime` tier suffixes so benchmark
 * IDs match across OpenRouter, direct APIs, and local CLIs while keeping
 * distinct generations (e.g. `kimi-k3-1` vs `kimi-k3`) separate.
 */
export function toModelFamily(raw) {
  let slug = normalizeModelSlug(raw);
  if (!RECOGNIZED_PREFIXES.some((p) => slug.startsWith(p))) return null;

  const tokens = slug.split('-');
  if (tokens.some((t) => EXCLUDED_TOKENS.has(t))) return null;

  slug = slug
    .replace(/-\d{4}-\d{2}-\d{2}$/, '')
    .replace(/-\d{8}$/, '')
    .replace(/-\d{4}$/, '')
    .replace(/-(preview|exp|beta|latest)$/, '')
    .replace(/-(pro|prime)$/, '');

  if ((slug.startsWith('glm-') || slug.startsWith('deepseek-')) && slug.includes('-flash')) {
    return null;
  }

  return slug || null;
}

/**
 * Extracts a template-literal CSV table embedded in an EQ-Bench JS file.
 */
export function parseEqBenchCsv(jsText, varName) {
  const re = new RegExp(`${varName}\\s*=\\s*\`([\\s\\S]*?)\``);
  const match = jsText.match(re);
  if (!match) {
    throw new Error(`Could not find ${varName} CSV block in EQ-Bench payload`);
  }
  const lines = match[1]
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter(Boolean);
  if (lines.length < 2) return [];
  const headers = lines[0].split(',').map((h) => h.trim());
  return lines.slice(1).map((line, index) => {
    const cols = line.split(',');
    const row = { rank: index + 1 };
    for (let i = 0; i < headers.length; i += 1) {
      const val = (cols[i] ?? '').trim();
      const num = Number(val);
      row[headers[i]] = val !== '' && !Number.isNaN(num) && i > 0 ? num : val;
    }
    return row;
  });
}

/**
 * Merges EQ-Bench CW v3, EQ-Bench Longform, and The Slop Index into strictly
 * vetted family records for Proofwrite:
 *  - Zero superseded models (no loopholes)
 *  - Zero cross-variant "Frankenstein" metric mixing
 *  - Hard anti-slop & conciseness vetoes on every benchmark a model appears on
 *  - Relative rank/percentile excellence gates (immune to Elo inflation)
 *  - Normalized 0–100 weighted average across available benchmarks (no missing-data penalty)
 */
export function rankWritingFamilies({ eqCwRows, eqLongformRows, slopModels, slopCrowdRows }) {
  const crowdById = new Map();
  const crowdRankById = new Map();
  const crowdElos = [];
  (slopCrowdRows || []).forEach((r, idx) => {
    if (r?.model != null && typeof r.elo === 'number') {
      crowdById.set(r.model, r.elo);
      crowdRankById.set(r.model, idx + 1);
      crowdElos.push(r.elo);
    }
  });
  crowdElos.sort((a, b) => a - b);
  const medianHumanElo = crowdElos.length ? crowdElos[Math.floor(crowdElos.length / 2)] : 1500;
  const totalCrowd = Math.max(1, (slopCrowdRows || []).length);
  const totalEq = Math.max(1, (eqCwRows || []).length);

  /** @type {Map<string, any>} */
  const families = new Map();
  const ensure = (family) => {
    if (!families.has(family)) {
      families.set(family, {
        family,
        slopActive: [],
        slopSupersededCount: 0,
        eqBest: null,
        lfBest: null,
      });
    }
    return families.get(family);
  };

  for (const m of slopModels || []) {
    const fam = toModelFamily(m.id || m.name);
    if (!fam) continue;
    const rec = ensure(fam);
    if (m.superseded_by) {
      rec.slopSupersededCount += 1;
      continue;
    }
    rec.slopActive.push({
      id: m.id,
      essaySlop: m.essay,
      conciseness: m.conciseness,
      tells: m.tells,
      humanElo: crowdById.get(m.id) ?? null,
      humanRank: crowdRankById.get(m.id) ?? null,
      blendedPrice: m.blended ?? null,
    });
  }

  for (const row of eqCwRows || []) {
    const fam = toModelFamily(row.model_name);
    if (!fam) continue;
    const rec = ensure(fam);
    if (!rec.eqBest || row.elo_score > rec.eqBest.eqElo) {
      rec.eqBest = {
        eqElo: row.elo_score,
        eqRank: row.rank,
        eqSlop: row.slop_score,
      };
    }
  }

  const sortedLongform = [...(eqLongformRows || [])]
    .filter((r) => typeof r.overall_score_100 === 'number')
    .sort((a, b) => b.overall_score_100 - a.overall_score_100)
    .map((r, i) => ({ ...r, rank: i + 1 }));

  for (const row of sortedLongform) {
    const fam = toModelFamily(row.model_name);
    if (!fam) continue;
    const rec = ensure(fam);
    if (!rec.lfBest || row.overall_score_100 > rec.lfBest.longformScore) {
      rec.lfBest = {
        longformScore: row.overall_score_100,
        longformRank: row.rank,
        longformSlop: row.slop_score,
      };
    }
  }

  const qualified = [];
  for (const rec of families.values()) {
    // 1. Never recommend a family that Slop Index marks superseded with no active variant.
    if (rec.slopSupersededCount > 0 && rec.slopActive.length === 0) continue;

    // 2. Pick ONE complete active Slop Index variant that clears the anti-slop/conciseness bar.
    const cleanActiveSlop =
      rec.slopActive
        .filter(
          (v) =>
            typeof v.essaySlop === 'number' &&
            v.essaySlop <= 28.0 &&
            typeof v.conciseness === 'number' &&
            v.conciseness <= 18.0,
        )
        .sort((a, b) => (b.humanElo ?? -1) - (a.humanElo ?? -1))[0] ?? null;

    // If active on Slop Index and NO active variant is clean and concise, veto the family.
    if (rec.slopActive.length > 0 && !cleanActiveSlop) continue;

    // 3. Hard anti-slop vetoes on EQ-Bench whenever tested there.
    if (rec.eqBest && rec.eqBest.eqSlop > 11.5) continue;
    if (rec.lfBest && rec.lfBest.longformSlop > 11.5) continue;

    const humanPct =
      cleanActiveSlop?.humanRank != null
        ? 1 - (cleanActiveSlop.humanRank - 1) / Math.max(1, totalCrowd - 1)
        : null;
    const eqPct =
      rec.eqBest?.eqRank != null
        ? 1 - (rec.eqBest.eqRank - 1) / Math.max(1, totalEq - 1)
        : null;

    // 4. Relative excellence gates (precision over recall — no padding).
    const passesSlopElite =
      cleanActiveSlop !== null &&
      cleanActiveSlop.humanElo !== null &&
      cleanActiveSlop.humanElo >= medianHumanElo &&
      humanPct >= 0.65 &&
      (eqPct === null || eqPct >= 0.85);

    const passesEqElite =
      rec.eqBest !== null &&
      rec.eqBest.eqRank <= 10 &&
      (cleanActiveSlop === null ||
        (cleanActiveSlop.humanElo !== null && cleanActiveSlop.humanElo >= medianHumanElo));

    if (!passesSlopElite && !passesEqElite) continue;

    // 5. Normalized 0–100 weighted average across available benchmarks (Slop Index primary).
    let weightedSum = 0;
    let totalWeight = 0;
    if (cleanActiveSlop && humanPct !== null) {
      const slopScore =
        0.5 * (humanPct * 100) +
        0.3 * clamp(0, 100, ((32 - cleanActiveSlop.essaySlop) / 20) * 100) +
        0.2 * clamp(0, 100, ((20 - cleanActiveSlop.conciseness) / 20) * 100);
      weightedSum += 0.6 * slopScore;
      totalWeight += 0.6;
    }
    if (rec.eqBest && eqPct !== null) {
      const eqScore =
        0.65 * (eqPct * 100) +
        0.35 * clamp(0, 100, ((14 - rec.eqBest.eqSlop) / 10) * 100);
      weightedSum += 0.4 * eqScore;
      totalWeight += 0.4;
    }

    let score = totalWeight > 0 ? weightedSum / totalWeight : 0;
    if (cleanActiveSlop && rec.eqBest) score += 4.0; // corroborated across both benchmarks
    if (rec.lfBest && rec.lfBest.longformRank <= 5) score += 2.0;

    qualified.push({
      family: rec.family,
      eqElo: rec.eqBest?.eqElo ?? null,
      eqRank: rec.eqBest?.eqRank ?? null,
      eqSlop: rec.eqBest?.eqSlop ?? null,
      longformScore: rec.lfBest?.longformScore ?? null,
      longformRank: rec.lfBest?.longformRank ?? null,
      essaySlop: cleanActiveSlop?.essaySlop ?? null,
      conciseness: cleanActiveSlop?.conciseness ?? null,
      humanElo: cleanActiveSlop?.humanElo ?? null,
      humanRank: cleanActiveSlop?.humanRank ?? null,
      blendedPrice: cleanActiveSlop?.blendedPrice ?? null,
      proofwriteScore: Number(score.toFixed(1)),
    });
  }

  qualified.sort((a, b) => b.proofwriteScore - a.proofwriteScore || a.family.localeCompare(b.family));
  return qualified.slice(0, MAX_RECOMMENDED);
}

/**
 * Validates upstream dataset health and churn limits before writing changes.
 */
export function validateRunHealth({ eqCwRows, slopModels, slopCrowdRows, previous, next, allowLargeChurn = false }) {
  if ((eqCwRows?.length ?? 0) < MIN_SOURCE_ROWS.eqCw) {
    throw new Error(`EQ-Bench CW returned only ${eqCwRows?.length ?? 0} rows (expected >= ${MIN_SOURCE_ROWS.eqCw})`);
  }
  if ((slopModels?.length ?? 0) < MIN_SOURCE_ROWS.slopModels) {
    throw new Error(`Slop Index bench.json returned only ${slopModels?.length ?? 0} models (expected >= ${MIN_SOURCE_ROWS.slopModels})`);
  }
  if ((slopCrowdRows?.length ?? 0) < MIN_SOURCE_ROWS.slopCrowd) {
    throw new Error(`Slop Index leaderboard returned only ${slopCrowdRows?.length ?? 0} rows (expected >= ${MIN_SOURCE_ROWS.slopCrowd})`);
  }
  if ((next?.length ?? 0) < 2) {
    throw new Error(`Only ${next?.length ?? 0} families qualified (expected >= 2); aborting to avoid wiping list`);
  }
  if (!allowLargeChurn && previous.length >= 4) {
    const kept = previous.filter((f) => next.includes(f)).length;
    const droppedRatio = (previous.length - kept) / previous.length;
    if (droppedRatio > 0.6) {
      throw new Error(
        `Excessive churn: ${previous.length - kept} of ${previous.length} previous families dropped (${Math.round(droppedRatio * 100)}%). Re-run with --allow-large-churn if expected.`,
      );
    }
  }
}

export function familiesChanged(previous, next) {
  if (previous.length !== next.length) return true;
  return previous.some((fam, i) => fam !== next[i]);
}

function formatComment(rec) {
  const parts = [];
  if (rec.eqElo !== null) {
    parts.push(`EQ-Bench #${rec.eqRank} (${Math.round(rec.eqElo)} Elo, ${rec.eqSlop.toFixed(2)} slop)`);
  }
  if (rec.longformScore !== null && rec.longformRank <= 5) {
    parts.push(`Longform #${rec.longformRank} (${rec.longformScore.toFixed(1)})`);
  }
  if (rec.essaySlop !== null) {
    const slopBits = [`${rec.essaySlop.toFixed(1)} essay slop`, `${rec.conciseness.toFixed(1)} conciseness`];
    if (rec.humanElo !== null) slopBits.push(`${Math.round(rec.humanElo)} human Elo`);
    parts.push(`Slop Index ${slopBits.join(', ')}`);
  }
  if (rec.blendedPrice !== null) {
    parts.push(`$${rec.blendedPrice.toFixed(2)}/1M`);
  }
  return parts.join(' · ');
}

export function renderRustRecommendedBlock(ranked) {
  const maxLen = Math.max(...ranked.map((r) => r.family.length + 2), 18);
  const entries = ranked.map((r) => {
    const quoted = `"${r.family}",`;
    const pad = ' '.repeat(Math.max(1, maxLen + 2 - quoted.length));
    return `    ${quoted}${pad}// ${formatComment(r)}`;
  });
  return [
    BEGIN_MARKER,
    'pub const RECOMMENDED_WRITING_FAMILIES: &[&str] = &[',
    ...entries,
    '];',
    END_MARKER,
  ].join('\n');
}

export function extractCurrentFamilies(rustSource) {
  const start = rustSource.indexOf(BEGIN_MARKER);
  const end = rustSource.indexOf(END_MARKER);
  if (start === -1 || end === -1 || end < start) return [];
  const block = rustSource.slice(start, end);
  return [...block.matchAll(/"([a-z0-9-]+)"/g)].map((m) => m[1]);
}

export function replaceRecommendedBlock(rustSource, ranked) {
  const start = rustSource.indexOf(BEGIN_MARKER);
  const end = rustSource.indexOf(END_MARKER);
  if (start === -1 || end === -1 || end < start) {
    throw new Error(`Markers ${BEGIN_MARKER} / ${END_MARKER} not found in providers.rs`);
  }
  const replacement = renderRustRecommendedBlock(ranked);
  return rustSource.slice(0, start) + replacement + rustSource.slice(end + END_MARKER.length);
}

async function fetchText(url, { retries = 3, timeoutMs = 15000 } = {}) {
  let lastError;
  for (let attempt = 1; attempt <= retries; attempt += 1) {
    try {
      const res = await fetch(url, {
        headers: { 'User-Agent': 'proofwrite-benchmark-sync/1.0 (+https://proofwrite.app)' },
        signal: AbortSignal.timeout(timeoutMs),
      });
      if (!res.ok) {
        const err = new Error(`HTTP ${res.status} fetching ${url}`);
        if (res.status >= 500 || res.status === 429) throw err;
        throw Object.assign(err, { fatal: true });
      }
      return await res.text();
    } catch (err) {
      lastError = err;
      if (err?.fatal || attempt === retries) break;
      await new Promise((resolve) => setTimeout(resolve, 1000 * 2 ** (attempt - 1)));
    }
  }
  throw lastError;
}

export function formatTable(ranked) {
  const header =
    '| # | Family | Prose Elo | Prose Slop | Essay Slop | Concise | Human Elo | $/1M | Score |';
  const sep = '|---:|---|---:|---:|---:|---:|---:|---:|---:|';
  const rows = ranked.map((r, i) => {
    const eqElo = r.eqElo !== null ? Math.round(r.eqElo) : '—';
    const eqSlop = r.eqSlop !== null ? r.eqSlop.toFixed(2) : '—';
    const essay = r.essaySlop !== null ? r.essaySlop.toFixed(1) : '—';
    const conc = r.conciseness !== null ? r.conciseness.toFixed(1) : '—';
    const hElo = r.humanElo !== null ? Math.round(r.humanElo) : '—';
    const price = r.blendedPrice !== null ? `$${r.blendedPrice.toFixed(2)}` : '—';
    return `| ${i + 1} | \`${r.family}\` | ${eqElo} | ${eqSlop} | ${essay} | ${conc} | ${hElo} | ${price} | ${r.proofwriteScore} |`;
  });
  return [header, sep, ...rows].join('\n');
}

export function formatMarkdownReport({ ranked, added, removed, date = new Date().toISOString().slice(0, 10) }) {
  const verifySection = added.length
    ? [
        '',
        '### Verify new candidates before merging',
        '',
        'Run the local EN/ES Proofwrite prompt benchmark against each added family (checks real latency, trim compliance, language match, and false positives):',
        '',
        '```bash',
        ...added.map((f) => `npm run bench:prompts -- --live --provider <provider> --model ${f}`),
        '```',
      ]
    : [];
  return [
    `Automated benchmark sync (${date}) from [EQ-Bench](https://eqbench.com/creative_writing.html) and [The Slop Index](https://theslopindex.com).`,
    '',
    `- **Added:** ${added.length ? added.map((f) => `\`${f}\``).join(', ') : '(none)'}`,
    `- **Removed:** ${removed.length ? removed.map((f) => `\`${f}\``).join(', ') : '(none)'}`,
    '',
    formatTable(ranked),
    ...verifySection,
    '',
    '_Generated by `npm run update-models -- --write` and verified with `npm test`._',
  ].join('\n');
}

function parseCliArgs(argv) {
  const flags = {
    write: false,
    forceWrite: false,
    allowLargeChurn: false,
    json: false,
    reportFile: null,
    summaryFile: null,
  };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--write') flags.write = true;
    else if (arg === '--force-write') flags.forceWrite = true;
    else if (arg === '--allow-large-churn') flags.allowLargeChurn = true;
    else if (arg === '--json') flags.json = true;
    else if (arg === '--report-file' && argv[i + 1]) {
      flags.reportFile = argv[i + 1];
      i += 1;
    } else if (arg === '--summary-file' && argv[i + 1]) {
      flags.summaryFile = argv[i + 1];
      i += 1;
    }
  }
  return flags;
}

async function main() {
  const flags = parseCliArgs(process.argv.slice(2));

  const [eqCwJs, eqLfJs, slopBenchRaw, slopCrowdRaw] = await Promise.all([
    fetchText(SOURCES.eqBenchCw),
    fetchText(SOURCES.eqBenchLongform),
    fetchText(SOURCES.slopBench),
    fetchText(SOURCES.slopCrowd),
  ]);

  const eqCwRows = parseEqBenchCsv(eqCwJs, 'leaderboardDataCreativeWritingV3');
  const eqLongformRows = parseEqBenchCsv(eqLfJs, 'leaderboardDataLongformV3');
  const slopBench = JSON.parse(slopBenchRaw);
  const slopCrowd = JSON.parse(slopCrowdRaw);
  const slopModels = slopBench.models || [];
  const slopCrowdRows = slopCrowd.rows || [];

  const ranked = rankWritingFamilies({
    eqCwRows,
    eqLongformRows,
    slopModels,
    slopCrowdRows,
  });

  const currentSource = await fs.readFile(PROVIDERS_RS, 'utf8');
  const previous = extractCurrentFamilies(currentSource);
  const next = ranked.map((r) => r.family);

  validateRunHealth({
    eqCwRows,
    slopModels,
    slopCrowdRows,
    previous,
    next,
    allowLargeChurn: flags.allowLargeChurn,
  });

  const added = next.filter((f) => !previous.includes(f));
  const removed = previous.filter((f) => !next.includes(f));
  const changed = familiesChanged(previous, next);
  let wrote = false;

  if (flags.write && (changed || flags.forceWrite)) {
    const updated = replaceRecommendedBlock(currentSource, ranked);
    await fs.writeFile(PROVIDERS_RS, updated, 'utf8');
    wrote = true;
  }

  if (flags.reportFile) {
    await fs.writeFile(flags.reportFile, formatMarkdownReport({ ranked, added, removed }), 'utf8');
  }
  if (flags.summaryFile) {
    await fs.writeFile(flags.summaryFile, `${JSON.stringify({ updated: wrote, changed, added, removed, ranked }, null, 2)}\n`, 'utf8');
  }

  if (flags.json) {
    console.log(JSON.stringify({ updated: wrote, changed, added, removed, ranked }, null, 2));
    return;
  }

  console.log(formatTable(ranked));
  console.log('');
  console.log(`Added:   ${added.length ? added.join(', ') : '(none)'}`);
  console.log(`Removed: ${removed.length ? removed.join(', ') : '(none)'}`);
  if (wrote) {
    console.log(`\nUpdated ${path.relative(REPO_ROOT, PROVIDERS_RS)} with ${ranked.length} recommended families.`);
  } else if (flags.write && !changed) {
    console.log('\nFamily list unchanged — skipped rewriting providers.rs (use --force-write to refresh comments).');
  } else {
    console.log('\nDry run only. Re-run with `--write` to update src-tauri/src/providers.rs.');
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch((err) => {
    console.error(`update-recommended-models failed: ${err.message}`);
    process.exitCode = 1;
  });
}
