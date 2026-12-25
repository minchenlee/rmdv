// @ts-nocheck
// The rmdv window, redrawn in the app's own px (1280 x 800), so that every part can move and take any theme.
import { lerp, clamp, css, mix, T, W, rr, diagram, formula, SRC, CODE, codeLine, para, RETRY } from './ui';

export const WW = 1280, WH = 800, SIDE = 285, HEAD = 32.5, COL = 367, CW = 832;
export const IC = { right: '\ue06f', down: '\ue06d', left: '\ue06e', folder: '\ue0d7', open: '\ue247', file: '\ue0cc', x: '\ue1b2', search: '\ue151', check: '\ue06c', gear: '\ue154', panel: '\ue21c', side: '\ue432', up: '\ue33d', save: '\ue14d', book: '\ue05f', pen: '\ue4f0', fork: '\ue28d', keys: '\ue284', plus: '\ue13d', minus: '\ue11c', scan: '\ue257' };
export function icon(c, g, x, y, size, col, a = 1) { c.font = `${size}px Icons`; c.textAlign = 'center'; c.textBaseline = 'middle'; c.fillStyle = css(col, a); c.fillText(g, x, y); c.textBaseline = 'alphabetic'; }
export const isDark = p => p.bg[0] * .21 + p.bg[1] * .72 + p.bg[2] * .07 < 110;
export const tint = (p, a) => isDark(p) ? [255, 255, 255, a] : [0, 0, 0, a];
const picked = p => p.tree_selected_bg ?? [...p.accent.slice(0, 3), .16];

// ── the frame ─────────────────────────────────────────────────────────────────
// s: tabs [{ t, q: how far it is in, on: 0..1 }], design 0..1 (folder open), sel [y, alpha] (row in the tree), side 0..1, view, title, crumbs
export function chrome(c, p, s, content) {
  const side = s.side ?? 1, left = SIDE * side;
  c.fillStyle = css(p.sidebar); c.fillRect(0, 0, WW, WH);
  c.save(); c.beginPath(); c.roundRect(left, 0, WW - left + 20, WH + 20, 16 * side); c.fillStyle = css(p.bg); c.fill(); c.clip();
  c.save(); c.beginPath(); c.rect(left, HEAD, WW - left, WH - HEAD); c.clip(); content(); c.restore();
  // toolbar
  c.fillStyle = css(p.bg); c.fillRect(left, 0, WW - left, HEAD); c.fillStyle = css(p.rule); c.fillRect(left, HEAD - .5, WW - left, 1);
  const bx = lerp(25, 310, side); icon(c, IC.left, bx, 15.5, 15, p.muted); icon(c, IC.right, bx + 31.5, 15.5, 15, p.subtle);
  const mid = 640, cr = s.crumbs ?? 0;
  if (cr < .5) T(c, s.title, mid, 15.5, { size: 12.6, col: p.muted, al: 'center', a: 1 - 2 * cr });
  if (cr > .5) { const a = 2 * cr - 1; T(c, 'tidepool', 575, 15.5, { size: 12.6, col: p.fg, a }); icon(c, IC.right, 634, 15.5, 12, p.muted, a); T(c, s.title, 646, 15.5, { size: 12.6, col: p.muted, a }); }
  rr(c, 1028, 3, 106, 26, 8, css(tint(p, .045))); rr(c, 1030 + 35 * (s.view ?? 0), 5, 32, 22, 6, css(tint(p, .13)));
  [IC.book, IC.pen, IC.fork].forEach((g, i) => icon(c, g, 1046 + 35 * i, 15.8, 14, mix(p.muted, p.fg, clamp(1 - Math.abs((s.view ?? 0) - i)))));
  [[IC.save, 1159], [IC.search, 1191], ['\ue181', 1223], [IC.gear, 1255]].forEach(([g, x]) => icon(c, g, x, 15.8, 14, g === IC.save ? p.subtle : p.muted));
  c.restore();
  if (side <= 0) return;
  // sidebar
  c.save(); c.translate(left - SIDE, 0); c.beginPath(); c.rect(0, 0, SIDE, WH); c.clip();
  T(c, 'tidepool', 16, 16, { f: 'semi', size: 12.8, col: p.fg }); rr(c, 134, 1.5, 106, 30, 8, css(tint(p, .045))); rr(c, 136, 3, 43, 27, 6, css(tint(p, .14)));
  T(c, 'Files', 157.5, 16, { f: 'med', size: 12.4, col: p.fg, al: 'center' }); T(c, 'Outline', 209, 16, { size: 12.4, col: p.muted, al: 'center' }); icon(c, IC.panel, 257, 16, 14, p.muted);
  let y = 56.3; for (const tab of s.tabs) { if (tab.q <= 0) continue; const yy = y - 12 * (1 - tab.q);
    if (tab.on > 0) rr(c, 8, yy - 14, 264, 28, 6, css(picked(p), tab.on * tab.q)); icon(c, IC.file, 22, yy, 12.5, p.muted, tab.q); T(c, tab.t, 36, yy, { size: 13, col: mix(p.muted, p.fg, tab.on), a: tab.q }); icon(c, IC.x, 260, yy - .5, 11, p.muted, tab.q); y += 29 * tab.q; }
  c.fillStyle = css(p.rule); c.fillRect(16, y - 6.3, 248, 1); y += 16.7;
  const rows = tree(s.design ?? 0), top = y;
  if (s.sel && s.sel[1] > 0) rr(c, 8, top + s.sel[0] - 13, 264, 26, 6, css(picked(p), s.sel[1]));
  for (const r of rows) { const yy = top + r.y; if (r.a <= 0) continue; const x = 54 + 14 * r.lv;
    if (r.dir) { c.save(); c.translate(22, yy); c.rotate(r.turn * Math.PI / 2); icon(c, IC.right, 0, 0, 11.5, p.muted, r.a); c.restore(); icon(c, r.turn > .5 ? IC.open : IC.folder, 40, yy, 13, p.muted, r.a); }
    else icon(c, IC.file, x - 14, yy, 12.5, p.muted, r.a);
    T(c, r.t, x, yy, { f: r.dir ? 'med' : 'ui', size: 13, col: p.fg, a: r.a }); }
  c.restore();
}
export const KIDS = ['api.md', 'ingest.md', 'storage.md', 'tide-model.md'];
function tree(d) { // rows with their offsets while the design folder opens
  const R = 26, out = [{ t: 'data', dir: 1, turn: 0, y: 0, a: 1, lv: 0 }, { t: 'design', dir: 1, turn: d, y: R, a: 1, lv: 0 }];
  KIDS.forEach((t, i) => out.push({ t, y: R + (i + 1) * R * d, a: clamp(d * 2.4 - .8 - i * .15), lv: 1 }));
  ['notes', 'reading'].forEach((t, i) => out.push({ t, dir: 1, turn: 0, y: R * 2 + i * R + 4 * R * d, a: 1, lv: 0 })); out.push({ t: 'README.md', y: R * 4 + 4 * R * d, a: 1, lv: 0 }); return out;
}
export const treeY = (name, d) => { const r = tree(d).find(v => v.t === name); return r.y; };
export function footer(c, p, words, a = 1) {
  if (a <= 0) return; const s = `${words} words · 1 min read`, w = W(c, s, 'ui', 11.8) + 23; rr(c, 1265 - w, 766.5, w, 23, 11.5, css(p.bg, a), css(p.rule, a)); T(c, s, 1265 - w + 11.5, 778, { size: 11.8, col: p.muted, a }); icon(c, IC.keys, 1253, 741.5, 14, p.muted, a);
}

