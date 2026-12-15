# The Mycel website

The static Mycel website, including the homepage, features, white papers,
website privacy and invitations. Its colours, type and motion come from the shared design tokens
(`design/tokens.css`, copied in at build time), the same ones the native apps
use, and it follows the brand rules in `design/DESIGN.md`. Platform logos and artwork are served locally. Production can
load the Cloudflare Web Analytics beacon described below.

```sh
node site/build.mjs                 # writes site/dist
python3 -m http.server -d site/dist # http://localhost:8000
```

`build.mjs` has no dependencies (Node 22 or later). It reads
`SITE_RELEASE_JSON=<file>` if provided and shows direct downloads for a full
release with published checksums. Without a qualifying release it links to
the releases page. CI reads the release list from GitHub before building.
Set `MYCEL_NATIVE_BETA_TAG` to the exact native prerelease to offer it.
When pinned, the build stops before replacing the site if the Mac, Linux or
Android installer or the checksum file is missing or points to a different tag.
To preview the public downloads locally, use the same release data as the site.
Read the pinned tag from the repository to match the deployed release.

```sh
mycel_releases="$(mktemp)"
gh api 'repos/mycel-org/mycel/releases?per_page=30' > "$mycel_releases"
export SITE_RELEASE_JSON="$mycel_releases" MYCEL_NATIVE_BETA_TAG="$(gh variable get MYCEL_NATIVE_BETA_TAG --repo mycel-org/mycel)"
node site/build.mjs && node site/check-release.mjs
python3 -m http.server --bind 127.0.0.1 --directory site/dist 8000
```

Before changing the release tag, review the download guidance, nearby name
sharing, delivery defaults, device linking and personal notes on the home,
features, support and app privacy pages against the new binaries.

| File | What it is |
|---|---|
| `index.html` | the home page, with `{{PLACEHOLDERS}}` that `build.mjs` fills (`{{HEAD}}`, `{{NAV}}` and `{{FOOTER}}` are shared with every page) |
| `style.css` | the layout; colours and type come from `design/tokens.css` |
| `assets/` | web copies of the lockups (`design/brand/`, with the 3D mark still trimmed to 160 px), the platform logos, the globe drawing and the native-app screenshots used outside the landing page (`screens/<platform>-<view>-{light,dark}.png`) |
| `globe.js`, `coastlines.json` | the turning globe in “How messages travel” |
| `features/index.md` | the features page, if present: `headline`, `description`, `lede` and `note` front matter; each `##` is a group (append `{#previous-id}` to keep a link stable), each `###` a feature, and a `::art <name>` line puts that group's panel from `art.mjs` above its features |
| `papers/<slug>.md` | white papers, if present, with `title`, `description`, `lede`, `summary`, `updated`, `based` and `order` front matter; `>` lines are callouts, tables work, a line with only `![alt](src "caption")` is a figure, and `::figure <name> "caption"` draws a diagram from `art.mjs` |
| `assets/mark/` (built) | The opening uses the Mycel grow-in splash from `design/brand/splash/`. It plays once and holds its last frame. Reduced motion, data saving and playback failure use a still. The features page uses the 256 and 512 stills from `design/brand/mark-3d/`. |
| `art.mjs` | the features page panels, built from the apps' own elements, and the white paper diagrams, as inline HTML and SVG in token colours; used at build time only |
| `invite/` | the page an invite link opens |
| `site.js` | offers the build for the visitor's system, opens the phone menu and runs the globe |
| `build.mjs` | page generator, release links, canonical metadata, sitemap, crawler instructions and security headers |
| `_headers` | Cloudflare security headers and the invitation page’s cache and indexing policy |
| `privacy/` | what the website and its host process |
| `security.txt` | vulnerability reporting location and policy, served from `/.well-known/` |
| `wrangler.jsonc` | production static assets and domain for Cloudflare Workers |

## Store links and support

The site emits the direct Android beta certificate and Apple project ID by default.
For Play, add the app signing certificate in `MYCEL_ANDROID_CERT_SHA256` (colon-separated
SHA-256, commas between certificates). Verify the identifier in the signed app before
setting `MYCEL_APPLE_APP_ID`. Set `MYCEL_IOS_INSTALL_URL` to the official TestFlight join
or App Store product URL. The invitation page, platform logos and download list share this destination. Without it, iPhone and iPad show a pending release with no install link.

Set `MYCEL_SAFETY_EMAIL` and `MYCEL_PRIVACY_EMAIL` only after testing receipt and
replies on monitored mycel-chat.com aliases. Without them the site explains that a private inbox
is unavailable. Never post abuse reports or private data to GitHub issues.
The app policy lives at /app-privacy/, separate from website privacy at /privacy/.
Before promoting a store build, review all policies against that build and verify
the private reporting and moderation workflow end to end.

## Production deployment

Build from the commit being shipped and deploy the generated files with
Wrangler. Export the optional store and contact variables listed above in the
build shell first. GitHub repository variables do not automatically reach a local
Cloudflare build. The project uses static assets and needs no Worker runtime secrets.

```sh
mycel_releases="$(mktemp)"
gh api 'repos/mycel-org/mycel/releases?per_page=30' > "$mycel_releases"
export SITE_RELEASE_JSON="$mycel_releases" SITE_SOURCE_REF="$(git rev-parse HEAD)" \
  MYCEL_NATIVE_BETA_TAG="$(gh variable get MYCEL_NATIVE_BETA_TAG --repo mycel-org/mycel)" \
  MYCEL_WEB_ANALYTICS_TOKEN="$(gh variable get MYCEL_WEB_ANALYTICS_TOKEN --repo mycel-org/mycel)"
node site/build.mjs && node site/check-release.mjs
wrangler deploy --dry-run --config site/wrangler.jsonc
wrangler deploy --config site/wrangler.jsonc
```

Cloudflare manages HTTPS for `mycel-chat.com` and serves the security headers
from the build. The Web Analytics site token is public and enables the
cookieless beacon on public pages. The invitation page loads its own
stylesheet and script and has no analytics beacon.
The Site workflow also maintains the legacy GitHub Pages
address. Native beta tags cannot deploy to this environment. After verifying
all three public downloads against the release checksums and updating
`MYCEL_NATIVE_BETA_TAG`, run `gh workflow run site.yml --ref main` to refresh
the mirror from the protected branch. Public pages point search engines to their canonical URLs on the
custom domain.
