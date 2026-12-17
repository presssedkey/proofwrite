const REPO = 'presssedkey/proofwrite';
const RELEASES_PAGE = `https://github.com/${REPO}/releases`;
const LATEST_RELEASE_API = `https://api.github.com/repos/${REPO}/releases/latest`;
const CACHE_KEY = 'proofwrite:latest-release:v1';
const CACHE_TTL_MS = 10 * 60 * 1000;

export function detectPlatform(nav = navigator) {
  const ua = (nav.userAgent || '').toLowerCase();
  const platform = (nav.userAgentData?.platform || nav.platform || '').toLowerCase();
  const isMobile = nav.userAgentData?.mobile || /iphone|ipad|ipod|android/.test(ua)
    || (platform.includes('mac') && nav.maxTouchPoints > 1);

  if (isMobile) {
    return { os: 'macos', detectedOs: null, label: 'macOS and Linux', mobile: true };
  }

  if (platform.includes('mac') || ua.includes('mac os x') || ua.includes('macintosh')) {
    return { os: 'macos', detectedOs: 'macos', label: 'macOS (Universal)', mobile: false };
  }

  if (platform.includes('linux') || ua.includes('linux')) {
    return { os: 'linux', detectedOs: 'linux', label: 'Linux', mobile: false };
  }

  return { os: 'macos', detectedOs: null, label: 'macOS and Linux', mobile: false };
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

export function initTabs(detected, root = document) {
  const tablist = root.querySelector('.download-section [role="tablist"]');
  if (!tablist) return;

  const preferred = tablist.querySelector(`[data-os="${detected.os}"]`);
  if (preferred) tablist.prepend(preferred);
  const tabs = [...tablist.querySelectorAll('[role="tab"]')];
  const panels = [...root.querySelectorAll('[data-os-panel]')];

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

  selectOs(detected.os);

  tablist.addEventListener('click', (event) => {
    const tab = event.target.closest('[role="tab"]');
    if (!tab) return;
    selectOs(tab.dataset.os);
  });

  tablist.addEventListener('keydown', (event) => {
    const current = tabs.indexOf(root.activeElement);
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
  const checksumEl = document.querySelector('[data-checksums-link]');
  const heroPrimary = document.querySelector('[data-hero-primary]');
  const heroMeta = document.querySelector('[data-hero-meta]');

  const version = release?.tag_name || 'v0.1.0';
  for (const el of versionEls) el.textContent = version;

  const mapped = classifyAssets(release?.assets || []);
  const releaseUrl = release?.html_url || RELEASES_PAGE;

  if (checksumEl && mapped.checksums?.browser_download_url) {
    checksumEl.href = mapped.checksums.browser_download_url;
    checksumEl.hidden = false;
  }

  bindDownloadLink('[data-download="macos-dmg"]', mapped.macosDmg, releaseUrl, '[data-meta="macos-dmg"]');
  bindDownloadLink('[data-download="arch-pkg"]', mapped.archPkg, releaseUrl, '[data-meta="arch-pkg"]');
  bindDownloadLink('[data-download="linux-deb"]', mapped.linuxDeb, releaseUrl, '[data-meta="linux-deb"]');
  bindDownloadLink('[data-download="linux-rpm"]', mapped.linuxRpm, releaseUrl, '[data-meta="linux-rpm"]');
  bindDownloadLink('[data-download="linux-appimage"]', mapped.linuxAppImage, releaseUrl, '[data-meta="linux-appimage"]');

  if (heroPrimary) {
    if (detected.detectedOs === 'macos') {
      heroPrimary.textContent = mapped.macosDmg ? `Download for macOS (${version})` : 'Download for macOS';
      heroPrimary.href = mapped.macosDmg ? mapped.macosDmg.browser_download_url : '#download';
      if (heroMeta) {
        heroMeta.textContent = mapped.macosDmg
          ? `Free and open source for macOS 11+ (Apple Silicon and Intel), ${formatBytes(mapped.macosDmg.size)}`
          : 'Free and open source for macOS 11+ (Apple Silicon and Intel)';
      }
    } else if (detected.detectedOs === 'linux') {
      heroPrimary.textContent = 'Install for Linux';
      heroPrimary.href = '#download';
      if (heroMeta) {
        heroMeta.textContent = 'Free and open source for Linux';
      }
    } else {
      heroPrimary.textContent = 'Download Proofwrite';
      heroPrimary.href = '#download';
      if (heroMeta) {
        heroMeta.textContent = 'Free and open source for macOS and Linux';
      }
    }
  }

  if (statusEl && release) {
    const date = release.published_at
      ? new Date(release.published_at).toLocaleDateString(undefined, {
          year: 'numeric',
          month: 'short',
          day: 'numeric',
        })
      : '';
    statusEl.textContent = `Version ${version}${date ? `, published ${date}` : ''}`;
    statusEl.parentElement.hidden = false;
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

export function initShortcutFilter(detectedOs, root = document) {
  const switcher = root.querySelector('.shortcut-switcher');
  if (!switcher) return;

  const keys = root.querySelectorAll('[data-keys]');
  function select(platform) {
    for (const el of keys) {
      el.hidden = platform !== 'both' && el.dataset.keys !== platform;
    }
  }

  const initial = detectedOs ?? 'both';
  switcher.querySelector(`input[value="${initial}"]`).checked = true;
  select(initial);
  switcher.addEventListener('change', (event) => select(event.target.value));
  switcher.hidden = false;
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
  initShortcutFilter(detected.detectedOs);
  initDocsSpy();

  const release = await fetchLatestRelease();
  applyReleaseToPage(release, detected);
}

if (typeof document !== 'undefined') {
  boot();
}
