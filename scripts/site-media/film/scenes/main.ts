// @ts-nocheck
// The home page film: open a file, read it, map the folder, search every file, change the theme. No words of its own:
// the five steps under the film say what happens, in the language of the page. The last frame is the first one.
import { PAL, lerp, clamp, css, mix, T, W, rr, tok, SRC, FENCED, ND, ED, shape, edge, formula, CODE, codeLine, para, RETRY, Y, codeBox, MAP, NW, NH } from './ui';
import { WW, WH, SIDE, HEAD, COL, CW, IC, icon, tint, chrome, footer, treeY, readme, tide, preview, search, WEEK, RESBOX } from './window';

// where each step starts, in seconds: these are the data-at values of the steps in site/index.html
export const STEPS = { open: 0, read: 2.5, map: 7.4, search: 12.3, theme: 17.3 };
export const meta = { width: 1920, height: 1200, duration: 24.1, fps: 60, background: '#282c34', loop: true };
export const params = {};
let makeCanvas = (w, h) => new OffscreenCanvas(w, h);
export async function setup(ctx) { makeCanvas = ctx.makeCanvas ?? makeCanvas; }

const P = PAL.ONE_DARK, OR = P.accent;
const io = t => t < .5 ? 4 * t ** 3 : 1 - (2 - 2 * t) ** 3 / 2, out = t => 1 - (1 - t) ** 4, sine = t => (1 - Math.cos(Math.PI * t)) / 2, lin = t => t;
// the curve of everything that travels: it leaves softly and takes its time to settle
const bezier = (x1, y1, x2, y2) => x => { if (x <= 0) return 0; if (x >= 1) return 1; let lo = 0, hi = 1, m = x; for (let i = 0; i < 24; i++) { m = (lo + hi) / 2; 3 * (1 - m) ** 2 * m * x1 + 3 * (1 - m) * m * m * x2 + m ** 3 < x ? lo = m : hi = m; } return 3 * (1 - m) ** 2 * m * y1 + 3 * (1 - m) * m * m * y2 + m ** 3; };
const soft = bezier(.4, 0, .4, 1), glide = bezier(.42, 0, .14, 1), even = bezier(.5, 0, .2, 1);
const at = (t, a, b, e = out) => e(clamp((t - a) / (b - a)));

// ── the camera: [arrives at, takes, centre x, centre y, zoom]. A move that zooms keeps one point of the picture still. ──
const GAP = 64, PX = WW + GAP, PY = WH + GAP, COLS = 7;
const GRID = [ // 41 themes; the film arrives here in Dracula and leaves in One Dark. Light ones never touch.
  ['GITHUB_DARK', 'catppuccin-latte', 'zenburn', 'atelier-forest', 'SOLARIZED_LIGHT', 'TOKYO_NIGHT', 'horizon-dark'],
  ['ONE_LIGHT', 'everforest-dark-hard', 'rose-pine', 'gruvbox-material-light-medium', 'catppuccin-mocha', 'oceanicnext', 'papercolor-light'],
  ['monokai', 'ayu-dark', 'SOLARIZED_DARK', 'DRACULA', 'GRUVBOX_DARK', 'summerfruit-light', 'atelier-sulphurpool'],
  ['material-palenight', 'MAC_LIGHT', 'twilight', 'catppuccin-frappe', 'ONE_DARK', 'NORD', 'woodland'],
  ['spacemacs', 'papercolor-dark', 'GITHUB_LIGHT', 'ayu-mirage', 'rose-pine-moon', 'material-darker', 'rose-pine-dawn'],
  ['tokyo-city-dark', 'gruvbox-material-dark-medium', 'catppuccin-macchiato', 'MAC_DARK', 'synth-midnight-dark', 'tokyo-night-storm']];
const TILES = GRID.flatMap((r, j) => r.map((k, i) => ({ k, i, j, x: (i - 3 + (r.length < COLS ? .5 : 0)) * PX, y: (j - 2) * PY })));
const HOME = TILES.find(v => v.k === 'ONE_DARK'), WZ = 1280 / (7 * PX + 190), WCY = .5 * PY + WH / 2;
const CAM = [[0, 0, 640, 400, 1], [1.5, 1.05, 640, 290, 1.5], [3.2, 1.15, 783, 286, 1.4], [5.7, 1.5, 783, 512, 1.4], [7.5, 1.1, 640, 400, 1],
  [13.6, 1.15, 780, 312.5, 1.28], [16.0, 1.35, 780, 487.5, 1.28], [17.65, 1.15, 640, 400, 1], [21.75, 1.75, 640, WCY, WZ], [23.95, 1.65, HOME.x + 640, HOME.y + 400, 1]];
