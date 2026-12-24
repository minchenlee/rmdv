// Builds the documentation pages (site/docs/, site/zh-tw/docs/) from the
// Markdown in docs/user/. The pages are committed, so a deploy needs no build.
//
//   node site/build-docs.mjs          write the pages
//   node site/build-docs.mjs --check  fail if a page is out of date, a link or
//                                     picture is missing, or the languages differ
//
// This reads only the Markdown that docs/user/ uses. An unknown construct
// shows as plain text: look at the page after you write one.
import crypto from 'node:crypto';
import fs from 'node:fs';

const root = new URL('../', import.meta.url);
const file = (path) => new URL(path, root);
const read = (path) => fs.readFileSync(file(path), 'utf8');
const failures = [];

const GROUPS = [
  { en: 'Start', zh: '開始使用', pages: ['install', 'quick-start'] },
  { en: 'Read and edit', zh: '閱讀與編輯', pages: ['reading', 'editing', 'changes', 'search', 'mindmap'] },
  { en: 'Files and automation', zh: '檔案與自動化', pages: ['formats', 'export', 'cli'] },
  { en: 'Reference', zh: '參考', pages: ['shortcuts', 'settings', 'troubleshooting'] },
];
const ORDER = GROUPS.flatMap((g) => g.pages);

// A picture has a light and a dark version. The Markdown names the dark one
// (site/assets/docs/NAME-dark.webp); the page shows the one that fits its theme.
const PICTURE_SIZE = [1280, 800];

const LANGS = {
  en: {
    dir: 'en', out: 'site/docs/', base: '/docs/', home: '/', lang: 'en', locale: 'en_US',
    t: {
      title: 'rmdv documentation', intro: 'How to install rmdv, read and edit with it, and use it from a script.',
      docs: 'Docs', skip: 'Skip to content', install: 'Install', other: '中文', menu: 'All pages', onPage: 'On this page',
      prev: 'Previous', next: 'Next', edit: 'Edit this page on GitHub', theme: 'Switch between light and dark',
      copy: 'Copy', copied: 'Copied', zoom: 'View the picture at full size', site: 'Page',
      palettePlaceholder: 'Go to a page…', palette: 'Command palette', command: 'Command', commands: 'Commands',
      cheat: 'Keyboard shortcuts for this website', scroll: 'scroll down, up', ends: 'go to top, bottom',
      light: 'switch light or dark', list: 'this list', close: 'close', picture: 'Picture', closePicture: 'Close image',
      zoomHint: 'Click the image to zoom. Esc closes it.', news: 'What\'s new', find: 'Find a page',
    },
  },
  zh: {
    dir: 'zh-tw', out: 'site/zh-tw/docs/', base: '/zh-tw/docs/', home: '/zh-tw/', lang: 'zh-Hant', locale: 'zh_TW',
    t: {
      title: 'rmdv 使用說明', intro: '安裝 rmdv、用它閱讀和編輯，以及從腳本操作它。',
      docs: '使用說明', skip: '跳到內容', install: '安裝', other: 'English', menu: '所有頁面', onPage: '這一頁的內容',
      prev: '上一頁', next: '下一頁', edit: '在 GitHub 上修改這一頁', theme: '切換深色或淺色',
      copy: '複製', copied: '已複製', zoom: '放大圖片', site: '頁面',
      palettePlaceholder: '前往頁面…', palette: '指令面板', command: '指令', commands: '指令',
      cheat: '這個網站的快捷鍵', scroll: '往下、往上捲', ends: '到最上面、最下面',
      light: '切換深淺色', list: '這張表', close: '關閉', picture: '圖片', closePicture: '關閉圖片',
      zoomHint: '點圖片可以放大，按 Esc 關閉。', news: '更新內容', find: '找頁面',
    },
  },
};

