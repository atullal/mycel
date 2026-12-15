#!/usr/bin/env node
// Builds the website into site/dist. No dependencies: Node 22 or later.
//
//   node site/build.mjs
//
// SITE_RELEASE_JSON=<file> supplies the GitHub release list. Direct downloads
// require a full release with published checksums.

import { cp, mkdir, readdir, readFile, rm, writeFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { basename, dirname, join } from 'node:path';
import { existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { featureArt, paperFigures } from './art.mjs';

// Source comments (<!-- -->) in the Markdown are notes for editors, never
// output. A scan, not a regex: an unclosed comment drops the rest of the text,
// and nothing is re-scanned, so a removal can't join two halves into a new one.
function stripComments(s) {
  let out = '';
  for (let i = 0; ;) {
    const open = s.indexOf('<!--', i);
    if (open === -1) return out + s.slice(i);
    out += s.slice(i, open);
    const close = s.indexOf('-->', open + 4);
    if (close === -1) return out;
    i = close + 3;
  }
}
// Text with every <…> tag removed, by the same kind of scan.
function stripTags(s) {
  let out = '';
  let inTag = false;
  for (const c of s) {
    if (inTag) inTag = c !== '>';
    else if (c === '<') inTag = true;
    else out += c;
  }
  return out;
}

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, '..');
const out = join(here, 'dist');

// The 3D mark. Stills use the WebP twins where the folder has them, else PNG.
const markDir = join(root, 'design', 'brand', 'mark-3d');
const stillExt = existsSync(join(markDir, 'stills', 'mark-512.webp')) ? 'webp' : 'png';
const markFiles = [
  `stills/mark-256.${stillExt}`,
  `stills/mark-512.${stillExt}`,
];
/** The still mark, at `size` CSS pixels (`small` on phones). */
const markStill = (root, size, small) =>
  `<img class="pearl" src="${root}assets/mark/mark-512.${stillExt}" srcset="${root}assets/mark/mark-256.${stillExt} 256w, ${root}assets/mark/mark-512.${stillExt} 512w" sizes="(max-width: 640px) ${small}px, ${size}px" alt="" width="${size}" height="${size}">`;
const repo = process.env.GITHUB_REPOSITORY || 'mycel-org/mycel';
const repoUrl = `https://github.com/${repo}`;
const sourceRef = process.env.SITE_SOURCE_REF || 'main';
if (!/^(main|[0-9a-f]{40})$/.test(sourceRef)) throw new Error('SITE_SOURCE_REF must be main or a full commit SHA');
const sourceTree = `${repoUrl}/tree/${sourceRef}`;
const sourceFile = `${repoUrl}/blob/${sourceRef}`;
const siteUrl = 'https://mycel-chat.com/';
const nativeBetaTag = process.env.MYCEL_NATIVE_BETA_TAG || '';
if (nativeBetaTag && !/^native-beta-[0-9][0-9.-]*$/.test(nativeBetaTag)) throw new Error('Invalid native beta tag');
const analyticsToken = process.env.MYCEL_WEB_ANALYTICS_TOKEN || '';
if (analyticsToken && !/^[0-9a-f]{32}$/.test(analyticsToken)) throw new Error('Invalid Cloudflare Web Analytics site token');
const analyticsScript = 'https://static.cloudflareinsights.com/beacon.min.js';
const analyticsEndpoint = 'https://cloudflareinsights.com/cdn-cgi/rum';
const socialImagePath = 'assets/mycel-social.png';
const appleInstall = process.env.MYCEL_IOS_INSTALL_URL || '';
if (appleInstall) {
  const url = new URL(appleInstall);
  const testFlight = url.hostname === 'testflight.apple.com' && /^\/join\/[A-Za-z0-9]+\/?$/.test(url.pathname);
  const appStore = url.hostname === 'apps.apple.com' && /\/app\/(?:[^/]+\/)?id[0-9]+\/?$/.test(url.pathname);
  if (url.protocol !== 'https:' || url.port || url.username || url.password || !(testFlight || appStore)) {
    throw new Error('Invalid iOS install URL');
  }
}
const iosAction = appleInstall.startsWith('https://testflight.apple.com/') ? 'Join the iOS beta' : 'View on the App Store';
const socialImage = new URL(socialImagePath, siteUrl).href;
const siteDescription = 'Chat with or without the internet. Mycel is a free, open-source messenger with end-to-end encryption. Get started without a phone number or account.';
const siteIdentity = { '@type': 'WebSite', '@id': siteUrl + '#website', name: 'Mycel', url: siteUrl };
const projectIdentity = { '@type': 'Organization', '@id': siteUrl + '#project', name: 'Mycel', url: siteUrl, sameAs: ['https://github.com/mycel-org', repoUrl], logo: new URL('assets/app-icon.png', siteUrl).href };
const bootScript = "document.documentElement.classList.add('js')";
const indexablePages = [];

/** Each system, what its builds are called in a release, and what it needs. */
const SYSTEMS = [
  {
    id: 'mac',
    name: 'macOS',
    needs: 'macOS 11 or later, Apple silicon and Intel',
    files: [[/_universal_notarized\.dmg$/, 'Disk image']],
  },
  {
    id: 'windows',
    name: 'Windows',
    needs: 'Windows 10 or later, 64-bit',
    files: [
      [/-setup\.exe$/, 'Installer'],
      [/\.msi$/, 'MSI'],
    ],
  },
  {
    id: 'linux',
    name: 'Linux',
    needs: 'x86-64, glibc 2.35 or later',
    files: [
      [/\.AppImage$/, 'AppImage'],
      [/\.deb$/, '.deb'],
      [/\.rpm$/, '.rpm'],
    ],
  },
  {
    id: 'android',
    name: 'Android',
    needs: 'Android 9 or later',
    files: [[/_android\.apk$/, 'APK']],
  },
];
const NATIVE_SYSTEMS = [
  { id: 'mac', name: 'macOS', needs: 'macOS 14 or later · Intel or Apple silicon', files: [[/^mycel-native[-_].*\.dmg$/, 'Disk image']] },
  { id: 'linux', name: 'Linux', needs: 'Ubuntu 24.04, x86-64', files: [[/^mycel-native[-_].*\.deb$/, '.deb']] },
  { id: 'android', name: 'Android', needs: 'Android 8 or later, arm64', files: [[/^mycel-native[-_].*\.apk$/, 'APK']] },
];

const esc = (s) =>
  String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);

