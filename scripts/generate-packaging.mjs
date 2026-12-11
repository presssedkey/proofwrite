#!/usr/bin/env node
import { createHash } from 'node:crypto';
import { mkdir, readdir, readFile, stat, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..');

const BINARY_EXTENSIONS = ['.dmg', '.pkg.tar.zst', '.deb', '.rpm', '.appimage'];

export function normalizeVersion(raw) {
  const version = String(raw || '').trim().replace(/^v/, '');
  if (!/^\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?$/.test(version)) {
    throw new Error(`Invalid release version: "${raw}"`);
  }
  return version;
}

export function renderTemplate(template, vars) {
  return template.replace(/\{\{([A-Z0-9_]+)\}\}/g, (match, key) => {
    if (!(key in vars)) {
      throw new Error(`Missing template variable: ${key}`);
    }
    return String(vars[key]);
  });
}

async function sha256File(filePath) {
  const buf = await readFile(filePath);
  return createHash('sha256').update(buf).digest('hex');
}

function isReleaseBinary(name) {
  const lower = name.toLowerCase();
  return BINARY_EXTENSIONS.some((ext) => lower.endsWith(ext));
}

export async function generatePackaging({
  version: rawVersion,
  distDir,
  outDir = distDir,
  repoRoot = REPO_ROOT,
}) {
  const version = normalizeVersion(rawVersion);
  await mkdir(outDir, { recursive: true });

  const entries = (await readdir(distDir)).sort();
  const artifacts = [];

  for (const name of entries) {
    if (!isReleaseBinary(name)) continue;
    const fullPath = path.join(distDir, name);
    const info = await stat(fullPath);
    if (!info.isFile()) continue;
    const sha256 = await sha256File(fullPath);
    artifacts.push({ name, sha256 });
  }

  if (artifacts.length === 0) {
    throw new Error(`No release artifacts found in ${distDir}`);
  }

  const checksumLines = artifacts.map(({ sha256, name }) => `${sha256}  ${name}`);
  const checksumPath = path.join(outDir, 'SHA256SUMS.txt');
  await writeFile(checksumPath, `${checksumLines.join('\n')}\n`, 'utf8');

  const generated = [checksumPath];

  const macos =
    artifacts.find((a) => a.name.toLowerCase().endsWith('.dmg') && a.name.toLowerCase().includes('universal')) ||
    artifacts.find((a) => a.name.toLowerCase().endsWith('.dmg'));

  if (macos) {
    const tmpl = await readFile(path.join(repoRoot, 'packaging/homebrew/proofwrite.rb.tmpl'), 'utf8');
    const rendered = renderTemplate(tmpl, {
      VERSION: version,
      MACOS_ASSET: macos.name,
      MACOS_SHA256: macos.sha256,
    });
    const outPath = path.join(outDir, 'proofwrite.rb');
    await writeFile(outPath, rendered, 'utf8');
    generated.push(outPath);
  }

  const arch = artifacts.find((a) => a.name.toLowerCase().endsWith('.pkg.tar.zst'));
  if (arch) {
    const pkgbuildTmpl = await readFile(
      path.join(repoRoot, 'packaging/aur/proofwrite-bin/PKGBUILD.tmpl'),
      'utf8',
    );
    const srcinfoTmpl = await readFile(
      path.join(repoRoot, 'packaging/aur/proofwrite-bin/.SRCINFO.tmpl'),
      'utf8',
    );
    const vars = {
      VERSION: version,
      ARCH_ASSET: arch.name,
      ARCH_SHA256: arch.sha256,
    };
    const pkgbuildOut = path.join(outDir, 'PKGBUILD');
    const srcinfoOut = path.join(outDir, '.SRCINFO');
    await writeFile(pkgbuildOut, renderTemplate(pkgbuildTmpl, vars), 'utf8');
    await writeFile(srcinfoOut, renderTemplate(srcinfoTmpl, vars), 'utf8');
    generated.push(pkgbuildOut, srcinfoOut);
  }

  return { version, artifacts, generated };
}

function parseCliArgs(argv) {
  const args = {};
  for (let i = 0; i < argv.length; i += 1) {
    const token = argv[i];
    if (token === '--version') args.version = argv[++i];
    else if (token === '--dist') args.distDir = argv[++i];
    else if (token === '--out') args.outDir = argv[++i];
    else throw new Error(`Unknown argument: ${token}`);
  }
  if (!args.version || !args.distDir) {
    throw new Error('Usage: node scripts/generate-packaging.mjs --version <semver> --dist <dir> [--out <dir>]');
  }
  return args;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const cliArgs = parseCliArgs(process.argv.slice(2));
  const result = await generatePackaging(cliArgs);
  console.log(`Generated packaging metadata for v${result.version}:`);
  for (const file of result.generated) {
    console.log(`  - ${file}`);
  }
}
