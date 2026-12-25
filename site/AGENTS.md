# Landing-site guidance

## Scope

Applies to `site/**`.

## Purpose

Owns the static rmdv landing site, its accessibility/SEO content, browser
enhancements, screenshots, fonts, and Cloudflare Workers static-asset payload.
It is separate from the Rust application and has no Cargo build boundary.

## Start here

- [`index.html`](index.html) — page structure, metadata, JSON-LD, and inline bootstrap
- [`zh-tw/index.html`](zh-tw/index.html) — the same page in Traditional Chinese, edited by hand together with `index.html`
- [`changelog/index.html`](changelog/index.html) and [`zh-tw/changelog/index.html`](zh-tw/changelog/index.html) — what each version brings; a release adds its entry at the top of both, with the version as the `id`. Under the few sentences and the picture, the "All changes" list names every change in the release notes, one short line each; only the newest version has it open. The app's update banner opens this page
- [`docs/`](docs/index.html), [`zh-tw/docs/`](zh-tw/docs/index.html) — the documentation, built from the Markdown in [`../docs/user/`](../docs/user/); never edit these pages by hand
- [`docs.css`](docs.css) — layout of the documentation pages; they also use `style.css` and `app.js`
- [`app.js`](app.js) — download choice, film, theme gallery, keyboard layer, and command palette
- [`style.css`](style.css) — layout, responsive behavior, and visual system
- [`_headers`](_headers) — CSP, security headers, and cache policy
- [`../wrangler.jsonc`](../wrangler.jsonc) — `./site` asset directory and custom domain
- [`../.github/workflows/deploy-site.yml`](../.github/workflows/deploy-site.yml) — manual-only deployment workflow

## Architecture and boundaries

- This is a static asset tree: `wrangler.jsonc` publishes `site/` directly;
  the Rust package does not build or bundle these files.
- `index.html` owns content and document semantics, `style.css` owns visual
  presentation, and `app.js`/`ghost.js` provide progressive browser behavior.
  Keep the page usable with the static HTML when JavaScript enhancement fails.
- Both pages share `style.css` and `app.js`. Text that `app.js` shows is either
  in a `data-` attribute of the page or goes through its `say(english, chinese)`.
- Keep the `codecs` in the type of each video `<source>`. Without them, Safari on a Mac that cannot decode AV1 still picks `film.webm` and stays at the first frame.
- Cloudflare's static files ignore Range requests, so Chrome cannot jump inside a video from its address. `app.js` fetches the film whole and plays it from memory (`blob:` in the CSP).
- The film and the app pictures come from [`../scripts/site-media/`](../scripts/site-media/README.md). The film is drawn, not recorded: when the app's look changes, update its scenes too.
  `data-at` on the `.tour-step` buttons is the start of each step in seconds.
- The Homebrew command is in both pages with `hidden`. Remove `hidden` only
  when `brew install --cask` works from the public tap.
- `build-docs.mjs` turns `docs/user/en` and `docs/user/zh-tw` into committed
  pages, so a deploy still needs no build. The page order and the menu are in
  its `GROUPS`. Both languages must have the same headings, tables, lists,
  pictures and keys; heading ids come from the English page in both.
- `_headers` is part of the deployment contract. The Content-Security-Policy
  hashes cover the inline scripts in `index.html`; changing an inline script
  requires updating the matching hash deliberately.
- Deploys run locally with `wrangler deploy` by the owner. The `deploy-site`
  workflow currently fails: the repo has no `CLOUDFLARE_API_TOKEN` secret.
- The deploy workflow is `workflow_dispatch` only (checked by `tests/workflows.rs`). Do not imply that a local
  site edit is live until an explicit deployment and live check has happened.

## Commands

- The landing pages have no build command; review static changes against the files above and `git diff --check`.
- `node site/check-shortcuts.mjs` — verify the static app-shortcut reference against the native bindings under `src/app/` and guard its non-interactive boundary.
- `node site/check-pages.mjs` — compare the pages of the two languages part by part (add new pages to its `pairs`), and check local files and the CSP hash.
- `node site/build-docs.mjs` — rebuild the documentation after a change in `docs/user/`, `docs.css` or `app.js`. `--check` fails when a page is out of date, a link or picture is missing, the languages differ, or a key of the app's shortcut sheet is not documented.
- `wrangler deploy` — the deployment command configured by the repository's manual workflow; run only when publishing is explicitly in scope.

### Local deployment runtime

- Wrangler 4 requires Node 22 or newer. Before any local deploy, load NVM and
  select Node 22 explicitly: `source ~/.nvm/nvm.sh && nvm use 22`.
- Verify `node --version` and `npx wrangler whoami` before `npx wrangler deploy`.
- Use the authenticated local Wrangler path for owner-approved production
  deployments, then verify the live homepage and `llms.txt` separately.

## Editing constraints

- Keep canonical URLs, metadata, JSON-LD, Open Graph/Twitter content, visible
  copy, `llms.txt`, `robots.txt`, `sitemap.xml`, and `zh-tw/index.html` consistent when product
  claims or navigation change.
- Preserve keyboard access, focus restoration, reduced-motion behavior,
  semantic controls, and the CSP/security headers when editing interactions.
- Keep screenshots, fonts, and other binary assets under `site/assets/`; do not
  replace them with remote dependencies without an explicit product decision.
- Deployment is separate from editing. Do not modify workflow triggers or
  claim a Cloudflare release as part of a local documentation or code change.

## Verification

1. Inspect the changed HTML, CSS, JS, metadata, and headers together.
2. Run both `check-*.mjs` scripts, `node site/build-docs.mjs --check` and `git diff --check`.
3. If deployment is requested, use the manual workflow/Wrangler path and verify the live domain separately.

## Status and handoff

- [Current status](../PROJECT_STATUS.md)
- [Deploy workflow](../.github/workflows/deploy-site.yml)
