import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';

import { generatePackaging, normalizeVersion, renderTemplate } from '../../scripts/generate-packaging.mjs';
import { detectPlatform, initShortcutFilter } from '../../site/site.js';

test('normalizeVersion strips leading v and rejects invalid strings', () => {
  assert.equal(normalizeVersion('v0.1.0'), '0.1.0');
  assert.equal(normalizeVersion('1.2.3-beta.1'), '1.2.3-beta.1');
  assert.throws(() => normalizeVersion('not-a-version'));
});

test('renderTemplate substitutes variables and throws on missing keys', () => {
  assert.equal(renderTemplate('v{{VERSION}} {{NAME}}', { VERSION: '0.1.0', NAME: 'proofwrite' }), 'v0.1.0 proofwrite');
  assert.throws(() => renderTemplate('{{MISSING}}', {}));
});

test('generatePackaging creates SHA256SUMS, Homebrew cask, and AUR metadata', async () => {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'proofwrite-pkg-'));
  try {
    const dmgContent = Buffer.from('fake-macos-dmg-bytes');
    const archContent = Buffer.from('fake-arch-pkg-bytes');
    const debContent = Buffer.from('fake-deb-bytes');
    const armDebContent = Buffer.from('fake-arm64-deb-bytes');

    await writeFile(path.join(dir, 'Proofwrite_0.1.0_universal.dmg'), dmgContent);
    await writeFile(path.join(dir, 'proofwrite-0.1.0-1-x86_64.pkg.tar.zst'), archContent);
    await writeFile(path.join(dir, 'Proofwrite_0.1.0_amd64.deb'), debContent);
    await writeFile(path.join(dir, 'Proofwrite_0.1.0_arm64.deb'), armDebContent);

    const dmgHash = createHash('sha256').update(dmgContent).digest('hex');
    const archHash = createHash('sha256').update(archContent).digest('hex');
    const debHash = createHash('sha256').update(debContent).digest('hex');
    const armDebHash = createHash('sha256').update(armDebContent).digest('hex');

    await generatePackaging({ version: 'v0.1.0', distDir: dir });

    const sums = await readFile(path.join(dir, 'SHA256SUMS.txt'), 'utf8');
    assert.match(sums, new RegExp(`${dmgHash}  Proofwrite_0\\.1\\.0_universal\\.dmg`));
    assert.match(sums, new RegExp(`${archHash}  proofwrite-0\\.1\\.0-1-x86_64\\.pkg\\.tar\\.zst`));
    assert.match(sums, new RegExp(`${debHash}  Proofwrite_0\\.1\\.0_amd64\\.deb`));
    assert.match(sums, new RegExp(`${armDebHash}  Proofwrite_0\\.1\\.0_arm64\\.deb`));

    const cask = await readFile(path.join(dir, 'proofwrite.rb'), 'utf8');
    assert.match(cask, /version "0\.1\.0"/);
    assert.match(cask, new RegExp(`sha256 "${dmgHash}"`));
    assert.match(cask, /Proofwrite_0\.1\.0_universal\.dmg/);
    assert.match(cask, /command_wrapper "proofwrite"/);
    assert.match(cask, /executable: "\/usr\/bin\/open"/);
    assert.match(cask, /args:\s+\["-a", "#\{appdir\}\/Proofwrite\.app"\]/);
    assert.match(cask, /~\/Library\/Application Support\/proofwrite/);

    const pkgbuild = await readFile(path.join(dir, 'PKGBUILD'), 'utf8');
    assert.match(pkgbuild, /pkgver=0\.1\.0/);
    assert.match(pkgbuild, new RegExp(`sha256sums_x86_64=\\('${archHash}'\\)`));

    const srcinfo = await readFile(path.join(dir, '.SRCINFO'), 'utf8');
    assert.match(srcinfo, /pkgver = 0\.1\.0/);
    assert.match(srcinfo, new RegExp(`sha256sums_x86_64 = ${archHash}`));
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});

test('detectPlatform groups Linux distributions under one download tab', () => {
  assert.equal(detectPlatform({ userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 14_5)', platform: 'MacIntel' }).detectedOs, 'macos');
  for (const distro of ['Omarchy', 'Arch', 'Ubuntu', 'Debian', 'Fedora', '']) {
    const platform = detectPlatform({ userAgent: `Mozilla/5.0 (X11; Linux x86_64; ${distro})`, platform: 'Linux x86_64' });
    assert.equal(platform.os, 'linux');
    assert.equal(platform.detectedOs, 'linux');
  }
});

test('mobile and unknown browsers keep the default order without claiming an OS match', () => {
  for (const nav of [
    { userAgent: 'Mozilla/5.0 (Linux; Android 14)' },
    { userAgent: 'Mozilla/5.0 (Windows NT 10.0)' },
    { userAgent: 'Mozilla/5.0 (X11; FreeBSD amd64)' },
    { platform: 'MacIntel', maxTouchPoints: 5 },
    { userAgentData: { platform: 'Linux', mobile: true } },
  ]) {
    const platform = detectPlatform(nav);
    assert.equal(platform.os, 'macos');
    assert.equal(platform.detectedOs, null);
  }
  assert.equal(detectPlatform({ userAgent: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)', platform: 'iPhone' }).mobile, true);
});

test('Guide defaults to the detected shortcuts and lets the reader switch platforms or compare both', () => {
  for (const detected of ['macos', 'linux', null]) {
    const fragments = ['macos', 'linux', 'both'].map((keys) => ({ dataset: { keys } }));
    const visible = () => fragments.filter((el) => !el.hidden).map((el) => el.dataset.keys);
    const radios = {
      'input[value="macos"]': {},
      'input[value="linux"]': {},
      'input[value="both"]': {},
    };
    const switcher = {
      hidden: true,
      querySelector: (selector) => radios[selector],
      addEventListener(type, listener) { this[type] = listener; },
    };
    initShortcutFilter(detected, { querySelector: () => switcher, querySelectorAll: () => fragments });
    assert.equal(switcher.hidden, false);
    assert.equal(radios[`input[value="${detected ?? 'both'}"]`].checked, true);
    assert.deepEqual(visible(), detected ? [detected] : ['macos', 'linux', 'both']);
    for (const value of ['linux', 'macos', 'both']) {
      switcher.change({ target: { value } });
      assert.deepEqual(visible(), value === 'both' ? ['macos', 'linux', 'both'] : [value]);
    }
  }
});