// ── the notes ─────────────────────────────────────────────────────────────────
export function table(c, p, x, y, cols, head, rows, { rh = 43.7, hh = 43, w = CW, link = -1 } = {}) {
  const h = hh + rows.length * rh; c.save(); c.beginPath(); c.roundRect(x, y, w, h, 10); c.clip(); c.fillStyle = css(p.surface); c.fillRect(x, y, w, h); c.fillStyle = css(p.surface_alt); c.fillRect(x, y, w, hh);
  head.forEach((t, i) => T(c, t, x + cols[i], y + hh / 2, { f: 'semi', size: 16, col: p.fg }));
  rows.forEach((r, j) => { const yy = y + hh + rh * j; c.fillStyle = css(p.rule); c.fillRect(x, yy, w, 1); r.forEach((t, i) => { const l = i === link, tw = T(c, t, x + cols[i], yy + rh / 2, { size: 16, col: l ? p.accent : p.fg }); if (l) { c.fillStyle = css(p.accent); c.fillRect(x + cols[i], yy + rh / 2 + 8, tw, 1); } }); });
  c.restore(); rr(c, x + .5, y + .5, w - 1, h - 1, 10, null, css(p.code_border));
}
const PRIN = [['Late data is normal.', 'A buoy can be offline for a day and still count.'], ['Every number has a source.', 'Forecasts link to the readings behind them.'], ['Small enough to run at a harbour office.', 'One binary, one disk.']];
export const WEEK = [['Retry readings that arrive out of order', 1], ['Publish the error budget for each station', 1], ['Compare the model with the 2025 storm season', 0]];
export function readme(c, p, { week = 1, hit = 0 } = {}) {
  T(c, 'Tidepool', COL, 76, { f: 'semi', size: 30, col: p.fg });
  T(c, 'Tidepool collects water-level readings from small coastal sensors and turns them into tide forecasts that', COL, 115.3, { size: 16, col: p.fg }); T(c, 'anyone can read.', COL, 139.3, { size: 16, col: p.fg });
  c.fillStyle = css(p.accent); c.beginPath(); c.roundRect(COL, 163, 3, 28, 1.5); c.fill(); T(c, 'This folder is plain Markdown. There is no import step and no database.', 384, 177.3, { size: 16, col: p.fg });
  T(c, 'Where to start', COL, 245, { f: 'semi', size: 24, col: p.fg });
  table(c, p, COL, 273, [15, 246.5, 631], ['Page', 'What it covers', 'Status'], [['Ingest pipeline', 'How a reading becomes a forecast', 'Reviewed'], ['Tide model', 'The harmonic model and its error', 'Draft'], ['Storage layout', 'Tables, retention, backups', 'Reviewed'], ['Release plan', 'What ships, and when', 'In progress']], { link: 0 });
  T(c, 'Principles', COL, 545, { f: 'semi', size: 24, col: p.fg });
  PRIN.forEach(([b, s], i) => { const y = 580.4 + i * 29; c.fillStyle = css(p.muted); c.beginPath(); c.arc(371, y + 1, 2.6, 0, 7); c.fill(); const w = T(c, b, 392, y, { f: 'bold', size: 16, col: p.fg }); T(c, s, 392 + w + 5, y, { size: 16, col: p.fg }); });
  T(c, 'This week', COL, 701, { f: 'semi', size: 24, col: p.fg });
  WEEK.forEach(([s, on], i) => { const y = 736 + i * 29; box(c, p, COL, y - 7, on); if (i || week > 0) { if (!i && hit > 0) rr(c, 390, y - 11, 42, 22, 3, css(p.match_current_bg ?? p.accent, hit)); T(c, s, 392, y, { size: 16, col: p.fg, a: i ? 1 : week }); } });
}
function box(c, p, x, y, on) { rr(c, x + .5, y, 13.5, 13.5, 3.5, on ? css(p.accent) : null, css(on ? p.accent : p.muted), 1.2); if (on) { c.strokeStyle = css(p.accent_fg); c.lineWidth = 1.5; c.lineCap = c.lineJoin = 'round'; c.beginPath(); c.moveTo(x + 4, y + 7); c.lineTo(x + 6.4, y + 9.4); c.lineTo(x + 10.6, y + 4.6); c.stroke(); c.lineCap = 'butt'; c.lineJoin = 'miter'; } }

