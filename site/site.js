const REPO = 'presssedkey/proofwrite';
const RELEASES_PAGE = `https://github.com/${REPO}/releases`;
const LATEST_RELEASE_API = `https://api.github.com/repos/${REPO}/releases/latest`;
const CACHE_KEY = 'proofwrite:latest-release:v1';
const CACHE_TTL_MS = 10 * 60 * 1000;

export function detectPlatform(nav = navigator) {
  const ua = (nav.userAgent || '').toLowerCase();
  const platform = (nav.userAgentData?.platform || nav.platform || '').toLowerCase();
  const isMobile = /iphone|ipad|ipod|android/.test(ua);

  if (isMobile) {
    return { os: 'macos', detectedOs: null, label: 'macOS, Omarchy & Linux', mobile: true };
  }

  if (platform.includes('mac') || ua.includes('mac os x') || ua.includes('macintosh')) {
    return { os: 'macos', detectedOs: 'macos', label: 'macOS (Universal)', mobile: false };
  }

  if (platform.includes('linux') || ua.includes('linux') || ua.includes('x11')) {
    if (ua.includes('omarchy') || ua.includes('arch')) {
      return { os: 'omarchy', detectedOs: 'omarchy', label: 'Omarchy / Arch Linux', mobile: false };
    }
    let distroHint = 'universal';
    if (ua.includes('ubuntu') || ua.includes('debian') || ua.includes('pop')) distroHint = 'deb';
    else if (ua.includes('fedora') || ua.includes('rhel') || ua.includes('suse')) distroHint = 'rpm';
    return { os: 'linux', detectedOs: 'linux', distroHint, label: 'Linux', mobile: false };
  }

  return { os: 'macos', detectedOs: null, label: 'macOS, Omarchy & Linux', mobile: false };
}

function formatBytes(bytes) {
  if (!Number.isFinite(bytes) || bytes <= 0) return '';
  const mb = bytes / (1024 * 1024);
  return mb >= 1 ? `${mb.toFixed(1)} MB` : `${Math.round(bytes / 1024)} KB`;
}

function classifyAssets(assets = []) {
  const pick = (fn) => assets.find((asset) => fn(asset.name.toLowerCase()));
  return {
    macosDmg:
      pick((n) => n.endsWith('.dmg') && n.includes('universal')) ||
      pick((n) => n.endsWith('.dmg') && n.includes('aarch64')) ||
      pick((n) => n.endsWith('.dmg')),
    archPkg: pick((n) => n.endsWith('.pkg.tar.zst')),
    linuxDeb: pick((n) => n.endsWith('.deb') && (n.includes('amd64') || n.includes('x86_64'))) || pick((n) => n.endsWith('.deb')),
    linuxRpm: pick((n) => n.endsWith('.rpm') && n.includes('x86_64')) || pick((n) => n.endsWith('.rpm')),
    linuxAppImage:
      pick((n) => n.endsWith('.appimage') && (n.includes('x86_64') || n.includes('amd64'))) ||
      pick((n) => n.endsWith('.appimage')),
    checksums: pick((n) => n === 'sha256sums.txt' || n.endsWith('sha256sums.txt')),
    aurPkgbuild: pick((n) => n === 'pkgbuild'),
    homebrewCask: pick((n) => n === 'proofwrite.rb'),
  };
}

async function fetchLatestRelease() {
  try {
    const cachedRaw = sessionStorage.getItem(CACHE_KEY);
    if (cachedRaw) {
      const cached = JSON.parse(cachedRaw);
      if (Date.now() - cached.fetchedAt < CACHE_TTL_MS) {
        return cached.data;
      }
    }
  } catch {
    // Ignore sessionStorage restrictions.
  }

  try {
    const response = await fetch(LATEST_RELEASE_API, {
      headers: { Accept: 'application/vnd.github+json' },
    });
    if (!response.ok) return null;
    const data = await response.json();
    try {
      sessionStorage.setItem(CACHE_KEY, JSON.stringify({ fetchedAt: Date.now(), data }));
    } catch {
      // Ignore storage quota errors.
    }
    return data;
  } catch {
    return null;
  }
}

