# The website

Seven plain pages: no scripts, no tracking, no fonts or files from anywhere else. Light and
dark follow the visitor's system. **Nothing here is published, and nothing publishes it.**

| Path | What it is |
|---|---|
| `pages/*.html` | The words. Edit these. |
| `style.css` | The styles. The colours come from the app's Pine and Evergreen themes. |
| `build.mjs` | Puts the pages in their frame and makes the tables. Plain Node, no packages. |
| `check.mjs` | Checks links (here, in the README and in `docs/`), the notice about Power BI, and words we don't use. |
| `public/` | The finished site, committed. Only `public/img/` is edited by hand. |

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
| Known limits | the part of `docs/KNOWN-LIMITS.md` marked `site:limits` |
| Version, and what is not released yet | `CHANGELOG.md` |

## At the next release

When `CHANGELOG.md` gets a version after 1.7.0, the *Next release* marks and the "not
released yet" boxes go away with the next build, and CI fails until that build is
committed. See it first: `node site/build.mjs --as 1.8.0 --out /tmp/charted-site`. That is
right only if the release carries the `.dmg` and the `.msi` and everything marked. The
README has the same marks by hand (*(next)* and "Where it stands").

## Pictures

`img/report-light.webp`, `img/report-dark.webp` and `img/import-light.webp` are 2880 by
1800, from charted's own sample, taken by `ui/demo/site.shots.ts` in Chromium on Linux and
saved as WebP at quality 88. They are placeholders: the Mac shots are listed in
[docs/demos/launch-video.md](../docs/demos/launch-video.md). Never use Microsoft's samples,
or pictures of them.

## Publishing it, when the owner decides

`public/` is a folder of static files with relative links, so it works on any host and
under any path.

| Option | For | Against |
|---|---|---|
| GitHub Pages | Free, beside the code, deployed by a small workflow. Works without a domain. | Needs a workflow with permission to publish. |
| Cloudflare Pages or Netlify | Previews for each pull request. | One more account with access to the repository. |
| A folder on an existing website | One place for everything. | Copied by hand, or by a script nobody has written. |
