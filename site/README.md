# The website

Eight plain pages: no scripts, no tracking, nothing loaded from anywhere else. The first leads
with the whole tool, on Mac, Windows and Linux; its headline and order are the owner's
decisions 1 and 1a in [docs/LAUNCH-IDEAS.md](../docs/LAUNCH-IDEAS.md#decisions). Starting from
a schema has a page of its own, `schema.html`. Light and
dark follow the visitor's system. **Nothing here is published, and nothing publishes it.**

| Path | What it is |
|---|---|
| `pages/*.html` | The words. Edit these. |
| `style.css` | The styles. The colours come from the app's Pine and Evergreen themes. |
| `build.mjs` | Puts the pages in their frame and makes the tables. Plain Node, no packages. |
| `check.mjs` | Checks links (here, in the README and in `docs/`), the notice about Power BI, and words we don't use. |
| `public/` | The finished site, committed. Only `public/img/` and `public/fonts/` are edited by hand. |

`{{picture name | description}}` in a page is a picture in light and dark, with its size read
from the file, and a closer crop for phones where there is a `name-small-*.webp`.

```sh
node site/build.mjs            # after changing a page or a source
node site/build.mjs --check    # what CI runs: fails when public/ is stale
node site/check.mjs            # links and wording
python3 -m http.server -d site/public 8000    # look at it
```

## Where the tables come from

| On the site | Source |
|---|---|
| DAX functions | `docs/dax-support.md`, itself made from `crates/dax/src/catalog.rs` |
| "Compared with Power BI", and the count of queries that agree | `conformance/`: the queries, Power BI's recorded answers, the known differences and the test model. That charted still gives those answers is checked by the conformance test. |
| What comes across | the two tables in `docs/powerbi.md` |
| Visuals | `crates/agent/src/catalog.json`, made from the UI's registry |
| Agents, their sign-in commands and pages | `crates/agent/src/provider.rs` |
| The sample gallery and its pictures | `ui/src/gallery/samples.ts` and `ui/src/gallery/pictures`, which `tools/gallery-pictures.mjs` takes |
| The themes on the home page | `ui/src/design/appThemes.ts` |
| Known limits | the part of `docs/KNOWN-LIMITS.md` marked `site:limits` |
| Version, and what is not released yet | `CHANGELOG.md` |

## At the next release

When `CHANGELOG.md` gets a version after 1.7.0, the *Next release* marks and the "not
released yet" boxes go away with the next build, and CI fails until that build is
committed. See it first: `node site/build.mjs --as 1.8.0 --out /tmp/charted-site`. That is
right only if the release carries the `.dmg` and the `.msi` and everything marked. The
README has the same marks by hand (*(next)* and "Where it stands").

## Pictures

All of them are charted itself in a hidden browser, taken by `ui/demo/site.shots.ts` in light
and dark:

| Picture | What it shows |
|---|---|
| `summary`, `transform`, `model`, `design`, `own` | The home page: samples of the gallery, the query editor, the model, a page with one bar chosen, and a window arranged another way. |
| `way-*`, `import` | The three ways to start, and the import report after one visual of the sample was changed to a kind charted doesn't have. |
| `schema`, `clinic`, `export` | From a schema to an export. `ui/demo/site.clinic.ts` has the schema, and builds the page on made-up rows through `charted mcp`: the tools an agent gets, called by a script. No AI runs. |

```sh
bin/heavy cargo build -p charted-cli
pnpm -C ui exec playwright test -c demo/themes.config.ts "demo/site\.shots"
```

Look at each one, then copy them from `/tmp/charted-themes/site` to `public/img/`. The data in
all of them is made up, and the captions say so. Never use Microsoft's samples, or pictures of
them. Pictures from the Mac app are listed in
[docs/demos/launch-video.md](../docs/demos/launch-video.md).

## The look

The colours come from Pine and Evergreen, and the letters from the app's own typeface: Inter,
in `public/fonts/` with its licence (the file is `@fontsource-variable/inter`'s Latin one).
Names of tables and columns are in the fixed-width face. The story's steps stand on an axis,
like the one in charted's mark.

## Publishing it, when the owner decides

`public/` is a folder of static files with relative links, so it works on any host and
under any path.

| Option | For | Against |
|---|---|---|
| GitHub Pages | Free, beside the code, deployed by a small workflow. Works without a domain. | Needs a workflow with permission to publish. |
| Cloudflare Pages or Netlify | Previews for each pull request. | One more account with access to the repository. |
| A folder on an existing website | One place for everything. | Copied by hand, or by a script nobody has written. |