function initTabs(detected) {
  const tablist = document.querySelector('[role="tablist"]');
  if (!tablist) return;

  const tabs = [...tablist.querySelectorAll('[role="tab"]')];
  const panels = [...document.querySelectorAll('[role="tabpanel"]')];

  function selectOs(os) {
    for (const tab of tabs) {
      const active = tab.dataset.os === os;
      tab.setAttribute('aria-selected', String(active));
      tab.tabIndex = active ? 0 : -1;
    }
    for (const panel of panels) {
      panel.hidden = panel.dataset.osPanel !== os;
    }
  }

  if (detected.detectedOs) {
    const detectedTab = tabs.find((tab) => tab.dataset.os === detected.detectedOs);
    if (detectedTab && !detectedTab.querySelector('.detected-badge')) {
      const badge = document.createElement('span');
      badge.className = 'detected-badge';
      badge.textContent = 'Detected';
      detectedTab.appendChild(badge);
    }
  }

  selectOs(detected.os);

  tablist.addEventListener('click', (event) => {
    const tab = event.target.closest('[role="tab"]');
    if (!tab) return;
    selectOs(tab.dataset.os);
  });

  tablist.addEventListener('keydown', (event) => {
    const current = tabs.indexOf(document.activeElement);
    if (current < 0) return;
    if (event.key === 'ArrowRight' || event.key === 'ArrowLeft') {
      event.preventDefault();
      const next = (current + (event.key === 'ArrowRight' ? 1 : -1) + tabs.length) % tabs.length;
      tabs[next].focus();
      selectOs(tabs[next].dataset.os);
    }
  });
}

function bindDownloadLink(selector, asset, fallbackHref, metaSelector) {
  const link = document.querySelector(selector);
  if (!link) return;
  if (asset) {
    link.href = asset.browser_download_url;
    link.dataset.ready = 'true';
    if (metaSelector) {
      const meta = document.querySelector(metaSelector);
      if (meta) meta.textContent = `${asset.name} · ${formatBytes(asset.size)}`;
    }
  } else {
    link.href = fallbackHref;
  }
}

function applyReleaseToPage(release, detected) {
  const versionEls = document.querySelectorAll('[data-release-version]');
  const statusEl = document.querySelector('[data-release-status]');
  const notesEl = document.querySelector('[data-release-notes]');
  const checksumEl = document.querySelector('[data-checksums-link]');
  const heroPrimary = document.querySelector('[data-hero-primary]');
  const heroMeta = document.querySelector('[data-hero-meta]');

  const version = release?.tag_name || 'v0.1.0';
  for (const el of versionEls) el.textContent = version;

  const mapped = classifyAssets(release?.assets || []);
  const releaseUrl = release?.html_url || RELEASES_PAGE;

  if (notesEl) notesEl.href = releaseUrl;
  if (checksumEl) {
    checksumEl.href = mapped.checksums?.browser_download_url || releaseUrl;
  }

  bindDownloadLink('[data-download="macos-dmg"]', mapped.macosDmg, releaseUrl, '[data-meta="macos-dmg"]');
  bindDownloadLink('[data-download="arch-pkg"]', mapped.archPkg, releaseUrl, '[data-meta="arch-pkg"]');
  bindDownloadLink('[data-download="linux-deb"]', mapped.linuxDeb, releaseUrl, '[data-meta="linux-deb"]');
  bindDownloadLink('[data-download="linux-rpm"]', mapped.linuxRpm, releaseUrl, '[data-meta="linux-rpm"]');
  bindDownloadLink('[data-download="linux-appimage"]', mapped.linuxAppImage, releaseUrl, '[data-meta="linux-appimage"]');

  const pacmanCmd = document.querySelector('[data-pacman-cmd]');
  if (pacmanCmd && mapped.archPkg) {
    pacmanCmd.textContent = `sudo pacman -U ${mapped.archPkg.browser_download_url}`;
  }

  if (heroPrimary) {
    if (detected.detectedOs === 'macos') {
      heroPrimary.textContent = mapped.macosDmg ? `Download for macOS (${version})` : 'Download for macOS';
      heroPrimary.href = mapped.macosDmg ? mapped.macosDmg.browser_download_url : '#download';
      if (heroMeta) {
        heroMeta.textContent = mapped.macosDmg
          ? `Free and open source for macOS 11+ (Apple Silicon and Intel), ${formatBytes(mapped.macosDmg.size)}`
          : 'Free and open source for macOS 11+ (Apple Silicon and Intel)';
      }
    } else if (detected.detectedOs === 'omarchy') {
      heroPrimary.textContent = mapped.archPkg ? `Install on Omarchy (${version})` : 'Install on Omarchy';
      heroPrimary.href = '#download';
      if (heroMeta) {
        heroMeta.textContent = 'Free and open source with native Arch package and live Omarchy theme sync';
      }
    } else if (detected.detectedOs === 'linux') {
      heroPrimary.textContent = `Install for Linux`;
      heroPrimary.href = '#download';
      if (heroMeta) {
        heroMeta.textContent = 'Free and open source for Arch, Omarchy, Debian, Fedora, and AppImage';
      }
    } else {
      heroPrimary.textContent = 'Download Proofwrite';
      heroPrimary.href = '#download';
      if (heroMeta) {
        heroMeta.textContent = 'Free and open source for macOS, Omarchy, and Linux';
      }
    }
  }

  if (statusEl) {
    if (release) {
      const date = release.published_at
        ? new Date(release.published_at).toLocaleDateString(undefined, {
            year: 'numeric',
            month: 'short',
            day: 'numeric',
          })
        : '';
      statusEl.textContent = `Version ${version}${date ? `, published ${date}` : ''}`;
    } else {
      statusEl.textContent = 'First signed release is publishing soon.';
    }
  }
}