function camera(t) {
  let [, , x, y, z] = CAM[0];
  for (const [b, d, X, Yy, Z] of CAM.slice(1)) { const e = at(t, b - d, b, Math.abs(Z / z - 1) > 2 || Z < .5 ? even : glide); if (e <= 0) continue;
    const zz = Math.exp(lerp(Math.log(z), Math.log(Z), e)), w = Math.abs(Z / z - 1) > .02 ? (1 / z - 1 / zz) / (1 / z - 1 / Z) : e; x = lerp(x, X, w); y = lerp(y, Yy, w); z = zz; }
  return { x, y, z };
}

// ── opening a file ────────────────────────────────────────────────────────────
const FILES = [['api.md', 'design'], ['ingest.md', 'design'], ['storage.md', 'design'], ['tide-model.md', 'design'], ['operator-guide.md', 'notes'], ['release-plan.md', 'notes'], ['standup.md', 'notes'], ['README.md', '']];
const T0 = .5, KEY = i => 1.0 + i * .095, ENTER = 1.98, OPEN = 2.06, GO = .72;
function palette(c, t) {
  const q = at(t, T0, T0 + .42), go = at(t, OPEN, OPEN + GO, glide); if (q <= 0 || go >= 1) return;
  c.fillStyle = `rgba(0,0,0,${.34 * at(t, T0, T0 + .22, lin) * (1 - at(t, OPEN, OPEN + .3, lin))})`; c.fillRect(0, 0, WW, WH);
  const n = Math.min(6, Math.max(0, Math.floor((t - KEY(0)) / .095) + 1)), word = 'ingest'.slice(0, t < KEY(0) ? 0 : n), a = at(t, T0, T0 + .05, lin) * (1 - at(t, OPEN, OPEN + .1, lin));
  // what no longer matches fades first, then the list closes up and the panel with it
  const cut = [KEY(0), KEY(1)], keep = f => /i.*n.*g/.test(f) ? 3 : /i/.test(f) ? 1 : 0; let y = 234;
  const rows = FILES.map(([f, d]) => { const k = keep(f), g = f === 'ingest.md' ? 0 : at(t, cut[k ? 1 : 0], cut[k ? 1 : 0] + .36, lin), v = { f, d, y, a: clamp(1 - g / .38) }; y += 34 * (1 - glide(clamp((g - .2) / .8))); return v; }), H = y - 17 + 9 - 166;
  if (a > 0) { c.save(); c.globalAlpha *= a; c.translate(640, 166); const s = lerp(.95, 1, q); c.scale(s, s); c.translate(-640, -166 - (1 - q) * 14);
    c.save(); c.shadowColor = 'rgba(0,0,0,.5)'; c.shadowBlur = 70; c.shadowOffsetY = 24; rr(c, 340, 166, 600, H, 14, 'rgb(50,53,61)'); c.restore(); rr(c, 340.5, 166.5, 599, H - 1, 14, null, 'rgba(255,255,255,.13)');
    icon(c, IC.search, 363, 189, 14, P.muted); icon(c, IC.x, 917, 189, 14, P.muted); if (!word) T(c, 'Go to file', 383, 189, { size: 16, col: P.subtle }); const w = T(c, word, 380, 189, { size: 16, col: P.fg });
    if (t > KEY(5) + .2 ? t % .9 < .6 : 1) { c.fillStyle = css(P.fg); c.fillRect(380 + w + 1, 179.5, 1.3, 19); } c.fillStyle = css(P.rule); c.fillRect(340, 212, 600, 1);
    const press = at(t, ENTER, ENTER + .07, lin); const api = rows[0], on = rows[1]; rr(c, 348, lerp(218, on.y - 16, 1 - api.a), 584, 32, 6, css([255, 255, 255, .1 + .1 * press]));
    for (const { f, d, y, a } of rows) if (a > 0) { T(c, f, 382, y, { size: 14.2, col: P.fg, a }); icon(c, IC.file, 366, y, 13, P.muted, a); T(c, d, 382 + W(c, f, 'ui', 14.2) + 9, y, { size: 12.4, col: P.subtle, a }); }
    c.restore(); }
  // the chosen row opens into the page, with the page already in it
  if (go > 0) { const x = lerp(348, SIDE, go), y = lerp(218, HEAD, go), w = lerp(584, WW - SIDE, go), h = lerp(32, WH - HEAD, go), lift = Math.sin(Math.PI * go);
    c.save(); c.shadowColor = `rgba(0,0,0,${.5 * lift})`; c.shadowBlur = 80; c.shadowOffsetY = 26; rr(c, x, y, w, h, 8 * (1 - go), css(mix([72, 75, 83], P.bg, at(go, 0, .3, lin)))); c.restore();
    c.save(); c.beginPath(); c.roundRect(x, y, w, h, 8 * (1 - go)); c.clip(); T(c, 'ingest.md', lerp(382, COL, go), lerp(234, Y.h1, go), { size: 14.2, col: P.fg, a: 1 - at(go, .05, .3, lin) });
    c.globalAlpha *= at(go, .03, .3, lin); c.translate(0, (y - HEAD) * .5); reading(c, t); c.restore(); rr(c, x, y, w, h, 8 * (1 - go), null, `rgba(255,255,255,${.14 * lift})`); }
}