const megabytes = (bytes) => `${Math.max(1, Math.round(bytes / 1e6))} MB`;

async function availableReleases() {
  if (!process.env.SITE_RELEASE_JSON) return [];
  const saved = JSON.parse(await readFile(process.env.SITE_RELEASE_JSON, 'utf8'));
  const releases = Array.isArray(saved) ? saved : [saved];
  return releases.filter(release => !release?.draft && typeof release?.tag_name === 'string');
}

/** The builds in a release, by system. */
function buildsIn(release, systems) {
  const found = [];
  for (const system of systems) {
    const files = [];
    for (const [pattern, label] of system.files) {
      const asset = release?.assets?.find((a) =>
        a.name.startsWith('mycel-native') === (systems === NATIVE_SYSTEMS) && pattern.test(a.name) && isReleaseAsset(a));
      if (asset) files.push({ label, url: asset.browser_download_url, size: asset.size });
    }
    if (files.length) found.push({ ...system, files });
  }
  return found;
}

function isReleaseAsset(asset) {
  return releaseUrl(asset.browser_download_url, 'download/');
}

function releaseUrl(value, prefix) {
  if (typeof value !== 'string') return null;
  const url = URL.parse(value);
  if (!url || url.origin !== 'https://github.com' || url.username || url.password ||
      !url.pathname.startsWith(`/${repo}/releases/${prefix}`)) return null;
  return url.href;
}

const releaseChecksums = (release) => release?.assets?.find((asset) => asset.name === 'SHA256SUMS' && isReleaseAsset(asset));

function versionOf(release) {
  if (!release) return null;
  // "v1.2.3" is the version; a dated development tag takes it from a file name.
  const fromTag = /^v(\d+\.\d+\.\d+\S*)$/.exec(release.tag_name)?.[1];
  const fromFile = release.assets?.map((a) => /_(\d+\.\d+\.\d+)_/.exec(a.name)?.[1]).find(Boolean);
  return fromTag ?? fromFile ?? release.tag_name;
}

const dateOf = (release) =>
  new Date(release.published_at).toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric', timeZone: 'UTC' });

// The platform list works before detection and when the browser's OS is unknown.
const downloadIcon = '<svg width="19" height="19" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4"/></svg>';

function heroDownload(builds) {
  const buttons = builds.map(b =>
    `<a class="button" data-system="${b.id}" href="${esc(b.files[0].url)}" hidden>${downloadIcon}Download for ${esc(b.name)}</a>`
  ).join('\n      ');
  return `<div class="actions">
      <a class="button" data-system="choose" href="${builds.length || appleInstall ? '#download' : repoUrl + '/releases'}">${downloadIcon}${builds.length || appleInstall ? 'Download Mycel' : 'Downloads on GitHub'}</a>
      ${appleInstall ? `<a class="button" data-system="ios" href="${esc(appleInstall)}" hidden>${iosAction}</a>` : ''}
      ${buttons}
      <a class="all-platforms" href="#download" hidden>All platforms</a>
    </div>
    <p class="fine">Free and open source <span aria-hidden="true">·</span> <a href="#status">${nativeRelease?.prerelease ? `Beta ${esc(version)}` : 'About the beta'}</a></p>`;
}

// Use the same verified URLs in the platform overview and download list.
function platforms(builds) {
  const options = [
    ['mac', 'macos', 'Mac'],
    ['linux', 'linux', 'Linux'],
    ['android', 'android', 'Android'],
    ['ios', 'ios', 'iPhone and iPad'],
  ];
  return options.map(([id, icon, label]) => {
    const file = builds.find(build => build.id === id)?.files[0];
    const url = id === 'ios' ? appleInstall : file?.url;
    const action = id === 'ios' ? (url ? iosAction : 'Coming soon') :
      (file ? `Download ${file.label === 'Disk image' ? 'DMG' : file.label.replace(/^\./, '').toUpperCase()}` : 'No download available');
    const tag = url ? 'a' : 'div';
    return `<li><${tag} class="platform-option"${url ? ` href="${esc(url)}"` : ''}>
      <img src="assets/platforms/${icon}.svg" alt="" width="64" height="64">
      <strong>${label}</strong>
      <span>${esc(action)}</span>
    </${tag}></li>`;
  }).join('\n    ');
}

const iosRow = () => `<li class="build" data-system="ios">
      <div class="build-os"><h3>iPhone and iPad</h3><p>${appleInstall ? 'iOS or iPadOS 17 or later' : 'We’re preparing the first public release.'}</p></div>
      ${appleInstall ? `<a class="text-link" href="${esc(appleInstall)}">${iosAction}</a>` : ''}
    </li>`;