function initCopyButtons() {
  document.addEventListener('click', async (event) => {
    const button = event.target.closest('[data-copy]');
    if (!button) return;
    const targetId = button.dataset.copy;
    const code = targetId ? document.getElementById(targetId) : button.parentElement?.querySelector('code');
    const text = code?.textContent?.trim();
    if (!text) return;

    try {
      await navigator.clipboard.writeText(text);
      const prev = button.textContent;
      button.textContent = 'Copied';
      button.classList.add('is-copied');
      setTimeout(() => {
        button.textContent = prev;
        button.classList.remove('is-copied');
      }, 1500);
    } catch {
      button.textContent = 'Select & copy';
    }
  });
}

function initWorkbenchDemo() {
  const shell = document.querySelector('[data-workbench]');
  if (!shell) return;

  const groups = {
    title: {
      scope: 'sentence',
      variants: ['Why short notes take longer', 'Good writing is mostly cutting', 'Say it once, say it plain'],
      index: 0,
    },
    actually: {
      scope: 'word',
      variants: ['actually', 'really', 'truly'],
      ai: new Set([2]),
      index: 0,
    },
    verdict: {
      scope: 'word',
      variants: ['verdict', 'cliff', 'gamble'],
      ai: new Set([2]),
      index: 0,
    },
    paragraph: {
      scope: 'paragraph',
      variants: [
        'A better draft comes from hearing two versions back to back. Keep the rougher line beside the sharper one, read them both in the flow of the piece, and let your ear break the tie.',
        "You shouldn't have to throw away a decent sentence just to test a braver one. Put them in the same spot, flip between them, and keep whichever one makes you nod.",
        'Half of editing is comparison. Read version A, tap an arrow, read version B. The better line always gives itself away.',
      ],
      index: 0,
    },
    closing: {
      scope: 'sentence',
      variants: ['The final cut stays yours.', 'Every word stays yours.', 'Nothing changes until you say so.'],
      index: 0,
    },
  };

  let focusedId = null;
  const wordCountEl = shell.querySelector('[data-demo-words]');
  const overflowPanel = shell.querySelector('[data-demo-overflow]');
  const overflowBtn = shell.querySelector('[data-toggle-overflow]');
  const proofBtn = shell.querySelector('[data-toggle-proof]');

  function updateWordCount() {
    if (!wordCountEl) return;
    const page = shell.querySelector('.workbench-page');
    if (!page) return;
    const clone = page.cloneNode(true);
    for (const el of clone.querySelectorAll('.ai-pill, .demo-dots')) el.remove();
    for (const el of clone.querySelectorAll('.demo-ghost:not(.is-revived)')) el.remove();
    if (shell.classList.contains('is-proof')) {
      for (const el of clone.querySelectorAll('.proof-dim')) el.remove();
    }
    const words = clone.textContent
      .replace(/^#\s*/gm, '')
      .trim()
      .split(/\s+/)
      .filter(Boolean).length;
    wordCountEl.textContent = `${words} words`;
  }

  function renderGroup(id) {
    const el = shell.querySelector(`[data-group="${id}"]`);
    const group = groups[id];
    if (!el || !group) return;

    const textEl = el.querySelector('[data-text]');
    const dotsEl = el.querySelector('.demo-dots');
    const aiEl = el.querySelector('.ai-pill');

    if (textEl) textEl.textContent = group.variants[group.index];
    if (dotsEl) {
      dotsEl.replaceChildren(
        ...group.variants.map((_, idx) => {
          const dot = document.createElement('i');
          if (idx === group.index) dot.className = 'on';
          return dot;
        }),
      );
    }
    if (aiEl) {
      aiEl.hidden = !(group.ai && group.ai.has(group.index));
    }
    updateWordCount();
  }

  function stepGroup(id, delta = 1) {
    const group = groups[id];
    if (!group) return;
    group.index = (group.index + delta + group.variants.length) % group.variants.length;
    renderGroup(id);
  }

  for (const id of Object.keys(groups)) {
    const el = shell.querySelector(`[data-group="${id}"]`);
    if (!el) continue;
    renderGroup(id);
    el.addEventListener('click', () => {
      focusedId = id;
      stepGroup(id, 1);
    });
    el.addEventListener('mouseenter', () => {
      focusedId = id;
      el.classList.add('is-active');
    });
    el.addEventListener('mouseleave', () => {
      el.classList.remove('is-active');
      if (focusedId === id) focusedId = null;
    });
    el.addEventListener('focus', () => {
      focusedId = id;
      el.classList.add('is-active');
    });
    el.addEventListener('blur', () => {
      el.classList.remove('is-active');
      if (focusedId === id) focusedId = null;
    });
  }

  window.addEventListener('keydown', (event) => {
    if (!focusedId) return;
    if (event.key === 'ArrowRight' || event.key === 'ArrowDown') {
      event.preventDefault();
      stepGroup(focusedId, 1);
    } else if (event.key === 'ArrowLeft' || event.key === 'ArrowUp') {
      event.preventDefault();
      stepGroup(focusedId, -1);
    }
  });

  const ghostEl = shell.querySelector('[data-demo-ghost]');
  if (ghostEl) {
    ghostEl.addEventListener('click', () => {
      ghostEl.classList.toggle('is-revived');
      updateWordCount();
    });
  }

  if (overflowBtn && overflowPanel) {
    overflowBtn.addEventListener('click', () => {
      const next = overflowPanel.hidden;
      overflowPanel.hidden = !next;
      overflowBtn.setAttribute('aria-pressed', String(next));
    });
  }

  if (proofBtn) {
    proofBtn.addEventListener('click', () => {
      const next = !shell.classList.contains('is-proof');
      shell.classList.toggle('is-proof', next);
      proofBtn.setAttribute('aria-pressed', String(next));
      updateWordCount();
    });
  }
}

function initDocsSpy() {
  const navLinks = [...document.querySelectorAll('.docs-nav a[href^="#"]')];
  if (navLinks.length === 0) return;

  const sections = navLinks
    .map((link) => ({ link, target: document.querySelector(link.getAttribute('href')) }))
    .filter((entry) => entry.target);

  const observer = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) {
        if (!entry.isIntersecting) continue;
        for (const item of sections) {
          item.link.classList.toggle('is-current', item.target === entry.target);
        }
      }
    },
    { rootMargin: '-20% 0px -70% 0px' },
  );

  for (const item of sections) observer.observe(item.target);
}

async function boot() {
  const detected = detectPlatform();
  initTabs(detected);
  initCopyButtons();
  initWorkbenchDemo();
  initDocsSpy();

  const release = await fetchLatestRelease();
  applyReleaseToPage(release, detected);
}

if (typeof document !== 'undefined') {
  boot();
}