// a row of math: [text, kind] with kind '' | 'sup' | 'sub'; big sums carry their limits
function row(c, p, cx, y, s, parts) {
  const z = k => k === 'sup' || k === 'sub' ? s * .7 : k === 'sum' ? s * 1.45 : s, wd = ([t, k]) => typeof t === 'number' ? t * s : W(c, t, 'math', z(k)); let x = cx - parts.reduce((a, q) => a + wd(q), 0) / 2; const base = y + s * .25;
  const put = (t, X, Yy, zz) => { c.font = `${zz}px LM`; c.textAlign = 'left'; c.fillStyle = css(p.fg); c.fillText(t, X, Yy); };
  for (const q of parts) { const [t, k, lo, hi] = q, w = wd(q); if (typeof t !== 'number') { put(t, x, base + (k === 'sup' ? -s * .38 : k === 'sub' ? s * .16 : k === 'sum' ? s * .18 : 0), z(k)); if (lo) { put(lo, x + (w - W(c, lo, 'math', s * .7)) / 2, base + s * 1.42, s * .7); put(hi, x + (w - W(c, hi, 'math', s * .7)) / 2, base - s * 1.28, s * .7); } if (k === 'hat') put('ˆ', x + w * .22, base - s * .12, s); } x += w; }
}
const TIDE1 = [['ℎ(𝑡)'], [.28], ['='], [.28], ['𝑍'], ['0', 'sub'], [.22], ['+'], [.22], ['∑', 'sum', '𝑖=1', '𝑁'], [.17], ['𝐴'], ['𝑖', 'sub'], [.17], ['cos'], [.1], ['(𝜔'], ['𝑖', 'sub'], ['𝑡'], [.22], ['+'], [.22], ['𝜑'], ['𝑖', 'sub'], [')']];
const TIDE2 = [['𝛽', 'hat'], [.28], ['='], [.28], ['(𝑋'], ['⊤', 'sup'], ['𝑋)'], ['−1', 'sup'], [.1], ['𝑋'], ['⊤', 'sup'], ['𝑦']];
export function tide(c, p) {
  T(c, 'Tide model', COL, 76, { f: 'semi', size: 30, col: p.fg }); T(c, 'The water level is a sum of cosines, one for each pull of the moon and the sun.', COL, 115.3, { size: 16, col: p.fg }); row(c, p, COL + CW / 2, 166, 17.3, TIDE1);
  T(c, 'Fitting is a least-squares problem over a year of readings:', COL, 219, { size: 16, col: p.fg }); row(c, p, COL + CW / 2, 262, 17.3, TIDE2); T(c, 'Constituents', COL, 330, { f: 'semi', size: 24, col: p.fg });
  table(c, p, COL, 358, [15, 246.5, 440], ['Name', 'Period (h)', 'Cause'], [['M2', '12.42', 'Moon, twice a day'], ['S2', '12.00', 'Sun, twice a day'], ['N2', '12.66', 'The moon\u2019s elliptical orbit'], ['K1', '23.93', 'Moon and sun, once a day']]);
  T(c, 'Error budget', COL, 630, { f: 'semi', size: 24, col: p.fg }); T(c, 'The forecast stays within 8 cm at 95% of stations. Storm surge is not part of this model.', COL, 666, { size: 16, col: p.fg }); T(c, 'Fitting', COL, 730, { f: 'semi', size: 24, col: p.fg });
}
// the notes again, as the map's preview shows them: 344 wide
export function preview(c, p, which, x, y) {
  const t = (s, yy, o = {}) => T(c, s, x, y + yy, { size: 16, col: p.fg, ...o }), P = (s, yy) => para(c, p, typeof s === 'string' ? [[s]] : s, x, y + yy, 344, 16, 24), H1 = { f: 'semi', size: 30 }, H2 = { f: 'semi', size: 24 };
  if (which === 'ingest.md') { t('Ingest pipeline', 26, H1); P(SRC[2], 64); diagram(c, p, x, y + 137, 344); t('Retry policy', 264, H2); P(RETRY, 301); formula(c, p, x + 172, y + 385); P(SRC[23], 442); t('Range check', 528, H2); rr(c, x, y + 556, 344, 141, 8, css(p.code_bg), css(p.code_border)); c.save(); c.beginPath(); c.rect(x, y + 556, 340, 141); c.clip(); CODE.forEach((_, i) => codeLine(c, p, i, x + 15, y + 578 + i * 19.6)); c.restore(); }
  if (which === 'storage.md') { t('Storage layout', 26, H1); P('Readings are append-only. Forecasts can always be rebuilt from them.', 64); rr(c, x, y + 113, 344, 132, 8, css(p.code_bg), css(p.code_border));
    const N = { a: ['station', 52, 70], b: ['reading', 158, 40], c: ['daily_summary', 278, 32], d: ['forecast', 278, 98] }; c.strokeStyle = css(p.muted, .8); c.lineWidth = 1; for (const [u, v] of ['ab', 'bc', 'bd', 'ad']) { const [, x0, y0] = N[u], [, x1, y1] = N[v], w1 = v === 'c' ? 52 : 38; c.beginPath(); c.moveTo(x + x0 + 34, y + 113 + y0); c.lineTo(x + x1 - w1, y + 113 + y1); c.stroke(); }
    for (const k in N) { const [s, nx, ny] = N[k]; c.beginPath(); c.ellipse(x + nx, y + 113 + ny, k === 'c' ? 52 : 38, 15, 0, 0, 7); c.fillStyle = css(p.surface); c.fill(); c.stroke(); T(c, s, x + nx, y + 113 + ny, { f: 'mono', size: 10.5, col: p.fg, al: 'center' }); }
    t('Retention', 300, H2); P('Raw readings are kept for two years. Daily summaries are kept forever.', 337); t('Backups', 420, H2); P('One snapshot every night, copied to a second machine. A restore is tested every month.', 457); }
  if (which === 'tide-model.md') { t('Tide model', 26, H1); P('The water level is a sum of cosines, one for each pull of the moon and the sun.', 64); row(c, p, x + 172, y + 141, 17.3, TIDE1); P('Fitting is a least-squares problem over a year of readings:', 198); row(c, p, x + 172, y + 263, 17.3, TIDE2); t('Constituents', 325, H2); table(c, p, x, y + 352, [15, 85, 185], ['Name', 'Period', 'Cause'], [['M2', '12.42', 'Moon'], ['S2', '12.00', 'Sun'], ['N2', '12.66', 'Moon'], ['K1', '23.93', 'Both']], { w: 344 }); }
}