// ── reading: a line of light runs down the note, and what it passes is set ─────
const BAR = [[2.62, 44], [3.02, 128], [3.42, 304], [4.28, 330], [4.72, 414], [5.12, 520], [5.5, 584], [6.12, 742], [6.4, 812]];
const barY = t => { let i = 0; while (i < BAR.length - 2 && t > BAR[i + 1][0]) i++; const [a, u] = BAR[i], [b, v] = BAR[i + 1]; return lerp(u, v, clamp((t - a) / (b - a))); };
const smoothBar = t => { let s = 0; for (let i = -4; i <= 4; i++) s += barY(t + i * .035); return s / 9; }; // no corners in its pace
const when = y => { let lo = 2.4, hi = 6.6; for (let i = 0; i < 16; i++) { const m = (lo + hi) / 2; smoothBar(m) < y ? lo = m : hi = m; } return lo; };
const WHEN = {}; const met = y => WHEN[y] ??= when(y);
const raw = (c, i, y, size = 14, x = COL) => { let n = 0; for (const [s, k] of tok(SRC[i], P, FENCED[i])) { T(c, s, x + n * size * .6, y, { f: 'mono', size, col: k }); n += s.length; } };
function reading(c, t) {
  const y = smoothBar(t), on = t > 2.4 && t < 6.6; if (t > 7) { c.save(); reader(c, 99); c.restore(); return; }
  c.save(); c.beginPath(); c.rect(SIDE, 0, WW, y); c.clip(); reader(c, t); c.restore();
  if (y < WH) { c.save(); c.beginPath(); c.rect(SIDE, y, WW, WH); c.clip(); raw(c, 0, Y.h1, 15); raw(c, 2, Y.p1, 15); for (let i = 4; i < 14; i++) raw(c, i, Y.dia + 8 + (i - 4) * 15.6, 12.6); raw(c, 15, Y.h2a, 15); raw(c, 17, Y.p2, 14.4);
    raw(c, 19, Y.math - 24, 14); raw(c, 20, Y.math, 14); raw(c, 21, Y.math + 24, 14); raw(c, 23, Y.p3, 15); raw(c, 25, Y.h2b, 15); for (let i = 27; i < 35; i++) raw(c, i, Y.code + 2 + (i - 27) * 19.6, 13.6); raw(c, 36, Y.h2c, 15); c.restore(); }
  if (on && y < WH) { const a = at(t, 2.5, 2.8, lin), across = al => { const g = c.createLinearGradient(SIDE, 0, WW, 0); g.addColorStop(0, css(OR, 0)); g.addColorStop(.09, css(OR, al)); g.addColorStop(.91, css(OR, al)); g.addColorStop(1, css(OR, 0)); return g; };
    for (const [yy, h, al] of [[y - 120, 120, .1], [y, 26, .05]]) { const g = c.createLinearGradient(0, yy, 0, yy + h), up = h > 60; g.addColorStop(up ? 0 : 1, css(OR, 0)); g.addColorStop(.5, css(OR, al * .28 * a)); g.addColorStop(up ? 1 : 0, css(OR, al * a)); c.fillStyle = g; c.fillRect(SIDE, yy, WW, h); }
    c.fillStyle = across(a); c.fillRect(SIDE, y - .8, WW, 1.6); }
}
const BORD = mix(P.surface, [255, 255, 255], .08);
// where each label of the diagram stands in its source: it leaves from there, and its box closes around it
const FROM = Object.fromEntries(Object.entries(ND).map(([id, n]) => { const i = SRC.findIndex((l, j) => j > 5 && j < 14 && l.includes(n.t)); return [id, [(SRC[i].indexOf(n.t) + n.t.length / 2) * 7.56, 8 + (i - 4) * 15.6]]; }));
const FLY = .7, leaves = id => met(Y.dia + FROM[id][1]) + ND[id].x / 832 * .22;
function reader(c, t) {
  const line = (yy, f, dy = 8) => { const t0 = met(yy + 8), q = at(t, t0, t0 + .5), k = at(t, t0 + .1, t0 + .7, lin); c.save(); c.translate(0, (1 - q) * dy); f(mix(OR, P.fg, k)); c.restore(); };
  line(Y.h1, col => T(c, 'Ingest pipeline', COL, Y.h1, { f: 'semi', size: 30, col })); line(Y.p1, col => T(c, SRC[2], COL, Y.p1, { size: 16, col }));
  { const t0 = met(Y.dia + 20) + .12; c.save(); c.translate(COL, Y.dia); const h = 156.5, box = at(t, t0 - .15, t0 + .1, lin); rr(c, 0, 0, CW, h, 8, css(P.code_bg, box), css(P.code_border, box));
    for (const [a, b, l] of ED) { const e0 = Math.max(leaves(a), leaves(b)) + .5; edge(c, P, ND[a], ND[b], l, at(t, e0, e0 + .42, even)); }
    for (const id of Object.keys(ND).sort((a, b) => leaves(b) - leaves(a))) { const n = ND[id], a = leaves(id), e = at(t, a, a + FLY, glide), [x0, y0] = FROM[id]; if (t < met(Y.dia + y0)) continue; const x = lerp(x0, n.x, e), y = lerp(y0, n.y, e), arms = at(t, a + .38, a + .82, even), k = at(t, a + .6, a + 1.2, lin);
      if (t > a + .3) shape(c, P, n, x, y, n.w, n.h, arms, mix(OR, BORD, k), at(t, a + .3, a + .46, lin) * (n.k === 'd' ? at(arms, .25, .6, lin) : 1), at(t, a + .36, a + .6, lin)); T(c, n.t, x, y + (n.ty || 0) * e, { f: 'mono', size: lerp(12.6, 10.6, e), col: mix(P.syntax.string, P.fg, at(e, .2, .9, lin)), al: 'center', a: 1 - .6 * Math.sin(Math.PI * at(t, a + .04, a + .46, lin)) }); }
    c.restore(); }
  line(Y.h2a, col => T(c, 'Retry policy', COL, Y.h2a, { f: 'semi', size: 24, col })); line(Y.p2, () => para(c, P, RETRY, COL, Y.p2, 900, 16, 24));
  { const t0 = met(Y.math), ga = [0, 1, 2, 3, 4].map(i => at(t, t0 + i * .07, t0 + i * .07 + .35, lin)), q = at(t, t0, t0 + .7); c.save(); c.translate(0, (1 - q) * 9); formula(c, P, COL + CW / 2, Y.math, 17.3, { ga }); c.restore(); }
  line(Y.p3, col => T(c, SRC[23], COL, Y.p3, { size: 16, col })); line(Y.h2b, col => T(c, 'Range check', COL, Y.h2b, { f: 'semi', size: 24, col }));
  { const t0 = met(Y.code + 8); c.save(); c.globalAlpha *= at(t, t0, t0 + .3, lin); codeBox(c, P, COL, Y.code); c.restore(); if (t > 90) CODE.forEach((_, i) => codeLine(c, P, i, COL + 15, Y.code + 22 + i * 19.6)); else CODE.forEach((ln, i) => { const yy = Y.code + 22 + i * 19.6, a = met(yy); let j = 0; for (const [s, k] of ln) { const to = k === 'fg' ? P.fg : k ? P.syntax[k] : P.syntax.punctuation; for (const ch of s) { if (ch !== ' ') T(c, ch, COL + 15 + j * 8.16, yy, { f: 'mono', size: 13.6, col: mix(P.syntax.string, to, at(t, a + j * .006, a + .22 + j * .006, sine)) }); j++; } } }); }
  line(Y.h2c, col => T(c, 'Failure modes', COL, Y.h2c, { f: 'semi', size: 24, col }));
}