function downloads(release, builds, version, isNative) {
  if (!builds.length) {
    return `<div class="split-intro">
    <h2 id="download-title" class="h-display">Download Mycel</h2>
    <p>${appleInstall ? 'Install on iPhone or iPad below. ' : ''}Find the latest installers and checksums on GitHub.</p>
    <p class="intro-links"><a class="text-link" href="${repoUrl}/releases">GitHub releases</a></p>
  </div>
  <div class="builds"><ul class="build-list">
    ${iosRow()}
  </ul></div>`;
  }
  const rows = builds
    .map(
      (b) => `<li class="build" data-system="${b.id}">
      <div class="build-os"><h3>${esc(b.name)}</h3><p>${esc(b.needs)}</p></div>
      <div class="build-files">${b.files
        .map((f) => `<a class="file-button" href="${esc(f.url)}">${esc(f.label)} <span class="size">${megabytes(f.size)}</span></a>`)
        .join('')}</div>
    </li>`,
    )
    .join('\n    ');
  const sums = releaseChecksums(release);
  const channel = isNative ? (release.prerelease ? 'Beta' : 'Version') : 'Desktop preview';
  return `<div class="split-intro">
    <h2 id="download-title" class="h-display">Download Mycel</h2>
    <p class="release-meta">${channel} ${esc(version)} · ${esc(dateOf(release))}</p>
    <p>${isNative ? 'Choose your device. Ask your contacts to install the same version.' : 'These downloads are for the earlier desktop preview.'}</p>
    <p class="intro-links"><a class="text-link" href="${esc(releaseUrl(release.html_url, 'tag/') || repoUrl + '/releases')}">Release notes</a></p>
  </div>
  <div class="builds">
    <ul class="build-list">
    ${rows}
    ${iosRow()}
    </ul>
    <div class="build-notes"><p>Verify your download with the <a href="${esc(sums.browser_download_url)}">SHA-256 checksums</a>.</p></div>
  </div>`;
}

/** The globe drawing, inlined so its strokes take the page's colours. */
async function globePoster() {
  const svg = await readFile(join(here, 'assets', 'globe.svg'), 'utf8');
  return svg
    .replace(/^[\s\S]*?<svg[^>]*>/, '')
    .replace(/<\/svg>\s*$/, '')
    .replace(/<title>[\s\S]*?<\/title>/, '')
    .trim();
}

const releases = await availableReleases();
const nativeRelease = releases.find(r => (nativeBetaTag ? r.tag_name === nativeBetaTag : !r.prerelease) &&
  releaseChecksums(r) && buildsIn(r, NATIVE_SYSTEMS).length);
const release = nativeRelease || releases.find(r => !r.prerelease && releaseChecksums(r)) || null;
const builds = buildsIn(release, nativeRelease ? NATIVE_SYSTEMS : SYSTEMS);
if (nativeBetaTag) {
  const prefix = `${repoUrl}/releases/download/${nativeBetaTag}/`;
  const versions = builds.flatMap(build => build.files.map(file =>
    /^mycel-native_(\d+\.\d+\.\d+)_/.exec(new URL(file.url).pathname.split('/').pop())?.[1]));
  if (!nativeRelease || builds.length !== NATIVE_SYSTEMS.length ||
      versions.some(v => !v || v !== versionOf(nativeRelease)) ||
      !releaseChecksums(nativeRelease).browser_download_url.startsWith(prefix) ||
      builds.some(build => build.files.some(file => !file.url.startsWith(prefix)))) {
    throw new Error(`Missing or mismatched installers or checksums for ${repo}@${nativeBetaTag}`);
  }
}
const version = versionOf(release);

await rm(out, { recursive: true, force: true });
await mkdir(out, { recursive: true });

// ---------------------------------------------------------------------------
// Shared parts of every page. `root` is the path back to the site root ('' on
// the home page, '../' one folder down), so the site works under any prefix.

const papers = await readPapers();
const featuresSource = (await readOptional(join(here, 'features', 'index.md')))?.replace(
  '{{APPLE_AVAILABILITY}}',
  appleInstall ? 'Find the iPhone and iPad install link on the [download page](../#download).' :
    'We’re preparing the first public release for iPhone and iPad.'
);

// Give each shared stylesheet and script a stable URL until its contents change.
// A stale site.js can otherwise hide controls in a newly deployed page.
const publicAsset = {};
for (const name of ['tokens.css', 'style.css', 'site.js', 'globe.js']) {
  const file = name === 'tokens.css' ? join(root, 'design', name) : join(here, name);
  const digest = createHash('sha256').update(await readFile(file)).digest('hex').slice(0, 12);
  publicAsset[name] = name + '?v=' + digest;
}