const escape = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
const slugOf = (s) => s.toLowerCase().replace(/<[^>]+>|`/g, '').replace(/[^a-z0-9 -]/g, '').trim().replace(/ +/g, '-');

// ⌘⇧E is three keycaps. app.js shows Ctrl and Alt for ⌘ and ⌥ off the Mac.
function keycaps(keys) {
  const caps = [...keys.match(/^[⌘⌥⇧⌃]*/)[0]];
  const rest = keys.slice(caps.join('').length);
  if (rest) caps.push(rest);
  return `<span class="cap">${caps.map((c) => `<kbd${c === '⌘' || c === '⌥' ? ' data-mod' : ''}>${escape(c)}</kbd>`).join('')}</span>`;
}

function inline(text, ctx) {
  const kept = [];
  const keep = (html) => `\u0000${kept.push(html) - 1}\u0000`;
  let s = text
    .replace(/<kbd>(.+?)<\/kbd>/g, (_, k) => keep(keycaps(k)))
    .replace(/(?<!`)(`+)(?!`)(.+?)(?<!`)\1(?!`)/g, (_, ticks, c) => keep(`<code>${escape(c.replace(/^ (.*) $/, '$1'))}</code>`));
  s = escape(s)
    .replace(/\*\*(.+?)\*\*/g, '<strong>$1</strong>')
    .replace(/\[([^\]]+)\]\(([^)]+)\)/g, (_, label, url) => `<a href="${ctx.link(url)}">${label}</a>`);
  return s.replace(/\u0000(\d+)\u0000/g, (_, i) => kept[i]);
}

const row = (line) => line.trim().slice(1, -1).split(/(?<!\\)\|/).map((c) => c.trim().replaceAll('\\|', '|'));

/** Body HTML, the headings, and the skeleton that both languages must share. */
function render(markdown, ctx) {
  const lines = markdown.split('\n');
  const html = [];
  const headings = [];
  const skeleton = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    const fence = line.match(/^(`{3,})(\w*)$/);
    const heading = line.match(/^(#{2,3}) (.+)$/);
    const picture = line.match(/^!\[(.+)\]\(\.\.\/\.\.\/\.\.\/site\/assets\/docs\/([\w-]+)-dark\.webp\)$/);
    if (!line.trim()) {
      i++;
    } else if (fence) {
      const code = [];
      while (++i < lines.length && lines[i] !== fence[1]) code.push(lines[i]);
      i++;
      skeleton.push(`code ${fence[2]}`);
      const copy = fence[2] === 'json' ? '' : `<button class="copy" type="button" data-done="${ctx.t.copied}">${ctx.t.copy}</button>`;
      html.push(`<div class="doc-code"><pre class="code" data-lang="${fence[2]}" tabindex="0"><code>${escape(code.join('\n'))}</code></pre>${copy}</div>`);
    } else if (heading) {
      const level = heading[1].length;
      const id = ctx.ids ? ctx.ids[headings.length] : slugOf(heading[2]);
      const label = inline(heading[2], ctx);
      headings.push({ level, id, label });
      skeleton.push(`h${level}`);
      html.push(`<h${level} id="${id}">${label}</h${level}>`);
      i++;
    } else if (picture) {
      const [, alt, name] = picture;
      const [w, h] = PICTURE_SIZE;
      skeleton.push(`picture ${name}`);
      const img = (side) => {
        const url = `/assets/docs/${name}-${side}.webp`;
        if (!fs.existsSync(file(`site${url}`))) failures.push(`${ctx.name}: ${url} does not exist`);
        return `<img class="themed-${side}" src="${url}" srcset="${url} 2x" alt="${escape(alt)}" loading="lazy" decoding="async" width="${w}" height="${h}">`;
      };
      html.push(`<figure class="shot"><button class="shot-trigger" type="button" aria-label="${ctx.t.zoom}">${img('light')}${img('dark')}</button></figure>`);
      i++;
    } else if (line.startsWith('|')) {
      const rows = [];
      while (lines[i]?.startsWith('|')) rows.push(row(lines[i++]));
      const [head, , ...body] = rows;
      skeleton.push(`table ${head.length}x${body.length}`);
      for (const r of rows) if (r.length !== head.length) failures.push(`${ctx.name}: a table row has ${r.length} cells, not ${head.length}: ${r.join(' | ')}`);
      const cells = (tag, r) => r.map((c) => `<${tag}${tag === 'th' ? ' scope="col"' : ''}>${inline(c, ctx)}</${tag}>`).join('');
      html.push(`<div class="table-scroll" tabindex="0"><table><thead><tr>${cells('th', head)}</tr></thead><tbody>${body.map((r) => `<tr>${cells('td', r)}</tr>`).join('\n')}</tbody></table></div>`);
    } else if (line.startsWith('- ')) {
      const items = [];
      while (lines[i]?.startsWith('- ')) items.push(`<li>${inline(lines[i++].slice(2), ctx)}</li>`);
      skeleton.push(`list ${items.length}`);
      html.push(`<ul>${items.join('\n')}</ul>`);
    } else {
      const words = [];
      while (lines[i]?.trim() && !/^(#{2,3} |\||- |`{3}|!\[)/.test(lines[i])) words.push(lines[i++]);
      if (!words.length) words.push(lines[i++]);
      skeleton.push('p');
      html.push(`<p>${inline(words.join(' '), ctx)}</p>`);
    }
  }
  // Keycaps and code are the same in both languages, in document order per
  // page as a set: a translation may change the order inside a sentence.
  const fixed = [...markdown.matchAll(/<kbd>.+?<\/kbd>/g)].map((m) => m[0]).sort();
  return { html: html.join('\n'), headings, skeleton, fixed };
}