// ── the folder as a map ───────────────────────────────────────────────────────
const M0 = 7.55, MS = .9, MX = 45, MY = 238, PICK = [9.75, 10.3], MO = 11.2, FOLD = 1.0, UNFOLD = .95, NT = { 'ingest.md': M0, 'api.md': M0, 'storage.md': M0, 'tide-model.md': M0, design: M0 + .3, root: M0 + .5, data: M0 + .66, notes: M0 + .7, reading: M0 + .74, readme: M0 + .78 }, BACK = new Set(['ingest.md', 'design']);
const node = id => [MX + MAP[id].x * MS, MY + MAP[id].y * MS, NW * MS, NH * MS];
const selAt = t => 1 + at(t, PICK[0], PICK[0] + .34, glide) + at(t, PICK[1], PICK[1] + .34, glide); // 1 ingest, 2 storage, 3 tide-model
function nodes(c, t, hide) {
  c.save(); c.translate(MX, MY); c.scale(MS, MS);
  for (const id in MAP) { const n = MAP[id]; if (!n.up) continue; const back = BACK.has(id), t1 = back ? NT[n.up] : NT[id], q = at(t, t1 - .24, t1 + .1, sine); if (q <= 0) continue; const u = MAP[n.up], a = u.x + NW, b = u.y + NH / 2, x = n.x, y = n.y + NH / 2, m = (a + x) / 2; c.beginPath();
    for (let i = 0; i <= 48; i++) { const g = i / 48 * q, v = back ? 1 - g : g, w = 1 - v, X = w ** 3 * a + 3 * w * w * v * m + 3 * w * v * v * m + v ** 3 * x, Yy = w ** 3 * b + 3 * w * w * v * b + 3 * w * v * v * y + v ** 3 * y; i ? c.lineTo(X, Yy) : c.moveTo(X, Yy); } c.strokeStyle = css(P.subtle); c.lineWidth = 1.5; c.stroke(); }
  for (const id in MAP) { const n = MAP[id], q = at(t, NT[id], NT[id] + .4); if (q <= 0 || id === hide) continue; const s = lerp(.86, 1, q); c.save(); c.globalAlpha *= clamp(q * 1.6); c.translate(n.x + NW / 2, n.y + NH / 2); c.scale(s, s); c.translate(-NW / 2, -NH / 2); rr(c, 0, 0, NW, NH, 8, css(n.root ? P.accent : P.surface), css(n.root || n.fold ? P.accent : P.subtle)); T(c, n.t, NW / 2, NH / 2, { size: 14.4, col: n.root ? P.bg : P.fg, al: 'center' }); if (n.open || n.fold) icon(c, n.fold ? IC.right : IC.down, NW - 13, NH / 2, 14, n.root ? P.bg : n.fold ? P.accent : P.muted); c.restore(); }
  const y = lerp(MAP['ingest.md'].y, MAP['tide-model.md'].y, (selAt(t) - 1) / 2), a = t >= M0 + FOLD ? 1 : 0; if (a > 0 && hide !== 'tide-model.md') rr(c, MAP['ingest.md'].x - 1.5, y - 1.5, NW + 3, NH + 3, 9.5, null, css(OR, a), 2.8);
  c.restore();
}
// The page is its own node on the map, seen from up close: e = 0 fills the window with it, e = 1 shows the whole map.
const near = (id, e) => { const [nx, ny, nw, nh] = node(id), K0 = (WW - SIDE) / nw, K = Math.exp(lerp(Math.log(K0), 0, e)), f = (K0 - K) / (K0 - 1), w = nw * K, h = Math.exp(lerp(Math.log(WH - HEAD), Math.log(nh), e)), cx = lerp((SIDE + WW) / 2, nx + nw / 2, f), cy = lerp((HEAD + WH) / 2, ny + nh / 2, f); return { K, cx, cy, w, h, x: cx - w / 2, y: cy - h / 2, ox: nx + nw / 2, oy: ny + nh / 2 }; };
function pageNode(c, id, e, draw) {
  const { x, y, w, h, K } = near(id, e), k = w / (WW - SIDE), r = Math.min(8 * MS * K, 22) * at(e, 0, .12, lin);
  c.save(); c.shadowColor = `rgba(0,0,0,${.45 * Math.sin(Math.PI * e)})`; c.shadowBlur = 70; c.shadowOffsetY = 22; rr(c, x, y, w, h, r, css(mix(P.bg, P.surface, at(e, .5, 1, lin)))); c.restore();
  c.save(); c.beginPath(); c.roundRect(x, y, w, h, r); c.clip(); c.globalAlpha *= 1 - at(e, .52, .8, lin); c.translate(x, y); c.scale(k, k); c.translate(-SIDE, -HEAD); draw(); c.restore();
  T(c, id, x + w / 2, y + h / 2, { size: 14.4 * MS * K, col: P.fg, al: 'center', a: at(e, .74, .95, lin) }); rr(c, x - 1.35 * at(e, .5, 1, lin), y - 1.35 * at(e, .5, 1, lin), w + 2.7 * at(e, .5, 1, lin), h + 2.7 * at(e, .5, 1, lin), r + 1.3, null, css(mix([110, 116, 128], OR, at(e, .45, .85, lin)), at(e, 0, .2, lin)), lerp(1, 2.52, at(e, .4, 1, lin)));
}
function mapView(c, t) {
  const into = at(t, M0, M0 + FOLD, glide), dive = at(t, MO, MO + UNFOLD, glide), pan = at(t, M0 + .4, M0 + 1.15, glide) * (1 - at(t, MO, MO + .6, glide)), px = lerp(WW + 10, 900, pan);
  const id = dive > 0 ? 'tide-model.md' : 'ingest.md', e = dive > 0 ? 1 - dive : into, v = near(id, e), folding = e < 1;
  c.save(); c.globalAlpha *= at(e, .04, .3, lin); c.translate(v.cx, v.cy); c.scale(v.K, v.K); c.translate(-v.ox, -v.oy); nodes(c, t, folding ? id : ''); c.restore();
  if (folding) pageNode(c, id, e, () => dive > 0 ? tide(c, P) : reader(c, 99));
  // keys the map listens to
  { const a = at(t, M0 + .85, M0 + 1.35) * (1 - at(t, MO, MO + .2, lin)); if (a > 0) { c.save(); c.globalAlpha *= a; c.translate(0, (1 - a) * 10); rr(c, 295, 750, 310, 34, 10, css(P.surface_alt), css(P.code_border)); const press = clamp(1 - Math.abs(t - PICK[0] - .05) * 9) + clamp(1 - Math.abs(t - PICK[1] - .05) * 9), ent = clamp(1 - Math.abs(t - MO + .04) * 9); rr(c, 307, 758, 52, 18, 5, css(mix([62, 67, 77], OR, press * .8))); T(c, '←↑→↓', 333, 767, { size: 11.4, col: P.fg, al: 'center' }); T(c, 'move', 365, 767, { size: 11.4, col: P.subtle }); rr(c, 405, 758, 40, 18, 5, css(mix([62, 67, 77], OR, ent * .8))); T(c, 'Enter', 425, 767, { size: 11.4, col: P.fg, al: 'center' }); T(c, 'open', 451, 767, { size: 11.4, col: P.subtle }); c.fillStyle = css(P.rule); c.fillRect(494, 759, 1, 16); [IC.scan, IC.minus, IC.plus].forEach((g, i) => icon(c, g, 516 + i * 32, 767, 14, P.muted)); c.restore(); } }
  // the preview turns to the note that is chosen
  if (pan > 0) { c.save(); c.fillStyle = css(P.sidebar); c.fillRect(px, HEAD, 400, WH); c.fillStyle = css(P.rule); c.fillRect(px, HEAD, 1, WH); c.beginPath(); c.rect(px, HEAD, 400, WH); c.clip(); const s = selAt(t) - 1, names = ['ingest.md', 'storage.md', 'tide-model.md'];
    names.forEach((n, i) => { const d = i - s; if (Math.abs(d) >= .98) return; const a = clamp(1 - Math.abs(d) * 1.6); c.save(); c.globalAlpha *= a; c.translate(0, d * 46); T(c, n, px + 18, 61, { size: 13, col: P.fg }); T(c, '~/notes/tidepool/design/' + n, px + 18, 88, { size: 11.6, col: P.muted }); preview(c, P, n, px + 18, 108); c.restore(); }); icon(c, IC.x, px + 359, 52, 13, P.muted); c.restore(); }
}

