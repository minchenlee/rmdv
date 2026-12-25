// The pages of each language are edited by hand. This check fails when one of them
// is changed without the other, when a local file is missing, or when an inline
// script no longer matches the CSP hash in _headers.
import crypto from 'node:crypto';
import fs from 'node:fs';

const read = (name) => fs.readFileSync(new URL(name, import.meta.url), 'utf8');
// Each page in English and in Traditional Chinese.
const pairs = [
  ['index.html', 'zh-tw/index.html'],
  ['changelog/index.html', 'zh-tw/changelog/index.html'],
];
const pages = [...pairs.flat(), '404.html'].map((name) => [name, read(name)]);
const headers = read('_headers');
const failures = [];

// Everything that must be the same in both languages, in document order.
const skeleton = (html) =>
  [...html.replace(/<head>[\s\S]*?<\/head>/, '').matchAll(
    /<(section|figure|table|tr|dt|video|button|h1|h2|h3)\b|(?:\bid|\ssrc|srcset|data-asset|data-at|data-os|data-app-shortcut)="[^"]*"|https:\/\/github\.com\/[^"<\s]*|\bv\d+\.\d+\.\d+\b|[\d.]+ ms<\/td>| hidden>/g,
  )].map((m) => m[0]);
let shared = 0;
for (const [enName, zhName] of pairs) {
  const [en, zh] = [skeleton(read(enName)), skeleton(read(zhName))];
  shared += en.length;
  const at = en.findIndex((part, i) => part !== zh[i]);
  if (at >= 0 || en.length !== zh.length) {
    const i = at >= 0 ? at : en.length;
    failures.push(`${enName} and ${zhName} differ: "${en[i] ?? '(end)'}" against "${zh[i] ?? '(end)'}"`);
  }
}

for (const [name, html] of pages) {
  const files = [...html.matchAll(/(?:src|srcset|href)="([^"]+)"/g)]
    .flatMap((m) => m[1].split(', ').map((part) => part.split(' ')[0]))
    .filter((url) => /^\/[^/]/.test(url) && !url.endsWith('/') && !url.includes('#'));
  for (const url of new Set(files)) {
    if (!fs.existsSync(new URL(`.${url}`, import.meta.url))) failures.push(`${name}: ${url} does not exist`);
  }
  if (/(?:src|href)="(?:assets|style|app)/.test(html)) {
    failures.push(`${name}: use paths from the root, so that they also work under /zh-tw/`);
  }
  for (const [, script] of html.matchAll(/<script>([\s\S]*?)<\/script>/g)) {
    const hash = crypto.createHash('sha256').update(script).digest('base64');
    if (!headers.includes(`'sha256-${hash}'`)) failures.push(`${name}: _headers has no hash for an inline script (${hash})`);
  }
  if (/\sstyle="/.test(html)) failures.push(`${name}: the CSP blocks style attributes`);
}

if (failures.length) {
  console.error(`Page check: FAIL\n- ${failures.join('\n- ')}`);
  process.exitCode = 1;
} else {
  console.log(`Page check: PASS (${shared} shared parts in both languages)`);
}