function head({ root, path, title, description, article, updated, entities = [] }) {
  const url = new URL(path, siteUrl).href;
  indexablePages.push({ url, title: article || title, description, updated });
  const graph = {
    '@context': 'https://schema.org',
    '@graph': [siteIdentity, projectIdentity, {
      '@type': article ? ['Article', 'TechArticle'] : 'WebPage',
      '@id': url + '#page',
      url,
      name: article || title,
      description,
      inLanguage: 'en',
      isPartOf: { '@id': siteIdentity['@id'] },
      ...(article && { headline: article, dateModified: updated, image: socialImage, publisher: { '@id': projectIdentity['@id'] }, mainEntityOfPage: url }),
    }, ...entities],
  };
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${esc(title)}</title>
<meta name="description" content="${esc(description)}">
<link rel="canonical" href="${esc(url)}">
<meta name="color-scheme" content="light dark">
<meta name="theme-color" content="#000000">
<meta name="robots" content="max-image-preview:large">
<meta property="og:site_name" content="Mycel">
<meta property="og:url" content="${esc(url)}">
<meta property="og:title" content="${esc(title)}">
<meta property="og:description" content="${esc(description)}">
<meta property="og:type" content="${article ? 'article' : 'website'}">
<meta property="og:image" content="${esc(socialImage)}">
<meta property="og:image:alt" content="Mycel. Private messaging with or without the internet.">
<meta property="og:image:width" content="1280">
<meta property="og:image:height" content="640">
<meta property="og:image:type" content="image/png">
<meta name="twitter:card" content="summary_large_image">
<link rel="icon" href="${root}assets/favicon.png" type="image/png" sizes="64x64">
<link rel="apple-touch-icon" href="${root}assets/app-icon.png">
<link rel="stylesheet" href="${root}${publicAsset['tokens.css']}">
<link rel="stylesheet" href="${root}${publicAsset['style.css']}">
<script>${bootScript}</script>
<script type="application/ld+json">${JSON.stringify(graph).replaceAll('<', '\\u003c')}</script>
</head>
<body>
<a class="skip" href="#main">Skip to content</a>`;
}

function nav({ root, current }) {
  const links = [
    featuresSource ? ['features', `${root}features/`, 'Features'] : ['features-section', `${root}#features`, 'Features'],
    ['routes', `${root}#how-it-works`, 'How it works'],
    ['privacy', `${root}#privacy`, 'Privacy'],
    ['support', `${root}support/`, 'Support'],
    ['github', repoUrl, 'GitHub'],
  ].filter(Boolean);
  return `<header class="top wrap-wide">
    <a class="brand" href="${root || './'}"><img src="${root}assets/lockup-black.svg" alt="Mycel" width="89" height="32"></a>
    <div class="top-actions">
      <nav id="site-nav" class="site-nav" aria-label="Main">
        ${links.map(([id, href, label]) => `<a href="${href}"${id === current ? ' aria-current="page"' : ''}>${label}</a>`).join('\n        ')}
      </nav>
      <a class="pill-download" href="${root}#download">Download</a>
      <button class="menu-button" type="button" aria-expanded="false" aria-controls="site-nav" aria-label="Menu">
        <svg width="22" height="22" viewBox="0 0 22 22" aria-hidden="true"><path d="M3 6h16M3 11h16M3 16h16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg>
      </button>
    </div>
  </header>`;
}

function footer({ root, scripts = [] }) {
  const mycel = [
    featuresSource ? [`${root}features/`, 'Features'] : [`${root}#features`, 'Features'],
    [`${root}#download`, 'Download'],
    [`${root}#status`, 'Status'],
    [`${root}support/`, 'Support'],
    [`${root}app-privacy/`, 'App privacy'],
    [`${root}terms/`, 'Terms of use'],
  ].filter(Boolean);
  const column = (title, items) =>
    `<div><h2>${title}</h2><ul>${items.map(([href, label]) => `<li><a href="${href}">${label}</a></li>`).join('')}</ul></div>`;
  return `<footer class="site-footer on-black">
  <div class="wrap">
    <div class="footer-top">
      <img class="footer-lockup" src="${root}assets/lockup-black.svg" alt="Mycel" width="100" height="36">
      <nav class="footer-links" aria-label="Footer">
        ${column('Mycel', mycel)}
        ${column('Developers', [...(papers.length ? [[`${root}papers/`, 'White papers']] : []), [`${sourceTree}/docs`, 'Docs'], [`${sourceTree}/packages/sdk`, 'SDK'], [`${sourceFile}/CONTRIBUTING.md`, 'Contributing']])}
    ${column('Project', [[repoUrl, 'GitHub'], [`${root}privacy/`, 'Website privacy'], [`${repoUrl}/blob/main/SECURITY.md`, 'Security'], [`${repoUrl}#licence`, 'Licences']])}
      </nav>
    </div>
    <div class="footer-bottom">
      <p>Mycel is free software under the MIT and Apache 2.0 licences.</p>
      ${version ? `<p>Version ${esc(version)}</p>` : ''}
    </div>
  </div>
</footer>
${scripts.map((src) => `<script src="${root}${publicAsset[src]}" defer></script>\n`).join('')}<script src="${root}${publicAsset['site.js']}" defer></script>
${analyticsToken ? `<script type="module" src="${analyticsScript}" crossorigin="anonymous" referrerpolicy="no-referrer" data-cf-beacon="${esc(JSON.stringify({ token: analyticsToken }))}"></script>` : ''}
</body>
</html>
`;
}

function fillPage(page, values) {
  for (const [key, value] of Object.entries(values)) page = page.replaceAll(`{{${key}}}`, value);
  const left = page.match(/\{\{[A-Z_]+\}\}/);
  if (left) throw new Error(`unfilled placeholder ${left[0]}`);
  return page;
}

async function writePage(path, html) {
  await mkdir(dirname(join(out, path)), { recursive: true });
  await writeFile(join(out, path), html);
}

// ---------------------------------------------------------------------------
// The home page.

await writePage(
  'index.html',
  fillPage(await readFile(join(here, 'index.html'), 'utf8'), {
    HEAD: head({
      root: '',
      path: '/',
      title: 'Mycel · Chat with or without the internet',
      description: siteDescription,
      entities: [{
        '@type': 'SoftwareApplication',
        '@id': siteUrl + '#messenger',
        name: 'Mycel',
        description: siteDescription,
        applicationCategory: 'CommunicationApplication',
        url: siteUrl,
        isAccessibleForFree: true,
        publisher: { '@id': projectIdentity['@id'] },
      }],
    }),
    NAV: nav({ root: '', current: 'home' }),
    FOOTER: footer({ root: '', scripts: ['globe.js'] }),
    COASTLINES: (await readFile(join(here, 'coastlines.json'), 'utf8')).trim(),
    GLOBE_POSTER: await globePoster(),
    HERO_DOWNLOAD: heroDownload(builds),
    PLATFORMS: platforms(builds),
    DOWNLOADS: downloads(release, builds, version, Boolean(nativeRelease)),
    SOURCE_FILE: sourceFile,
    SOURCE_TREE: sourceTree,
  }),
);

// ---------------------------------------------------------------------------
// Pages written in Markdown: the features page (site/features/index.md) and
// the white papers (site/papers/<slug>.md). Neither exists until its copy does.

async function readOptional(path) {
  try {
    return await readFile(path, 'utf8');
  } catch {
    return null;
  }
}

async function readPapers() {
  let names = [];
  try {
    names = (await readdir(join(here, 'papers'))).filter((n) => n.endsWith('.md')).sort();
  } catch {
    return [];
  }
  const list = [];
  for (const name of names) {
    const { meta, body } = frontMatter(await readFile(join(here, 'papers', name), 'utf8'));
    const slug = name.replace(/\.md$/, '');
    const words = stripComments(body).split(/\s+/).filter(Boolean).length;
    list.push({ slug, meta, body, minutes: Math.max(1, Math.round(words / 220)) });
  }
  return list.sort((a, b) => (Number(a.meta.order) || 99) - (Number(b.meta.order) || 99));
}

/** `---` front matter of `key: value` lines, then the Markdown. */
function frontMatter(text) {
  const meta = {};
  const m = /^---\n([\s\S]*?)\n---\n?/.exec(text);
  if (!m) return { meta, body: text };
  for (const line of m[1].split('\n')) {
    const kv = /^(\w[\w-]*):\s*(.*)$/.exec(line);
    if (kv) meta[kv[1]] = kv[2].replace(/^["']|["']$/g, '');
  }
  return { meta, body: text.slice(m[0].length) };
}

const slugify = (s) =>
  stripTags(s.toLowerCase()).replace(/&[a-z#0-9]+;/g, '').replace(/[^\p{L}\p{N}]+/gu, '-').replace(/^-|-$/g, '');

/** Inline Markdown: code, links, images, strong and emphasis. */
function inline(text, opts = {}) {
  const codes = [];
  let s = text.replace(/`([^`]+)`/g, (_, c) => `\u0000${codes.push(esc(c)) - 1}\u0000`);
  s = esc(s)
    .replace(/!\[([^\]]*)\]\(([^)\s]+)\)/g, (_, alt, src) => `<img src="${esc(opts.src ? opts.src(src) : src)}" alt="${alt}">`)
    .replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (_, label, href) => `<a href="${opts.href ? opts.href(href) : href}">${label}</a>`)
    .replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>')
    .replace(/(^|[^\w*])\*([^*\s][^*]*)\*/g, '$1<em>$2</em>')
    .replace(/(^|[^\w])_([^_\s][^_]*)_(?!\w)/g, '$1<em>$2</em>');
  // A number keeps its unit on the same line.
  s = s.replace(/(\d) (?=(?:[KMG]iB|[kKMG]B|kbps|ms|s|kB\/s|KB\/s|MB\/s|MiB\/s|minutes|seconds|hours|days|hops|bytes)\b)/g, '$1\u00a0');
  return s.replace(/\u0000(\d+)\u0000/g, (_, i) => `<code>${codes[i]}</code>`);
}