// ── searching the folder ──────────────────────────────────────────────────────
const S0 = 12.4, SK = i => 12.62 + i * .1, MOVE = [14.1, 14.46, 14.82, 15.18], SO = 16.0, CARRY = .72;
function searchView(c, t) {
  const q = at(t, S0, S0 + .3), leave = at(t, SO, SO + .26, lin); if (q < 1) tide(c, P); if (leave > 0) readmeOpen(c, t);
  if (leave >= 1) return; c.save(); c.globalAlpha *= clamp(q * 1.3); if (q < 1) { c.fillStyle = css(P.bg); c.fillRect(SIDE, HEAD, WW, WH); } c.globalAlpha *= 1 - leave; c.translate(0, (1 - q) * -10);
  const sel = MOVE.reduce((s, m) => s + at(t, m, m + .32, glide), 0); search(c, P, { typed: Math.max(0, Math.min(5, Math.floor((t - SK(0)) / .1) + 1)), caret: t < SK(4) + .2 || t % .9 < .6, come: i => at(t, SK(0) + .1 + i * .075, SK(0) + .65 + i * .075), sel, selA: at(t, SK(4) + .15, SK(4) + .35, lin), count: at(t, SK(4), SK(4) + .2, lin), gone: t > SO ? 1 : 0 }); c.restore();
}
// the line that was found travels from the results to its place in the note
function matched(c, t) {
  const e = at(t, SO, SO + CARRY, glide); if (t <= SO || e >= 1) return; const [s] = WEEK[0], S = 12.95, x = lerp(352 + 6 * S * .6, 392, e), y = lerp(603.5, 736, e), lift = Math.min(at(t, SO, SO + .14, sine), 1 - at(t, SO + CARRY * .62, SO + CARRY, sine)), w = lerp(s.length * S * .6, W(c, s, 'ui', 16), e);
  c.save(); c.globalAlpha *= lift; c.shadowColor = 'rgba(0,0,0,.5)'; c.shadowBlur = 48; c.shadowOffsetY = 16; rr(c, x - 14, y - 17, w + 28, 34, 9, css(mix(P.surface_alt, [255, 255, 255], .05))); c.restore(); rr(c, x - 14, y - 17, w + 28, 34, 9, null, css(OR, .7 * lift), 1.2);
  rr(c, x - 2 * e, y - lerp(9, 11, e), lerp(5 * S * .6, 42, e), lerp(18, 22, e), 3 * e, css(P.match_current_bg)); T(c, s, x, y, { f: 'mono', size: S, col: P.fg, a: 1 - at(e, .3, .5, lin) }); T(c, s, x, y, { size: 16, col: P.fg, a: at(e, .42, .62, lin) });
}
function readmeOpen(c, t) { const e = at(t, SO, SO + CARRY, glide), hit = 1 - at(t, SO + 1.0, SO + 1.4, lin); c.save(); c.globalAlpha *= at(t, SO + .1, SO + .5, lin); readme(c, P, { week: e >= 1 ? 1 : 0, hit }); c.restore(); if (e < 1) matched(c, t); }