// ── folder search ─────────────────────────────────────────────────────────────
const RES = [['ingest.md', 'design', 99.5, 2, 'Ingest pipeline', [[14, '```'], [16, '## Retry policy'], [18, 'Gateways retry with exponential backoff and jitter. After $n$ attempts, the expected wait is']]],
  ['standup.md', 'notes', 213.6, 0, 'Stand-up', [[1, '# Stand-up'], [3, '- Gateway retry is live at both harbours.'], [4, '- The storm season comparison starts on Monday.'], [5, '- Quarantine had 14 readings, all from one buoy with a loose cable.']]],
  ['operator-guide.md', 'notes', 346, 0, 'Operator guide › When a gateway goes quiet', [[7, '## When a gateway goes quiet'], [9, 'Buoys hold 72 hours of data. A retry fills the gap when the gateway returns.']]],
  ['api.md', 'design', 441, 0, 'Forecast API › Limits', [[11, '## Limits'], [13, 'Sixty requests a minute for each key. A gateway retry does not count.']]],
  ['README.md', '', 536.5, 0, 'Tidepool › This week', [[22, '## This week'], [24, '- [x] Retry readings that arrive out of order'], [25, '- [x] Publish the error budget for each station'], [26, '- [ ] Compare the model with the 2025 storm season']]]];
