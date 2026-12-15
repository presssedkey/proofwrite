import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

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
});