// ── the window over the whole film ────────────────────────────────────────────
function state(t) {
  const o = at(t, OPEN, OPEN + GO, glide), m = at(t, M0, M0 + .85, glide), d = at(t, MO + .05, MO + UNFOLD, glide), r = at(t, SO, SO + .6, glide), mapOn = t >= M0 && t < MO + UNFOLD;
  const f = t < OPEN + .2 ? 'README.md' : t < MO + .3 ? 'ingest.md' : t < SO + .15 ? 'tide-model.md' : 'README.md', D = o;
  const yi = treeY('ingest.md', D), yt = treeY('tide-model.md', 1), yr = treeY('README.md', D), y = t < MO ? lerp(yr, yi, o) : lerp(lerp(yi, yt, d), yr, r);
  return { tabs: [{ t: 'README.md', q: 1, on: 1 - o + r }, { t: 'ingest.md', q: o, on: o * (1 - d) }, { t: 'tide-model.md', q: d, on: d * (1 - r) }], design: D, sel: [y, 1], side: mapOn ? 1 - m + d : 1, view: mapOn ? 2 * (m - d) : 0, crumbs: mapOn ? m * (1 - d) : 0, title: f };
}
function live(c, t) {
  chrome(c, P, state(t), () => {
    if (t < OPEN + GO) readme(c, P); else if (t < M0) reading(c, t); else if (t < MO + UNFOLD) mapView(c, t); else if (t < S0) tide(c, P); else if (t < SO + .3) searchView(c, t); else readmeOpen(c, t);
    if (t < OPEN) footer(c, P, 142); else if (t > OPEN + GO && t < M0) footer(c, P, 146, at(t, 6.4, 6.8, lin) * (1 - at(t, M0 - .2, M0, lin))); else if (t > SO + .5) footer(c, P, 142, at(t, SO + .5, SO + .8, lin));
  });
  if (t < OPEN + GO) palette(c, t);
}
const END = { tabs: [{ t: 'README.md', q: 1, on: 1 }, { t: 'ingest.md', q: 1, on: 0 }, { t: 'tide-model.md', q: 1, on: 0 }], design: 1, sel: [treeY('README.md', 1), 1], title: 'README.md' }, START = { tabs: [{ t: 'README.md', q: 1, on: 1 }], design: 0, sel: [treeY('README.md', 0), 1], title: 'README.md' };
const still = (c, p, s) => chrome(c, p, s, () => { readme(c, p); footer(c, p, 142); });