function load(lang) {
  const { dir } = LANGS[lang];
  return Object.fromEntries(ORDER.map((slug) => {
    const path = `docs/user/${dir}/${slug}.md`;
    const [, front, body] = read(path).match(/^---\n([\s\S]*?)\n---\n([\s\S]*)$/);
    const field = (name) => front.match(new RegExp(`^${name}: (.+)$`, 'm'))[1];
    return [slug, { slug, path, title: field('title'), description: field('description'), body }];
  }));
}

const boot = read('site/index.html').match(/<script>([\s\S]*?)<\/script>/)[0];
const svg = read('site/index.html').match(/id="theme-toggle"[\s\S]*?(<svg[\s\S]*?<\/svg>)/)[1];
const analytics = read('site/index.html').match(/<script defer src="https:\/\/static\.cloudflareinsights[^\n]*/)[0];
// The name of a file in the address changes when the file does, so that a
// cached copy is never used with a newer page.
const stamped = (url) => `${url}?v=${crypto.createHash('sha256').update(read(`site${url}`)).digest('hex').slice(0, 8)}`;

function shell(lang, page) {
  const L = LANGS[lang];
  const { t } = L;
  const O = LANGS[lang === 'en' ? 'zh' : 'en'];
  const at = (X) => `https://rmdv.mclee.dev${X.base}${page.slug ? `${page.slug}/` : ''}`;
  const title = page.slug ? `${page.title} · ${t.title}` : t.title;
  const nav = GROUPS.map((g) => `<p>${g[lang]}</p>
<ul>${g.pages.map((s) => `<li><a href="${L.base}${s}/"${s === page.slug ? ' aria-current="page"' : ''}>${page.all[s].title}</a></li>`).join('\n')}</ul>`).join('\n');
  const n = ORDER.indexOf(page.slug);
  const step = (slug, cls, label) => (slug ? `<a class="${cls}" href="${L.base}${slug}/"><span>${label}</span>${page.all[slug].title}</a>` : '<span></span>');
  const toc = page.headings?.filter((h) => h.level === 2) ?? [];
  return `<!doctype html>
<!-- Built by site/build-docs.mjs from ${page.path ?? 'the page list'}. Do not edit this file. -->
<html lang="${L.lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escape(title)}</title>
<meta name="description" content="${escape(page.description)}">
<link rel="canonical" href="${at(L)}">
<link rel="alternate" hreflang="en" href="${at(LANGS.en)}">
<link rel="alternate" hreflang="zh-Hant" href="${at(LANGS.zh)}">
<link rel="alternate" hreflang="x-default" href="${at(LANGS.en)}">
<meta name="theme-color" content="#fafafa" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#282c34" media="(prefers-color-scheme: dark)">
<meta name="color-scheme" content="light dark">
<meta property="og:title" content="${escape(title)}">
<meta property="og:description" content="${escape(page.description)}">
<meta property="og:url" content="${at(L)}">
<meta property="og:type" content="article">
<meta property="og:site_name" content="rmdv">
<meta property="og:locale" content="${L.locale}">
<meta property="og:image" content="https://rmdv.mclee.dev/assets/og-cover.png">
<meta name="twitter:card" content="summary_large_image">
<link rel="icon" href="/assets/favicon-32.png" sizes="32x32" type="image/png">
<link rel="icon" href="/assets/icon-64.png" sizes="64x64" type="image/png">
<link rel="apple-touch-icon" href="/assets/icon-180.png">
<link rel="stylesheet" href="/style.css">
<link rel="stylesheet" href="${stamped('/docs.css')}">
${boot}
</head>
<body class="docs">
<a class="skip" href="#top">${t.skip}</a>

<header class="top">
  <div class="top-inner">
    <a class="brand" href="${L.home}">
      <img src="/assets/icon-64.png" alt="" width="22" height="22">
      <span>rmdv</span>
    </a>
    <nav class="top-nav" aria-label="${t.site}">
      <button class="palette-hint" id="palette-hint" type="button"><span>${t.find}</span><kbd data-key="p">p</kbd></button>
      <a href="${L.base}" class="keep active">${t.docs}</a>
      <a href="${L.home}#install" class="keep">${t.install}</a>
      <a href="${L.home}changelog/">${t.news}</a>
      <a href="https://github.com/minchenlee/rmdv">GitHub</a>
      <a href="${O.base}${page.slug ? `${page.slug}/` : ''}" class="keep lang" lang="${O.lang}" hreflang="${O.lang}">${t.other}</a>
      <button class="theme-toggle" id="theme-toggle" type="button" aria-label="${t.theme}">
        ${svg}
      </button>
    </nav>
  </div>
</header>

<div class="docs-grid">
<details class="docs-menu">
<summary>${t.menu}</summary>
<nav aria-label="${t.menu}">${nav}</nav>
</details>
<nav class="docs-nav" aria-label="${t.docs}">
${nav}
</nav>
<main id="top">
<article>
<h1>${escape(page.slug ? page.title : t.title)}</h1>
<p class="docs-lead">${escape(page.description)}</p>
${page.html}
</article>
${page.slug ? `<nav class="docs-steps" aria-label="${t.prev} / ${t.next}">${step(ORDER[n - 1], 'prev', t.prev)}${step(ORDER[n + 1], 'next', t.next)}</nav>
<p class="fine"><a href="https://github.com/minchenlee/rmdv/edit/main/${page.path}">${t.edit}</a></p>` : ''}
</main>
${toc.length > 1 ? `<nav class="docs-toc" aria-label="${t.onPage}">
<p>${t.onPage}</p>
<ul>${toc.map((h) => `<li><a href="#${h.id}">${h.label}</a></li>`).join('\n')}</ul>
</nav>` : ''}
</div>

<div class="overlay" id="palette" hidden>
  <div class="panel" role="dialog" aria-modal="true" aria-label="${t.palette}">
    <input id="palette-input" type="text" placeholder="${t.palettePlaceholder}" aria-label="${t.command}" autocomplete="off" spellcheck="false"
           role="combobox" aria-expanded="true" aria-controls="palette-list" aria-autocomplete="list">
    <ul id="palette-list" role="listbox" aria-label="${t.commands}"></ul>
  </div>
</div>

<div class="overlay" id="cheat" hidden>
  <div class="panel cheat-panel" role="dialog" aria-modal="true" aria-label="${t.cheat}" tabindex="-1">
    <h2>${t.cheat}</h2>
    <div class="cheat-rows">
      <div class="keyrow"><span class="cap"><kbd data-key="j">j</kbd><kbd data-key="k">k</kbd></span><span>${t.scroll}</span></div>
      <div class="keyrow"><span class="cap"><kbd data-key="g">g</kbd><kbd data-key="G">G</kbd></span><span>${t.ends}</span></div>
      <div class="keyrow"><span class="cap"><kbd data-key="t">t</kbd></span><span>${t.light}</span></div>
      <div class="keyrow"><span class="cap"><kbd data-key="p">p</kbd></span><span>${t.palette}</span></div>
      <div class="keyrow"><span class="cap"><kbd data-mod>⌘</kbd><kbd data-key="/">/</kbd></span><span>${t.list}</span></div>
      <div class="keyrow"><span class="cap"><kbd>Esc</kbd></span><span>${t.close}</span></div>
    </div>
  </div>
</div>

<div id="sr-status" class="sr-only" aria-live="polite"></div>

<div class="lightbox" id="lightbox" role="dialog" aria-modal="true" aria-label="${t.picture}" hidden>
  <button type="button" class="lightbox-close" id="lightbox-close" aria-label="${t.closePicture}">×</button>
  <div class="lightbox-stage" id="lightbox-stage"><img id="lightbox-img" alt=""></div>
  <p class="lightbox-hint">${t.zoomHint}</p>
</div>

<script src="${stamped('/app.js')}" defer></script>
<!-- Cloudflare Web Analytics: cookieless page-view counts. CSP already allows these hosts (site/_headers). -->
${analytics}
</body>
</html>
`;
}

const pages = { en: load('en'), zh: load('zh') };
const built = {};
const anchors = {};
for (const lang of ['en', 'zh']) {
  const L = LANGS[lang];
  for (const slug of ORDER) {
    const page = pages[lang][slug];
    const ctx = {
      t: L.t,
      name: page.path,
      // Both languages use the ids of the English headings, so that a link to
      // a heading works in both.
      ids: lang === 'zh' ? pages.en[slug].headings.map((h) => h.id) : null,
      link(url) {
        if (/^https:/.test(url)) return url;
        const [, target, hash = ''] = url.match(/^([\w-]*)(?:\.md)?(#.*)?$/) ?? [];
        if (target && !ORDER.includes(target)) failures.push(`${page.path}: there is no page ${url}`);
        page.links.push([target || slug, hash.slice(1)]);
        return `${target ? `${L.base}${target}/` : ''}${hash}`;
      },
    };
    page.links = [];
    page.all = pages[lang];
    Object.assign(page, render(page.body, ctx));
    if (lang === 'en') anchors[slug] = page.headings.map((h) => h.id);
    if (new Set(anchors[slug]).size !== anchors[slug].length) failures.push(`${page.path}: two headings have the same id`);
  }
  const index = {
    slug: '',
    title: L.t.title,
    description: L.t.intro,
    all: pages[lang],
    html: GROUPS.map((g) => `<h2>${g[lang]}</h2>
<ul class="docs-index">${g.pages.map((s) => `<li><a href="${L.base}${s}/">${pages[lang][s].title}</a><span>${escape(pages[lang][s].description)}</span></li>`).join('\n')}</ul>`).join('\n'),
  };
  built[`${L.out}index.html`] = shell(lang, index);
  for (const slug of ORDER) built[`${L.out}${slug}/index.html`] = shell(lang, pages[lang][slug]);
}

for (const slug of ORDER) {
  const [en, zh] = [pages.en[slug], pages.zh[slug]];
  for (const part of ['skeleton', 'fixed']) {
    const i = Math.max(en[part].length, zh[part].length);
    for (let k = 0; k < i; k++) {
      if (en[part][k] !== zh[part][k]) {
        failures.push(`${slug}: the languages differ at part ${k + 1}: "${en[part][k] ?? '(end)'}" against "${zh[part][k] ?? '(end)'}"`);
        break;
      }
    }
  }
  for (const page of [en, zh]) {
    for (const [target, hash] of page.links) {
      if (hash && !anchors[target]?.includes(hash)) failures.push(`${page.path}: there is no heading #${hash} in ${target}`);
    }
  }
}

// Every key in the app's own shortcut sheet is on the shortcuts page.
const sheet = read('src/app/view/overlays.rs').match(/const TAB_SHORTCUT_HINTS[\s\S]*?fn split_command_label/)[0];
const listed = pages.en.shortcuts.body.replace(/<\/?kbd>/g, ' ');
const has = new Set(listed.split(/[\s|]+/));
for (const [, keys] of sheet.matchAll(/(?:sheet_row|sheet_action)\(\s*"((?:[^"\\]|\\.)+)"|^ {4}\("((?:[^"\\]|\\.)+)", /gm).map((m) => [0, m[1] ?? m[2]])) {
  for (const key of keys.replaceAll('\\\\', '\\').split(/ \/ | /)) {
    const same = key === '−' ? '-' : key;
    if (!has.has(same)) failures.push(`docs/user/en/shortcuts.md: the app's shortcut ${key} is missing`);
  }
}

if (process.argv.includes('--check')) {
  const sitemap = read('site/sitemap.xml');
  for (const [path, html] of Object.entries(built)) {
    const url = html.match(/rel="canonical" href="([^"]+)"/)[1];
    if (!sitemap.includes(`<loc>${url}</loc>`)) failures.push(`site/sitemap.xml: ${url} is missing`);
    if (!fs.existsSync(file(path)) || read(path) !== html) failures.push(`${path} is out of date: run node site/build-docs.mjs`);
  }
} else {
  for (const [path, html] of Object.entries(built)) {
    fs.mkdirSync(new URL('.', file(path)), { recursive: true });
    fs.writeFileSync(file(path), html);
  }
}

if (failures.length) {
  console.error(`Docs: FAIL\n- ${failures.join('\n- ')}`);
  process.exitCode = 1;
} else {
  console.log(`Docs: PASS (${Object.keys(built).length} pages, ${ORDER.length} topics in both languages)`);
}
