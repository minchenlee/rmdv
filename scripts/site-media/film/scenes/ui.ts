// @ts-nocheck
// The rmdv interface, redrawn in parts so that every part can move. Units are the app's own px; colours come from src/theme.rs.
import PRESETS from './palettes.json'; // the 12 presets, src/theme.rs
import BASE16 from './palettes16.json'; // the 29 bundled Base16 themes, after the app's own import and contrast settling
export const PAL = { ...PRESETS, ...BASE16 };
export const lerp = (a, b, t) => a + (b - a) * t, clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x));
export const outC = t => 1 - (1 - t) ** 3, ioC = t => t < .5 ? 4 * t ** 3 : 1 - (2 - 2 * t) ** 3 / 2;
export const css = (c, a = 1) => `rgba(${c[0] | 0},${c[1] | 0},${c[2] | 0},${(c[3] ?? 1) * a})`;
export const mix = (a, b, t) => [0, 1, 2].map(i => lerp(a[i], b[i], t));
const dark = p => p.bg[0] * .21 + p.bg[1] * .72 + p.bg[2] * .07 < 110;
export const ink = (p, a) => dark(p) ? [255, 255, 255, a] : [0, 0, 0, a];

export const FONT = { ui: 'InterV', med: 'InterM', semi: 'InterS', bold: 'InterB', mono: 'Mono', math: 'LM', icon: 'Icons' };
// y is the visual middle of the line
export function T(c, s, x, y, { f = 'ui', size = 16, col = [255, 255, 255], a = 1, al = 'left', ls = 0 } = {}) {
  c.font = `${size}px ${FONT[f]}`; c.letterSpacing = ls + 'px'; c.textAlign = al; c.textBaseline = 'alphabetic';
  c.fillStyle = css(col, a);
  if (f === 'mono') { const g = [...s], n = g.length * size * .6, x0 = al === 'center' ? x - n / 2 : x; c.textAlign = 'left'; g.forEach((ch, i) => c.fillText(ch, x0 + i * size * .6, y + size * .355)); return n; } // no ligatures, as in the app
  c.fillText(s, x, y + size * .355);
  const w = c.measureText(s).width; c.letterSpacing = '0px'; return w;
}
export const W = (c, s, f, size, ls = 0) => { c.font = `${size}px ${FONT[f]}`; c.letterSpacing = ls + 'px'; const w = c.measureText(s).width; c.letterSpacing = '0px'; return w; };
export function rr(c, x, y, w, h, r, fill, stroke, lw = 1) {
  c.beginPath(); c.roundRect(x, y, w, h, r);
  if (fill) { c.fillStyle = fill; c.fill(); } if (stroke) { c.strokeStyle = stroke; c.lineWidth = lw; c.stroke(); }
}
// ── raw source, coloured as src/md_highlight.rs does ──────────────────────────
export const SRC = `# Ingest pipeline

A reading arrives, is checked against its neighbours, and only then reaches the forecast.

\`\`\`mermaid
flowchart LR
  B[Buoy] --> G[Gateway]
  G --> C{In range?}
  C -->|yes| S[(Readings)]
  C -->|no| Q[Quarantine]
  S --> M[Tide model]
  M --> F[Forecast]
  Q --> R[Operator review]
\`\`\`

## Retry policy

Gateways retry with exponential backoff and jitter. After $n$ attempts, the expected wait is

$$
E[T_n] = \\sum_{k=0}^{n-1} \\frac{b \\cdot 2^k}{2} = \\frac{b\\,(2^n - 1)}{2}
$$

With a base of 200 ms, six attempts take about 6.3 seconds.

## Range check

\`\`\`rust
/// A reading is plausible when it stays close to its neighbours.
fn in_range(reading: &Reading, neighbours: &[Reading]) -> bool {
    let mean = neighbours.iter().map(|r| r.level).sum::<f64>()
        / neighbours.len() as f64;
    (reading.level - mean).abs() < MAX_DRIFT
}
\`\`\`

## Failure modes

- **Duplicate reading.** Writes are keyed by station and time, so a repeat changes nothing.
- **Clock drift.** The gateway stamps the arrival time next to the buoy time.
- **Lost gateway.** Buoys keep 72 hours of readings and send them when it returns.`.split('\n');
export function tok(line, p, fence) {
  const s = p.syntax;
  if (line.startsWith('```')) return [[line, s.punctuation]];
  if (fence) return [[line, s.string]];
  const h = line.match(/^(#{1,6})( .*)$/); if (h) return [[h[1], s.punctuation], [h[2], p.accent]];
  const out = []; let rest = line;
  const b = line.match(/^- /); if (b) { out.push(['- ', s.keyword]); rest = line.slice(2); }
  const re = /(\*\*.+?\*\*)|(_[^_]+_)/g; let i = 0, m;
  while ((m = re.exec(rest))) { if (m.index > i) out.push([rest.slice(i, m.index), p.fg]); out.push([m[0], m[1] ? s.keyword : s.type]); i = re.lastIndex; }
  if (i < rest.length) out.push([rest.slice(i), p.fg]); return out;
}
let fence = false; export const FENCED = SRC.map(l => { const f = l.startsWith('```'); const r = fence && !f; if (f) fence = !fence; return r; });

// ── the diagram: positions measured in the app at a column width of 832 ───────
export const ND = {
  B: { t: 'Buoy', k: 'r', x: 65.2, y: 82.9, w: 101.5, h: 33 }, G: { t: 'Gateway', k: 'r', x: 199.7, y: 82.9, w: 101.5, h: 33 },
  C: { t: 'In range?', k: 'd', x: 341.5, y: 82.9, w: 116, h: 117 }, S: { t: 'Readings', k: 'c', x: 497.5, y: 44.2, w: 96, h: 59.5, ty: 6 },
  Q: { t: 'Quarantine', k: 'r', x: 497.7, y: 122.4, w: 101.5, h: 33 }, M: { t: 'Tide model', k: 'r', x: 631.5, y: 44.2, w: 102, h: 33 },
  F: { t: 'Forecast', k: 'r', x: 766.2, y: 44.2, w: 101.5, h: 33 }, R: { t: 'Operator review', k: 'r', x: 631.5, y: 122.4, w: 102, h: 33 } };
export const ED = [['B', 'G'], ['G', 'C'], ['C', 'S', 'yes'], ['C', 'Q', 'no'], ['S', 'M'], ['M', 'F'], ['Q', 'R']];
const DW = 832, DH = 156.5;
export function shape(c, p, n, x, y, w, h, arms, edge, ea, fa) { // arms 0..1: how far the brackets have closed around the label
  const path = full => {
    c.beginPath(); const l = x - w / 2, r = x + w / 2, t = y - h / 2, b = y + h / 2, q = full ? 1 : arms;
    if (n.k === 'r') { const m = Math.max(5, w / 2 * q); c.moveTo(l + m, t); c.lineTo(l, t); c.lineTo(l, b); c.lineTo(l + m, b); if (full) { c.lineTo(r, b); c.lineTo(r, t); c.closePath(); } else { c.moveTo(r - m, t); c.lineTo(r, t); c.lineTo(r, b); c.lineTo(r - m, b); } }
    else if (n.k === 'd') { const Q = Math.max(q, .16), mx = w / 2 * Math.max(q, 5 / (w / 2)), my = h / 2 * Math.max(q, 1 - Math.min(1, q * 6), mx / (w / 2)); c.moveTo(l + mx, y - my); c.lineTo(l, y); c.lineTo(l + mx, y + my); if (full) { c.lineTo(r, y); c.closePath(); } else { c.moveTo(r - mx, y - my); c.lineTo(r, y); c.lineTo(r - mx, y + my); } }
    else { const e = full ? 8 * h / 59.5 : (8 / 59.5 + (.5 - 8 / 59.5) * Math.max(0, 1 - arms * 2.5)) * h; if (full) { c.moveTo(l, t + e); c.bezierCurveTo(l, t - e / 3, r, t - e / 3, r, t + e); c.lineTo(r, b - e); c.bezierCurveTo(r, b + e / 3, l, b + e / 3, l, b - e); c.closePath(); } else { const m = Math.max(4, w / 2 * q); c.moveTo(l + m, t); c.quadraticCurveTo(l, t, l, t + e); c.lineTo(l, b - e); c.quadraticCurveTo(l, b, l + m, b); c.moveTo(r - m, t); c.quadraticCurveTo(r, t, r, t + e); c.lineTo(r, b - e); c.quadraticCurveTo(r, b, r - m, b); } }
  };
  if (fa > 0) { path(true); c.fillStyle = css(p.surface, fa); c.fill(); }
  if (ea > 0) { path(arms >= 1); c.strokeStyle = css(edge, ea); c.lineWidth = 1.1; c.lineCap = 'round'; c.stroke(); c.lineCap = 'butt'; }
  if (n.k === 'c' && arms >= 1) { const e = 8 * h / 59.5; c.beginPath(); c.moveTo(x - w / 2, y - h / 2 + e); c.bezierCurveTo(x - w / 2, y - h / 2 + e * 2.3, x + w / 2, y - h / 2 + e * 2.3, x + w / 2, y - h / 2 + e); c.strokeStyle = css(edge, ea); c.lineWidth = 1.1; c.stroke(); }
}
export function edge(c, p, a, b, lab, q, col = p.muted, al = 1) {
  if (q <= 0) return; const ex = b.x - b.w / 2 - 3;
  c.strokeStyle = css(col, al * .8); c.fillStyle = css(col, al); c.lineWidth = .8;
  let tip = [ex, b.y];
  if (a.k === 'd') { const up = b.y < a.y ? -1 : 1, sx = a.x + 39, sy = a.y + up * 19.5, mx = sx + 33, L = q; const P = t => { const u = 1 - t; return [u * u * sx + 2 * u * t * mx + t * t * (ex - 4), u * u * sy + 2 * u * t * b.y + t * t * b.y]; }; c.beginPath(); c.moveTo(sx, sy); for (let i = 1; i <= 20; i++) c.lineTo(...P(i / 20 * L)); c.stroke(); tip = P(L); tip[0] += 4 * L; }
  else { const sx = a.x + a.w / 2; tip = [lerp(sx, ex, q), a.y + (b.y - a.y) * q]; c.beginPath(); c.moveTo(sx, a.y); c.lineTo(tip[0] - 5, tip[1]); c.stroke(); }
  c.beginPath(); c.moveTo(tip[0], tip[1]); c.lineTo(tip[0] - 6.5, tip[1] - 3.8); c.lineTo(tip[0] - 6.5, tip[1] + 3.8); c.fill();
  if (lab && q >= .7) { const lx = lab === 'yes' ? 422.8 : 422.8, ly = b.y; c.fillStyle = css(p.code_bg, al); c.fillRect(lx - 9.5, ly - 7, 19, 14); T(c, lab, lx, ly, { f: 'mono', size: 10.6, col: p.fg, al: 'center', a: al }); }
}
export function diagram(c, p, x, y, w = DW) {
  const k = w / DW; c.save(); c.translate(x, y); c.scale(k, k);
  rr(c, 0, 0, DW, DH, 8 / Math.max(k, .5), css(p.code_bg), css(p.code_border));
  const bord = mix(p.surface, dark(p) ? [255, 255, 255] : [0, 0, 0], .08);
  for (const [a, b, l] of ED) edge(c, p, ND[a], ND[b], l, 1);
  for (const n of Object.values(ND)) { shape(c, p, n, n.x, n.y, n.w, n.h, 1, bord, 1, 1); T(c, n.t, n.x, n.y + (n.ty || 0), { f: 'mono', size: 10.6, col: p.fg, al: 'center' }); }
  c.restore(); return DH * k;
}

// ── the formula: a small hand layout in Latin Modern Math ─────────────────────
export function formula(c, p, cx, cy, s = 17.3, { a = 1, upto = 99, ga = null } = {}) {
  const w = (t, z) => W(c, t, 'math', z), dr = (t, x, y, z) => { c.font = `${z}px LM`; c.textAlign = 'left'; c.fillStyle = css(p.fg, a); c.fillText(t, x, y); return w(t, z); };
  const z2 = s * .7, ax = s * .25; let measure = true, X = 0, base = cy + ax; const parts = [];
  const frac = (num, den) => { const wd = Math.max(num(0, 0, true), w(den, s)); const x = X; if (!measure) { const nw = num(0, 0, true); num(x + (wd - nw) / 2, base - s * .68, false); dr(den, x + (wd - w(den, s)) / 2, base + s * .69, s); c.fillStyle = css(p.fg, a); c.fillRect(x, base - ax - .35, wd, .8); } X += wd; };
  const seq = (...r) => (x, y, m) => { let o = 0; for (const [t, sup] of r) { if (!m) dr(t, x + o, y - (sup ? s * .36 : 0), sup ? z2 : s); o += w(t, sup ? z2 : s); } return o; };
  const run = () => {
    const put = (t, z = s, dy = 0) => { if (!measure) dr(t, X, base + dy, z); X += w(t, z); };
    const g = [() => { put('𝐸'); put('['); put('𝑇'); put('𝑛', z2, s * .16); put(']'); X += s * .28; put('='); X += s * .28; },
      () => { const S = s * 1.45, sw = w('∑', S), x = X; if (!measure) { dr('∑', x, base + s * .18, S); const l = '𝑘=0', u = '𝑛−1'; dr(l, x + (sw - w(l, z2)) / 2, base + s * 1.42, z2); dr(u, x + (sw - w(u, z2)) / 2, base - s * 1.28, z2); } X += sw + s * .1; },
      () => frac(seq(['𝑏'], [' ⋅ '], ['2'], ['𝑘', 1]), '2'), () => { X += s * .28; put('='); X += s * .28; }, () => frac(seq(['𝑏'], [' (2'], ['𝑛', 1], [' − 1)']), '2')];
    g.slice(0, measure ? 99 : upto).forEach((f, i) => { if (ga) a = ga[i]; f(); parts.push(X); });
  };
  run(); const tot = X; measure = false; X = cx - tot / 2; parts.length = 0; run(); return { w: tot, x0: cx - tot / 2, ends: parts };
}

// ── the code block ────────────────────────────────────────────────────────────
export const CODE = [
  [['/// A reading is plausible when it stays close to its neighbours.', 'comment']],
  [['fn', 'keyword'], [' '], ['in_range', 'function'], ['('], ['reading', 'variable'], [': '], ['&', 'operator'], ['Reading', 'type'], [', '], ['neighbours', 'variable'], [': '], ['&', 'operator'], ['['], ['Reading', 'type'], [']) -> '], ['bool', 'type'], [' {']],
  [['    '], ['let', 'keyword'], [' mean = neighbours.', 'fg'], ['iter', 'function'], ['().'], ['map', 'function'], ['(|r| r.level).', 'fg'], ['sum', 'function'], ['::', 'operator'], ['<'], ['f64', 'type'], ['>()']],
  [['        / neighbours.', 'fg'], ['len', 'function'], ['() '], ['as', 'keyword'], [' '], ['f64', 'type'], [';']],
  [['    (reading.level - mean).', 'fg'], ['abs', 'function'], ['() < '], ['MAX_DRIFT', 'fg']], [['}']]];
export function codeLine(c, p, i, x, y, size = 13.6, { to = 999, a = 1 } = {}) {
  let col = 0; for (const [s, k] of CODE[i]) { if (col >= to) break; const t = s.slice(0, to - col); T(c, t, x + col * size * .6, y, { f: 'mono', size, col: k === 'fg' ? p.fg : k ? p.syntax[k] : p.syntax.punctuation, a }); col += s.length; }
  return col;
}
export function para(c, p, spans, x, y, w, size, lh, o = {}) { // simple word wrap; spans: [text, font?]
  let cx = x, cy = y; for (const [s, f = 'ui'] of spans) for (const wd of s.split(/(?<= )/)) { const ww = f === 'math' ? W(c, wd, 'math', size * 1.08) : W(c, wd.trimEnd(), f, size); if (cx + ww > x + w && cx > x) { cx = x; cy += lh; } T(c, wd, cx, cy, { f, size: f === 'math' ? size * 1.08 : size, col: p.fg, ...o }); cx += f === 'math' ? ww : W(c, wd, f, size); }
  return cy;
}
export const RETRY = [['Gateways retry with exponential backoff and jitter. After '], ['𝑛', 'math'], [' attempts, the expected wait is']];
// the file as the app shows it, y offsets from the top of the column
export const Y = { h1: 76, p1: 115, dia: 139.5, h2a: 350, p2: 387, math: 444, p3: 503, h2b: 565, code: 593, h2c: 789, li: 825 };
export function codeBox(c, p, x, y) { rr(c, x, y, DW, 141, 8, css(p.code_bg), css(p.code_border)); }

// ── folder mind map, constants from src/mindmap.rs ────────────────────────────
export const NW = 260, NH = 36, XG = 60, YG = 12;
export const MAP = (() => {
  const row = r => r * (NH + YG), n = {}; const add = (id, t, lv, r, o = {}) => n[id] = { t, x: lv * (NW + XG), y: row(r), ...o };
  add('root', 'tidepool', 0, 3.5, { root: 1, open: 1 }); add('data', 'data · 1 file', 1, 0, { fold: 1, up: 'root' }); add('design', 'design', 1, 2.5, { open: 1, up: 'root' });
  ['api.md', 'ingest.md', 'storage.md', 'tide-model.md'].forEach((t, i) => add(t, t, 2, 1 + i, { up: 'design' })); add('notes', 'notes · 3 files', 1, 5, { fold: 1, up: 'root' }); add('reading', 'reading · 1 file', 1, 6, { fold: 1, up: 'root' }); add('readme', 'README.md', 1, 7, { up: 'root' }); return n; })();