export const RESBOX = RES.map(r => [r[2] + 15, 29 + r[5].length * 18.5]);
// typed: letters of "retry" so far; come(i): how far result i is in; sel: 0..4 (may be between two); gone: the matched line of README.md has left
export function search(c, p, { typed, caret, come, sel, selA, count, gone = 0 }) {
  T(c, 'retry'.slice(0, typed), 311, 55, { size: 16, col: p.fg }); const cx = 311 + W(c, 'retry'.slice(0, typed), 'ui', 16); if (caret) { c.fillStyle = css(p.fg); c.fillRect(cx + 1, 46, 1.2, 18); }
  if (typed < 1) T(c, 'Search in tidepool', 315, 55, { size: 16, col: p.subtle });
  T(c, '6 matches in 5 files', 1072, 55, { size: 12.6, col: p.subtle, a: count }); icon(c, IC.x, 1045, 55, 13, p.muted, clamp(typed)); icon(c, IC.search, 1209, 55, 14, p.muted); icon(c, IC.x, 1251, 55, 14, p.muted); c.fillStyle = css(p.rule); c.fillRect(SIDE, 78, WW - SIDE, 1);
  const i0 = Math.floor(sel), f = sel - i0, A = RESBOX[i0], B = RESBOX[Math.min(4, i0 + 1)]; if (selA > 0) rr(c, 295, lerp(A[0], B[0], f), 975, lerp(A[1], B[1], f), 6, css(tint(p, .1), selA));
  RES.forEach(([name, dir, y, n, crumb, lines], i) => { const q = come(i); if (q <= 0) return; c.save(); c.globalAlpha *= clamp(q * 1.5); c.translate(0, (1 - q) * 22);
    icon(c, IC.down, 309, y, 12, p.accent); let x = 324 + T(c, name, 324, y, { size: 13.4, col: p.accent }); if (n) x += 8 + T(c, String(n), x + 8, y, { size: 12.6, col: p.muted }); T(c, dir, x + 8, y, { size: 12.6, col: p.subtle }); T(c, crumb, 352, y + 28.6, { size: 11.9, col: p.muted });
    const on = clamp(1 - Math.abs(sel - i) * 2) * selA;
    lines.forEach(([no, s], j) => { const yy = y + 48.5 + j * 18.5, m = s.search(/retry/i), S = 12.95, a = gone && i === 4 && j === 1 ? 1 - gone : 1; if (a <= 0) return; T(c, String(no), 340 - String(no).length * S * .6, yy, { f: 'mono', size: S, col: p.subtle, a }); if (m >= 0) { c.fillStyle = css(mix(p.match_bg, p.match_current_bg, on), lerp(p.match_bg[3], p.match_current_bg[3], on) * a); c.fillRect(352 + m * S * .6, yy - 9, Math.max(1, typed) * S * .6, 18); } T(c, s, 352, yy, { f: 'mono', size: S, col: m >= 0 && (i || j === 1) ? p.fg : p.muted, a }); if (m >= 0) T(c, s.slice(m, m + 5), 352 + m * S * .6, yy, { f: 'mono', size: S, col: p.fg, a }); });
    c.restore(); });
  T(c, '↑↓ move · Enter open · Tab more from the file · esc exit', 299, 786.5, { size: 11.6, col: p.subtle });
}
