// Check the generated files, including optional install and support destinations.
// Run after build.mjs. No network access or store credentials are needed.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
const read = path => readFile(new URL(`./dist/${path}`, import.meta.url), 'utf8');
const home = await read('index.html');
const invite = await read('invite/index.html');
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
// Check the actual PNGs, including the dark-mode variants the browser may swap in.
async function screenshotSize(path) {
  const file = await readFile(new URL(`./dist/${path}`, import.meta.url));
  assert.equal(file.toString('ascii', 1, 4), 'PNG', path);
  return [file.readUInt32BE(16), file.readUInt32BE(20)];
}
for (const [tag, path] of home.matchAll(/<(?:img|source) [^>]*?src(?:set)?="(assets\/screens\/[^"]+\.png)"[^>]*>/g)) {
  const size = await screenshotSize(path);
  if (tag.startsWith('<source')) {
    assert.deepEqual(size, await screenshotSize(path.replace('-dark.png', '-light.png')), path);
  } else {
    assert.match(tag, /alt="[^"]+"/, path);
    assert.ok(tag.includes(`width="${size[0]}"`) && tag.includes(`height="${size[1]}"`), path);
  }
}
assert.ok((await read('support/index.html')).includes('id="link-devices"'));
if (process.env.MYCEL_IOS_INSTALL_URL) {
  const url = process.env.MYCEL_IOS_INSTALL_URL.replaceAll('&', '&amp;');
  for (const html of [home, invite]) assert.ok(html.includes(`href="${url}"`));
} else {
  assert.doesNotMatch(invite, /testflight\.apple\.com|apps\.apple\.com/);
}
console.log('Invite associations, install destinations, screenshots and support pages passed.');
