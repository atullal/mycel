# The Mycel website

One static page: what Mycel is, the downloads of the newest release, and its
status. Its colours, type and motion come from the shared design tokens
(`design/tokens.css`, copied in at build time), the same ones the native apps
use, and it follows the brand rules in `design/DESIGN.md`. It loads nothing
from other sites.

```sh
node site/build.mjs                 # writes site/dist
python3 -m http.server -d site/dist # http://localhost:8000
```

`build.mjs` has no dependencies (Node 22 or later). It asks GitHub for the
newest release and writes the download links into the page; without network
access the page links to the releases list instead. `SITE_RELEASE_JSON=<file>`
builds from a saved release.

| File | What it is |
|---|---|
| `index.html` | the home page, with `{{PLACEHOLDERS}}` that `build.mjs` fills (`{{HEAD}}`, `{{NAV}}` and `{{FOOTER}}` are shared with every page) |
| `style.css` | the layout; colours and type come from `design/tokens.css` |
| `assets/` | web copies of the lockups (`design/brand/`, with the 3D mark still trimmed to 160 px), the icons, the globe drawing and the native-app screenshots (`screens/<platform>-<view>-{light,dark}.png`) |
| `globe.js`, `coastlines.json` | the turning globe in “Three ways a message reaches someone” |
| `features/index.md` | the features page, if present: `headline`, `description`, `lede` and `note` front matter; each `##` is a group, each `###` a feature, and a `::art <name>` line puts that group's panel from `art.mjs` above its features |
| `papers/<slug>.md` | white papers, if present, with `title`, `description`, `lede`, `summary`, `updated`, `based` and `order` front matter; `>` lines are callouts, tables work, a line with only `![alt](src "caption")` is a figure, and `::figure <name> "caption"` draws a diagram from `art.mjs` |
| `assets/mark/` (built) | copied by `build.mjs` from `design/brand/mark-3d/`: the opening's hero loop (`mark-hero-480.webm`, VP9 with alpha; `.mp4`, HEVC with alpha for Safari, chosen in `site.js`; poster `.webp`, all that shows under reduced motion) and the 256 and 512 stills for the features head |
| `art.mjs` | the features page panels, built from the apps' own elements, and the white paper diagrams, as inline HTML and SVG in token colours; used at build time only |
| `invite/` | the page an invite link opens |
| `site.js` | offers the build for the visitor's system, opens the phone menu and runs the globe |
| `build.mjs` | the build; `MAC_SIGNED` says whether to show how to open an unsigned Mac app |

The Site workflow (`.github/workflows/site.yml`) builds the page on pull
requests and publishes it to GitHub Pages from `main` and when a release
changes.
