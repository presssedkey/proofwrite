import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { initTabs } from '../../site/site.js';

test('home and Guide footers link to each other and otherwise match', async () => {
  async function sharedFooter(path, label, destination) {
    const html = await readFile(new URL(`../../site/${path}index.html`, import.meta.url), 'utf8');
    const markup = html.match(/<footer\b[^>]*>([\s\S]*?)<\/footer>/)?.[1];
    assert.ok(markup, `Missing footer in ${path}index.html`);
    const base = `https://proofwrite.app/${path}`;
    const first = markup.match(/<nav\b[^>]*>\s*(<a href="([^"]+)">([^<]+)<\/a>)/);
    assert.ok(first, `Missing footer navigation in ${path}index.html`);
    assert.equal(first[3], label);
    assert.equal(new URL(first[2], base).href, destination);
    const shared = markup.replace(first[1], '');
    return {
      text: shared.replace(/<[^>]+>/g, '').replace(/\s+/g, ' ').trim(),
      links: Array.from(shared.matchAll(/href="([^"]+)"/g), ([, href]) => new URL(href, base).href),
    };
  }

  const home = await sharedFooter('', 'Guide', 'https://proofwrite.app/guide/');
  const guide = await sharedFooter('guide/', 'Home', 'https://proofwrite.app/');
  assert.deepEqual(home, guide);

  // Tour page shares the same footer structure and links back to Home and Guide.
  const tourHtml = await readFile(new URL('../../site/tour/index.html', import.meta.url), 'utf8');
  const tourFooter = tourHtml.match(/<footer\b[^>]*>([\s\S]*?)<\/footer>/)?.[1];
  assert.ok(tourFooter, 'Missing footer in tour/index.html');
  const tourLinks = Array.from(tourFooter.matchAll(/href="([^"]+)"/g), ([, href]) => new URL(href, 'https://proofwrite.app/tour/').href);
  assert.ok(tourLinks.includes('https://proofwrite.app/'));
  assert.ok(tourLinks.includes('https://proofwrite.app/guide/'));
});

test('site HTML pages and llms.txt contain valid JSON-LD and zero em-dashes or en-dashes', async () => {
  for (const rel of ['index.html', 'tour/index.html', 'guide/index.html', 'llms.txt']) {
    const content = await readFile(new URL(`../../site/${rel}`, import.meta.url), 'utf8');
    assert.ok(!content.includes('\u2014'), `Unexpected em-dash in site/${rel}`);
    assert.ok(!content.includes('\u2013'), `Unexpected en-dash in site/${rel}`);
    for (const [, json] of content.matchAll(/<script type="application\/ld\+json">([\s\S]*?)<\/script>/g)) {
      assert.doesNotThrow(() => JSON.parse(json), `Invalid JSON-LD in site/${rel}`);
    }
  }
});

test('download tabs switch by click and keyboard independently of the earlier Markdown tabs', () => {
  const tabs = ['macos', 'linux'].map((os) => ({
    dataset: { os },
    setAttribute(name, value) { this[name] = value; },
    focus() { root.activeElement = this; },
  }));
  const panels = tabs.map(({ dataset }) => ({ dataset: { osPanel: dataset.os } }));
  const downloads = {
    querySelector: (selector) => tabs.find((tab) => selector === `[data-os="${tab.dataset.os}"]`),
    querySelectorAll: () => tabs,
    prepend(tab) { tabs.unshift(...tabs.splice(tabs.indexOf(tab), 1)); },
    addEventListener(type, handler) { this[type] = handler; },
  };
  const root = {
    querySelector: (selector) => selector.startsWith('.download-section ') ? downloads : null,
    querySelectorAll: () => panels,
  };

  initTabs({ os: 'linux' }, root);
  assert.equal(tabs[0].dataset.os, 'linux');
  assert.deepEqual(panels.map((panel) => panel.hidden), [true, false]);
  downloads.click({ target: { closest: () => tabs[1] } });
  assert.deepEqual(panels.map((panel) => panel.hidden), [false, true]);
  tabs[1].focus();
  downloads.keydown({ key: 'ArrowRight', preventDefault() {} });
  assert.equal(root.activeElement, tabs[0]);
  assert.equal(tabs[0]['aria-selected'], 'true');
  assert.deepEqual(panels.map((panel) => panel.hidden), [true, false]);
});
