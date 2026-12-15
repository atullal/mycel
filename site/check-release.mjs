// Check the generated files, including optional install and support destinations.
// Run after build.mjs. No network access or store credentials are needed.
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';
import { join, relative as relativePath, sep } from 'node:path';
import { readFile, readdir } from 'node:fs/promises';
const read = path => readFile(new URL(`./dist/${path}`, import.meta.url), 'utf8');
// Pages excludes dotfiles by default. Only publish our explicit allowlist,
// including the directory itself. Never let the archiver follow a symlink.
const hidden = [];
const dist = fileURLToPath(new URL('./dist/', import.meta.url));
for (const entry of await readdir(dist, { recursive: true, withFileTypes: true })) {
  const relative = relativePath(dist, join(entry.parentPath, entry.name)).split(sep).join('/');
  assert.ok(entry.isDirectory() || entry.isFile(), 'Unexpected archive entry ' + relative);
  if (relative.split('/').some(part => part.startsWith('.'))) hidden.push(relative);
}
assert.deepEqual(hidden.sort(), [
  '.nojekyll', '.well-known', '.well-known/apple-app-site-association',
  '.well-known/assetlinks.json', '.well-known/security.txt'
]);
const home = await read('index.html');
const invite = await read('invite/index.html');
// The navigation must keep a route to downloads even without release metadata.
assert.match(home, /<a class="pill-download" href="#download">Download<\/a>/);
assert.match(home, /<section id="download"/);
assert.doesNotMatch(home, /Check app availability|href="undefined"/);
const installers = [...home.matchAll(/<a class="file-button" href="([^"]+)"/g)].map(m => m[1]);
const offers = [...home.matchAll(/<a class="button" data-system="(mac|linux|android|windows)" href="([^"]+)"/g)];
if (process.env.MYCEL_NATIVE_BETA_TAG) {
  assert.deepEqual(offers.map(match => match[1]).sort(), ['android', 'linux', 'mac']);
  const match = home.match(/class="release-meta">(?:Beta|Version) (\d+\.\d+\.\d+) ·/);
  assert.ok(match, 'Missing native download version');
  if (home.includes('class="release-meta">Beta ')) {
    assert.ok(home.includes(`href="#status">Beta ${match[1]}</a>`), 'Hero version mismatch');
  }
  assert.equal(installers.length, 3);
  for (const url of installers) {
    assert.ok(new URL(url).pathname.split('/').pop().startsWith('mycel-native_' + match[1] + '_'));
    assert.ok(invite.includes(url), 'Missing invitation download ' + url);
    assert.ok(new URL(url).pathname.includes('/releases/download/' + process.env.MYCEL_NATIVE_BETA_TAG + '/'));
  }
}
for (const [, system, url] of offers) {
  assert.ok(installers.includes(url), system + ' download missing from platform list');
  assert.equal(new URL(url).origin, 'https://github.com');
}
if (installers.length) {
  assert.ok(offers.length > 0, 'missing platform download buttons');
  assert.match(home, /href="[^"]+\/SHA256SUMS"/);
} else if (!process.env.MYCEL_IOS_INSTALL_URL) {
  assert.match(home, /href="[^"]+\/releases">[^<]*<svg[^>]+.*Downloads on GitHub/);
}
for (const asset of ['style.css', 'site.js', 'tokens.css', 'globe.js']) {
  assert.ok(home.includes(asset + '?v='), asset + ' needs a cache version');
}
const sitemap = await read('sitemap.xml');
const [link] = JSON.parse(await read('.well-known/assetlinks.json'));
const [apple] = JSON.parse(await read('.well-known/apple-app-site-association')).applinks.details;
assert.equal(link.target.package_name, 'com.atullal.mycel.nativeapp');
assert.deepEqual(link.relation, ['delegate_permission/common.handle_all_urls']);
const fingerprints = link.target.sha256_cert_fingerprints;
assert.equal(new Set(fingerprints).size, fingerprints.length);
assert.ok(fingerprints.includes('F9:0F:CD:0E:68:D0:57:11:ED:70:F7:0F:AD:37:BD:B0:27:F3:78:E9:2C:60:8B:5D:F8:D6:39:70:CF:63:1C:48'));
for (const value of (process.env.MYCEL_ANDROID_CERT_SHA256 || '').split(',').filter(Boolean)) {
  assert.ok(fingerprints.includes(value.trim().toUpperCase()));
}
assert.deepEqual(apple.appIDs, [process.env.MYCEL_APPLE_APP_ID || 'G2RU5ZQR8P.com.atullal.mycel.native']);
assert.deepEqual(apple.components, [{'/': '/invite/'}, {'/': '/invite'}]);
assert.doesNotMatch(invite, /cloudflareinsights|data-cf-beacon/);
for (const slug of ['app-privacy', 'terms', 'support']) {
  assert.ok(home.includes(`href="${slug}/"`));
  assert.ok(sitemap.includes(`https://mycel-chat.com/${slug}/`));
  assert.doesNotMatch(await read(`${slug}/index.html`), /\{\{[A-Z_]+\}\}/);
}
for (const [page, address] of [['support', process.env.MYCEL_SAFETY_EMAIL], ['app-privacy', process.env.MYCEL_PRIVACY_EMAIL]]) {
  const html = await read(page + '/index.html');
  if (address) assert.ok(html.includes(`mailto:${address}?`));
  else assert.doesNotMatch(html, /mailto:/);
}
// The platform section advertises only install destinations from the download list.
assert.ok(home.includes('hero-mark'));
assert.doesNotMatch(home, /assets\/screens\/|Build instructions|Build from source|Xcode/);
const overview = home.match(/<section id="platforms".*?<\/section>/s)?.[0];
assert.ok(overview);
for (const name of ['macos', 'linux', 'android', 'ios']) {
  const path = `assets/platforms/${name}.svg`;
  assert.ok(overview.includes(`src="${path}" alt=""`));
  assert.match(await read(path), /^<svg /);
}
for (const [, system, url] of offers) {
  if (system !== 'windows') assert.ok(overview.includes(`href="${url}"`), system);
}
const features = await read('features/index.html');
assert.doesNotMatch(features, /\{\{APPLE_AVAILABILITY\}\}|require a build from source/);
const appleInstall = process.env.MYCEL_IOS_INSTALL_URL || '';
const appleHosts = new Set(['testflight.apple.com', 'apps.apple.com']);
for (const html of [home, overview, invite]) {
  const links = [...html.matchAll(/<a\b[^>]*?\bhref="([^"]+)"/g)]
    .map(([, value]) => new URL(value.replaceAll('&amp;', '&'), 'https://mycel-chat.com/'))
    .filter(url => appleHosts.has(url.hostname));
  if (appleInstall) {
    assert.ok(links.length, 'Missing Apple install link');
    for (const link of links) assert.equal(link.href, new URL(appleInstall).href);
  } else {
    assert.equal(links.length, 0, 'Unexpected Apple install link');
  }
}
if (appleInstall) {
  assert.doesNotMatch(overview, /Coming soon/);
} else {
  assert.match(overview, /<div class="platform-option">[^]*?iPhone and iPad[^]*?Coming soon/);
}
async function pngSize(path) {
  const file = await readFile(new URL(`./dist/${path}`, import.meta.url));
  assert.equal(file.toString('ascii', 1, 4), 'PNG', path);
  return [file.readUInt32BE(16), file.readUInt32BE(20)];
}
assert.ok(home.includes('<meta property="og:image" content="https://mycel-chat.com/assets/mycel-social.png">'));
assert.deepEqual(await pngSize('assets/mycel-social.png'), [1280, 640]);
assert.ok((await read('support/index.html')).includes('id="link-devices"'));
console.log('Invite associations, install destinations, platform logos and support pages passed.');