/**
 * Block Markdown: #–#### headings (with ids), paragraphs, - and 1. lists,
 * ``` code, a line with only ![alt](src "caption") as a figure, and > lines as a
 * callout. HTML comments are dropped. Returns the HTML and the h2 outline.
 */
function markdown(text, opts = {}) {
  const lines = stripComments(text).replace(/\r/g, '').split('\n');
  const html = [];
  const outline = [];
  let figures = 0;
  let lastHeading = 'Table';
  for (let i = 0; i < lines.length; ) {
    const line = lines[i];
    if (!line.trim()) { i++; continue; }
    let m;
    if ((m = /^```(\w*)/.exec(line))) {
      const code = [];
      for (i++; i < lines.length && !/^```/.test(lines[i]); i++) code.push(lines[i]);
      i++;
      html.push(`<pre><code${m[1] ? ` class="language-${m[1]}"` : ''}>${esc(code.join('\n'))}</code></pre>`);
    } else if ((m = /^(#{1,4})\s+(.*)$/.exec(line))) {
      const level = Math.max(2, m[1].length);
      const content = inline(m[2].trim(), opts);
      const id = slugify(m[2]);
      if (level === 2) outline.push({ id, title: content });
      lastHeading = m[2].replace(/[*_`]/g, '').trim();
      html.push(`<h${level} id="${id}">${content}</h${level}>`);
      i++;
    } else if ((m = /^!\[([^\]]*)\]\((\S+)(?:\s+"([^"]*)")?\)\s*$/.exec(line))) {
      figures++;
      const src = opts.src ? opts.src(m[2]) : m[2];
      const caption = m[3] ? `<figcaption>${inline(m[3], opts)}</figcaption>` : '';
      html.push(`<figure><div class="figure-frame"><img src="${esc(src)}" alt="${esc(m[1])}" loading="lazy"></div>${caption}</figure>`);
      i++;
    } else if ((m = /^::figure\s+(\w+)\s+"([^"]*)"\s*$/.exec(line))) {
      // A diagram drawn in art.mjs, with its caption.
      figures++;
      const draw = paperFigures[m[1]];
      if (!draw) throw new Error(`no figure named ${m[1]}`);
      html.push(
        `<figure class="diagram"><div class="figure-frame" tabindex="0" role="group" aria-labelledby="${m[1]}-caption">${draw()}</div><figcaption id="${m[1]}-caption">${inline(m[2], opts)}</figcaption></figure>`,
      );
      i++;
    } else if (/^\|.*\|\s*$/.test(line) && /^\|[\s:|-]+\|\s*$/.test(lines[i + 1] || '')) {
      // A table: a header row, a |---| row, then body rows.
      const cells = (l) => l.trim().replace(/^\||\|$/g, '').split('|').map((c) => inline(c.trim(), opts));
      const headRow = cells(line);
      const body = [];
      for (i += 2; i < lines.length && /^\|/.test(lines[i]); i++) body.push(cells(lines[i]));
      html.push(
        `<div class="table" tabindex="0" role="region" aria-label="${esc(lastHeading)}"><table><thead><tr>${headRow.map((c) => `<th scope="col">${c}</th>`).join('')}</tr></thead><tbody>${body
          .map((r) => `<tr>${r.map((c, j) => (j ? `<td>${c}</td>` : `<th scope="row">${c}</th>`)).join('')}</tr>`)
          .join('')}</tbody></table></div>`,
      );
    } else if (/^>\s?/.test(line)) {
      const quote = [];
      for (; i < lines.length && /^>\s?/.test(lines[i]); i++) quote.push(lines[i].replace(/^>\s?/, ''));
      html.push(`<aside class="callout"><div>${markdown(quote.join('\n'), opts).html}</div></aside>`);
    } else if (/^\s*([-*]|\d+\.)\s+/.test(line)) {
      const ordered = /^\s*\d+\./.test(line);
      const items = [];
      for (; i < lines.length && lines[i].trim(); i++) {
        if (/^\s*([-*]|\d+\.)\s+/.test(lines[i])) items.push(lines[i].replace(/^\s*([-*]|\d+\.)\s+/, ''));
        else items[items.length - 1] += ' ' + lines[i].trim();
      }
      const tag = ordered ? 'ol' : 'ul';
      html.push(`<${tag}>${items.map((it) => `<li>${inline(it, opts)}</li>`).join('')}</${tag}>`);
    } else {
      const para = [];
      for (; i < lines.length && lines[i].trim() && !/^(#{1,4}\s|```|>|::|\||\s*([-*]|\d+\.)\s)/.test(lines[i]); i++) para.push(lines[i].trim());
      html.push(`<p>${inline(para.join(' '), opts)}</p>`);
    }
  }
  return { html: html.join('\n'), outline, figures };
}

const longDate = (iso) =>
  iso ? new Date(iso).toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric', timeZone: 'UTC' }) : '';

// Links in Markdown are written as the repository writes them; a path into
// the repository becomes a GitHub link, a page-relative path is kept.
const mdLinks = (root) => ({
  href: (h) => (/^(docs|apps|packages|crates)\//.test(h) || /^[A-Z_]+\.md$/.test(h) ? `${sourceFile}/${h}` : h),
  src: (s) => (/^(https?:|\/|data:)/.test(s) ? s : `${root}papers/${s}`),
});

const papersLede = 'Long-form explanations of how Mycel is built, for curious and technical readers.';
if (papers.length) {
  for (const paper of papers) {
    const root = '../../';
    const { meta } = paper;
    const body = markdown(stripComments(paper.body).replace(/^\s*#\s+.*\n/, ''), mdLinks(root));
    const title = meta.title || /^#\s+(.*)$/m.exec(paper.body)?.[1] || paper.slug;
    const outline = [...(meta.summary ? [{ id: 'summary', title: 'Summary' }] : []), ...body.outline];
    const metaLine = [`${paper.minutes} minute read`, meta.updated && `Updated ${longDate(meta.updated)}`, meta.based && `Based on ${esc(meta.based)}`]
      .filter(Boolean)
      .join(' · ');
    await writePage(
      `papers/${paper.slug}/index.html`,
      `${head({
        root, path: `/papers/${paper.slug}/`, title: `${title} · Mycel white papers`, description: meta.description || '',
        article: title, updated: meta.updated,
        entities: [{
          '@type': 'BreadcrumbList',
          itemListElement: [
            { '@type': 'ListItem', position: 1, name: 'Mycel', item: siteUrl },
            { '@type': 'ListItem', position: 2, name: 'White papers', item: new URL('papers/', siteUrl).href },
            { '@type': 'ListItem', position: 3, name: title },
          ],
        }],
      })}
<div class="opening on-black">
  ${nav({ root, current: 'papers' })}
  <div class="paper-head wrap">
    <p class="crumb"><a href="../">White papers</a></p>
    <h1>${inline(title)}</h1>
    ${meta.lede ? `<p class="paper-lede">${inline(meta.lede)}</p>` : ''}
    <p class="paper-meta">${metaLine}</p>
  </div>
</div>
<main id="main" class="paper wrap">
  <nav class="contents" aria-label="On this page">
    <p>On this page</p>
    <ul>${outline.map((o) => `<li><a href="#${o.id}">${o.title}</a></li>`).join('')}</ul>
  </nav>
  <article class="prose">
    ${meta.summary ? `<section class="summary" id="summary"><h2>Summary</h2><p>${inline(meta.summary)}</p></section>` : ''}
    ${body.html}
  </article>
</main>
${footer({ root })}`,
    );
  }
  await writePage(
    'papers/index.html',
    `${head({ root: '../', path: '/papers/', title: 'White papers · Mycel', description: papersLede })}
<div class="opening on-black">
  ${nav({ root: '../', current: 'papers' })}
  <div class="paper-head index wrap">
    <h1>White papers</h1>
    <p class="paper-lede">${papersLede}</p>
  </div>
</div>
<main id="main" class="papers-index section wrap">
  <ul class="paper-list">
    ${papers
      .map(
        (p) => `<li class="question"><h2><a href="${p.slug}/">${inline(p.meta.title || p.slug)}</a></h2>
      ${p.meta.description ? `<p>${inline(p.meta.description)}</p>` : ''}
      <p class="paper-time">${[`${p.minutes} minute read`, p.meta.updated && `Updated ${longDate(p.meta.updated)}`].filter(Boolean).join(' · ')}</p></li>`,
      )
      .join('\n    ')}
  </ul>
</main>
${footer({ root: '../' })}`,
  );
  // Pictures and drawings the papers use.
  for (const name of await readdir(join(here, 'papers'))) {
    if (!name.endsWith('.md')) await cp(join(here, 'papers', name), join(out, 'papers', name), { recursive: true });
  }
}

if (featuresSource) {
  const root = '../';
  const { meta, body } = frontMatter(featuresSource);
  // Each ## is a group: its first paragraphs are the intro, `::art <name>`
  // asks for a panel from art.mjs, and each ### is a feature.
  const groups = stripComments(body).split(/^##\s+/m).slice(1).map((chunk) => {
    const [titleLine, ...rest] = chunk.split('\n');
    let [intro, ...items] = rest.join('\n').split(/^###\s+/m);
    let art = '';
    intro = intro.replace(/^::art\s+(\w+)\s*$/m, (_, name) => {
      art = featureArt[name];
      if (!art) throw new Error(`no art named ${name}`);
      return '';
    });
    // Preserve existing links when a section gets a shorter heading.
    const anchor = titleLine.match(/\s+\{#([a-z0-9-]+)\}\s*$/);
    return {
      id: anchor ? anchor[1] : slugify(titleLine),
      title: (anchor ? titleLine.slice(0, anchor.index) : titleLine).trim(),
      intro: markdown(intro, mdLinks(root)).html,
      art,
      items: items.map((it) => {
        const [t, ...b] = it.split('\n');
        return { title: t.trim(), html: markdown(b.join('\n'), mdLinks(root)).html };
      }),
    };
  });
  const headline = meta.headline || meta.title || 'Features';
  await writePage(
    'features/index.html',
    `${head({ root, path: '/features/', title: `Messaging features and platform support · Mycel`, description: meta.description || headline })}
<div class="opening on-black">
  ${nav({ root, current: 'features' })}
  <div class="features-head wrap">
    <div class="features-head-text">
      <h1>${inline(headline)}</h1>
      ${meta.lede ? `<p class="features-lede">${inline(meta.lede)}</p>` : ''}
    </div>
    ${markStill(root, 168, 96)}
  </div>
</div>
<nav class="group-index" aria-label="Groups">
  ${groups.map((g) => `<a href="#${g.id}">${esc(g.title)}</a>`).join('\n  ')}
</nav>
<main id="main" class="feature-groups">
  ${meta.note ? `<div class="wrap features-note"><aside class="callout"><div><p>${inline(meta.note)}</p></div></aside></div>` : ''}
  ${groups
    .map(
      (g) => `<section class="feature-group${g.art ? '' : ' plain'}" id="${g.id}" aria-labelledby="${g.id}-title">
    <div class="split">
      <div class="split-intro"><h2 id="${g.id}-title">${esc(g.title)}</h2>${g.intro}</div>
      <div class="group-body">${g.art}<div class="feature-list">${g.items
        .map((it) => `<div><h3>${inline(it.title)}</h3>${it.html}</div>`)
        .join('')}</div></div>
    </div>
  </section>`,
    )
    .join('\n  ')}
</main>
${footer({ root })}`,
  );
}

await writePage('privacy/index.html', fillPage(await readFile(join(here, 'privacy', 'index.html'), 'utf8'), {
  HEAD: head({ root: '../', path: '/privacy/', title: 'Website privacy · Mycel', description: 'What the Mycel website and its hosting provider process, how invitations work, and which services open from external links.' }),
  NAV: nav({ root: '../', current: 'privacy-page' }),
  FOOTER: footer({ root: '../' }),
  REPO_URL: repoUrl,
  WEB_ANALYTICS_PRIVACY: analyticsToken
    ? '<p>Public pages use <a href="https://developers.cloudflare.com/web-analytics/data-metrics/data-origin-and-collection/">Cloudflare Web Analytics</a> to measure visits, page views and performance. It uses no cookies and does not run on the invitation page.</p>'
    : '',
}));

// The public tracker is for reproducible bugs only. Only enable addresses
// after the project has verified routing and arranged private triage.
function contactLink(address, subject) {
  if (!address) return 'A private inbox for these requests is not available yet. Please keep personal details out of public issues';
  if (!/^[a-z0-9][a-z0-9._+-]*@mycel-chat\.com$/i.test(address)) throw new Error('Invalid Mycel contact address');
  return `<a href="mailto:${address}?subject=${encodeURIComponent(subject)}">${address}</a>`;
}
for (const [slug, title, description] of [
  ['app-privacy', 'App privacy', 'What stays on your device, what peers and services can see, and how to control your data.'],
  ['terms', 'Terms of use', 'How to use the beta responsibly and where to get help.'],
  ['support', 'Help and safety', 'Get help with an invitation, delivery or recovery. Find out how to block a sender or report a concern.'],
]) {
  const content = await readFile(join(here, slug, 'index.html'), 'utf8');
  await writePage(`${slug}/index.html`, fillPage(`${head({root: '../', path: `/${slug}/`, title: `${title} · Mycel`, description})}
<div class="opening on-black">
  ${nav({root: '../', current: slug})}
  <div class="paper-head index wrap"><h1>${title}</h1><p class="paper-lede">${description}</p></div>
</div>
<main id="main" class="papers-index section wrap"><article class="prose">
${content}
</article></main>
${footer({root: '../'})}`, {
    REPO_URL: repoUrl,
    PRIVACY_CONTACT: contactLink(process.env.MYCEL_PRIVACY_EMAIL, 'Mycel privacy request'),
    SAFETY_CONTACT: contactLink(process.env.MYCEL_SAFETY_EMAIL, 'Mycel safety report'),
  }));
}

const sitemap = indexablePages.map(({ url, updated }) =>
  `  <url><loc>${esc(url)}</loc>${updated ? `<lastmod>${esc(updated)}</lastmod>` : ''}</url>`);
await writeFile(join(out, 'sitemap.xml'), `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${sitemap.join('\n')}\n</urlset>\n`);
await writeFile(join(out, 'robots.txt'), `User-agent: *\nAllow: /\n\nSitemap: ${siteUrl}sitemap.xml\n`);
const readingList = indexablePages.slice(1).map(({ title, url, description }) =>
  `- [${title}](${url}): ${description}`).join('\n');
await writeFile(join(out, 'llms.txt'), `# Mycel\n\n> ${siteDescription}\n\nMycel is experimental. Its cryptography and trust layer have not had an independent audit. See the homepage for release and build information.\n\n## Official resources\n\n- [Mycel website](${siteUrl}): Project overview, availability and answers to common questions.\n- [Source repository](${repoUrl}): Source code, licence and build instructions.\n${readingList}\n`);

for (const file of ['style.css', 'site.js', 'globe.js']) await cp(join(here, file), join(out, file));
// Colours, type and motion come from the shared design tokens, as in the apps.
await cp(join(root, 'design', 'tokens.css'), join(out, 'tokens.css'));
const inviteDir = join(out, 'invite');
await mkdir(inviteDir, {recursive: true});
const verifiedDownloads = nativeRelease ? builds.map(build =>
  `<p><a href="${esc(build.files[0].url)}">Install for ${esc(build.name)}</a></p>`) : [];
if (appleInstall) verifiedDownloads.unshift(`<p><a href="${esc(appleInstall)}">Install on iPhone or iPad</a></p>`);
const invitePage = await readFile(join(here,'invite','index.html'), 'utf8');
const fallback = verifiedDownloads.length ? verifiedDownloads.join('\n') :
  `<p>Keep this invitation open while you <a href="../#download">get Mycel</a>.</p>`;
await writeFile(join(inviteDir, 'index.html'), invitePage.replace(/<!-- native-install -->[\s\S]*?<!-- \/native-install -->/, fallback));
for (const file of ['invite.css', 'invite.js']) await cp(join(here, 'invite', file), join(inviteDir, file));
const bootHash = `'sha256-${createHash('sha256').update(bootScript).digest('base64')}'`;
const basePolicy = "default-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'; object-src 'none'; style-src 'self'; img-src 'self'; upgrade-insecure-requests";
const headers = await readFile(join(here, '_headers'), 'utf8');
await writeFile(join(out, '_headers'), fillPage(headers, {
  PUBLIC_POLICY: `${basePolicy}; script-src 'self' ${bootHash}${analyticsToken ? ' ' + analyticsScript : ''}; media-src 'self'; connect-src 'self'${analyticsToken ? ' ' + analyticsEndpoint : ''}`,
  INVITE_POLICY: `${basePolicy}; script-src 'self'`,
}));
// Android and Apple validate at the origin root, which is the site's own domain (mycel-chat.com).
const associations = join(out, '.well-known');
await mkdir(associations, {recursive: true});
// Direct APK signer from native-beta-2026-12-12.2. Keep it when adding
// Play's app signing certificate. A Play upload key must never be listed.
const directSigner = 'F9:0F:CD:0E:68:D0:57:11:ED:70:F7:0F:AD:37:BD:B0:27:F3:78:E9:2C:60:8B:5D:F8:D6:39:70:CF:63:1C:48';
const additional = process.env.MYCEL_ANDROID_CERT_SHA256 || '';
const signers = new Set([directSigner]);
for (const fingerprint of additional ? additional.split(',').map(value => value.trim()) : []) {
  if (!/^([0-9A-F]{2}:){31}[0-9A-F]{2}$/i.test(fingerprint)) throw new Error('Invalid Android release signing fingerprint');
  signers.add(fingerprint.toUpperCase());
}
await writeFile(join(associations, 'assetlinks.json'), JSON.stringify([{
    relation:['delegate_permission/common.handle_all_urls'],target:{namespace:'android_app',
    package_name:'com.atullal.mycel.nativeapp',sha256_cert_fingerprints:[...signers]}
  }]));
const appleApp = process.env.MYCEL_APPLE_APP_ID || 'G2RU5ZQR8P.com.atullal.mycel.native';
if (!/^[A-Z0-9]{10}\.com\.atullal\.mycel\.native$/.test(appleApp)) throw new Error('Invalid Apple application identifier');
await writeFile(join(associations, 'apple-app-site-association'), JSON.stringify({applinks:{
    details:[{appIDs:[appleApp],components:[{'/':'/invite/'},{'/':'/invite'}]}]}}));
await cp(join(here, 'security.txt'), join(associations, 'security.txt'));
await cp(join(here, 'assets'), join(out, 'assets'), { recursive: true });
// The 3D mark (design/brand/mark-3d): the opening's hero loop and its poster,
// and the stills, only the files the pages use.
await mkdir(join(out, 'assets', 'mark'), { recursive: true });
for (const file of markFiles) await cp(join(markDir, file), join(out, 'assets', 'mark', basename(file)));
for (const file of ['mycel-grow.mp4', 'mycel-grow.webm', 'mycel-grow-start.webp', 'mycel-grow-end.webp']) {
  await cp(join(root, 'design', 'brand', 'splash', file), join(out, 'assets', 'mark', file));
}
// GitHub Pages runs Jekyll unless told not to.
await writeFile(join(out, '.nojekyll'), '');

console.log(
  release
    ? `built site/dist for ${release.tag_name} (${builds.map((b) => b.name).join(', ') || 'no builds'})`
    : 'built site/dist without a release',
);