// ── themes ────────────────────────────────────────────────────────────────────
// Each press of the key draws the next theme across the window, a little sooner than the last; then the camera backs away.
const WIPE = [['catppuccin-latte', 'Catppuccin Latte', 17.5, .8], ['NORD', 'Nord', 18.05, .76], ['SOLARIZED_LIGHT', 'Solarized Light', 18.55, .72], ['rose-pine', 'Rosé Pine', 19.0, .68], ['DRACULA', 'Dracula', 19.42, .66]], OUT = 20.1;
function wipes(c, t) {
  still(c, P, END); const lean = 190;
  for (const [k, , a, d] of WIPE) { const e = at(t, a, a + d, soft); if (e <= 0) break; const x = lerp(-lean, WW + 8, e), p = PAL[k]; if (e < 1) { c.save(); c.beginPath(); c.moveTo(-10, -10); c.lineTo(x + lean, -10); c.lineTo(x, WH + 10); c.lineTo(-10, WH + 10); c.closePath(); c.clip(); still(c, p, END); c.restore(); for (const [o, lw, al] of [[9, 18, .05], [5, 10, .07], [2, 4, .1]]) { c.beginPath(); c.moveTo(x + lean + o, -10); c.lineTo(x + o, WH + 10); c.strokeStyle = `rgba(0,0,0,${al})`; c.lineWidth = lw; c.stroke(); } c.beginPath(); c.moveTo(x + lean, -10); c.lineTo(x, WH + 10); c.strokeStyle = css(p.accent); c.lineWidth = 2.4; c.stroke(); } else still(c, p, END); }
  badge(c, t);
}
// one label names the theme; it changes its words, its width and its colours as the edge passes
function badge(c, t) {
  const [, , a0] = WIPE[0], q = at(t, a0 + .42, a0 + .82, glide) * (1 - at(t, OUT + .1, OUT + .4, lin)); if (q <= 0) return; let s = 0; WIPE.slice(1).forEach(([, , a, d]) => s += at(t, a + d * .4, a + d * .4 + .34, glide));
  const i = Math.min(3, Math.floor(s)), f = s - i, A = WIPE[i], B = WIPE[i + 1], pa = PAL[A[0]], pb = PAL[B[0]], w = lerp(W(c, A[1], 'med', 14), W(c, B[1], 'med', 14), f) + 34, y = 62 - (1 - q) * 14;
  c.save(); c.globalAlpha *= q; c.save(); c.shadowColor = 'rgba(0,0,0,.28)'; c.shadowBlur = 30; c.shadowOffsetY = 9; rr(c, 782 - w / 2, y - 17, w, 34, 17, css(mix(pa.surface_alt, pb.surface_alt, f))); c.restore(); rr(c, 782 - w / 2, y - 17, w, 34, 17, null, css(mix(pa.fg, pb.fg, f), .16));
  c.beginPath(); c.roundRect(782 - w / 2, y - 17, w, 34, 17); c.clip(); const col = mix(pa.fg, pb.fg, f); T(c, A[1], 782, y - 20 * f, { f: 'med', size: 14, col, al: 'center', a: 1 - at(f, 0, .6, lin) }); T(c, B[1], 782, y + 20 * (1 - f), { f: 'med', size: 14, col, al: 'center', a: at(f, .4, 1, lin) }); c.restore();
}
const tiles = new Map(), TR = .75; // each window once, at three quarters
function tile(k) { let v = tiles.get(k); if (!v) { v = makeCanvas(WW * TR, WH * TR); tiles.set(k, v); const c = v.getContext('2d'); c.scale(TR, TR); still(c, PAL[k], k === 'DRACULA' ? END : START); } return v; }
function wall(c, t, cam, k) {
  const ring = at(t, 21.55, 21.95, sine) * (1 - at(t, 22.75, 23.2, lin)), vw = 640 / cam.z, vh = 400 / cam.z;
  for (const n of TILES) { if (Math.abs(n.x + 640 - cam.x) > vw + 660 || Math.abs(n.y + 400 - cam.y) > vh + 420) continue;
    c.save(); c.translate(n.x, n.y); const r = 14, far = Math.hypot(n.i - 3, n.j - 2), q = n.k === 'DRACULA' ? 1 : at(t, OUT + .1 + far * .09, OUT + .85 + far * .09); c.globalAlpha *= clamp(q * 1.4); c.translate(640, 400); const s = lerp(.8, 1, q); c.scale(s, s); c.translate(-640, -400);
    const round = clamp((1 / cam.z - 1) * 6) * r; c.save(); c.beginPath(); c.roundRect(0, 0, WW, WH, round); c.clip(); if (cam.z * k / 1 > TR) still(c, PAL[n.k], n.k === 'DRACULA' ? END : START); else { c.imageSmoothingQuality = 'high'; c.drawImage(tile(n.k), 0, 0, WW, WH); } c.restore();
    if (round > 0) rr(c, 0, 0, WW, WH, round, null, `rgba(255,255,255,${.1 * round / r})`, 3); if (n.k === 'DRACULA') badge(c, t);
    if (n === HOME && ring > 0) rr(c, -20, -20, WW + 40, WH + 40, 30, null, css(OR, ring), 12); c.restore(); }
}

export function renderFrame(ctx, time) {
  const c = ctx.canvas, k = ctx.width / WW, t = time, cam = camera(t); c.save();
  const g = c.createRadialGradient(ctx.width / 2, ctx.height * .46, 0, ctx.width / 2, ctx.height * .46, ctx.width * .62); g.addColorStop(0, '#2a2e37'); g.addColorStop(1, '#121419'); c.fillStyle = g; c.fillRect(0, 0, ctx.width, ctx.height);
  c.scale(k, k); c.translate(640, 400); c.scale(cam.z, cam.z); c.translate(-cam.x, -cam.y);
  if (t < WIPE[0][2]) live(c, t); else if (t < OUT) wipes(c, t); else wall(c, t, cam, k);
  c.restore();
}
