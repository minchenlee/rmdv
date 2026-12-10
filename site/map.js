// rmdv.mclee.dev — the map of the page.
// The left side is a small mind map on a canvas (pan, zoom, arrow keys); the
// right side shows the pane of the selected node. Scrolling makes the pair
// grow to the full window and stay there; with no input, a tour walks through
// the features. Without this file the map is a list of links and every pane
// is visible.
(function () {
  'use strict';

  const root = document.documentElement;
  const graph = document.getElementById('map-graph');
  const stage = document.getElementById('map-stage');
  const explorer = document.getElementById('map');
  const track = document.getElementById('map-track');
  const paneHost = document.getElementById('panes');
  if (!graph || !stage || !explorer || !track || !paneHost) return;

  const NS = 'http://www.w3.org/2000/svg';
  const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const svg = stage.querySelector('.map-lines');
  const nodes = [...stage.querySelectorAll('.node')];
  const panes = [...paneHost.querySelectorAll('[data-pane]')];
  const header = document.querySelector('header.top');
  const chip = document.getElementById('map-chip');
  const chipPath = document.getElementById('chip-path');
  const chipMini = document.getElementById('chip-mini');
  const navLinks = [...document.querySelectorAll('.top-nav a[href^="#"]')];

  const byId = {};
  nodes.forEach((n) => { byId[n.dataset.id] = n; n.tabIndex = -1; n.draggable = false; });
  const paneOf = {};
  panes.forEach((p) => { paneOf[p.dataset.pane] = p; });
  const lastChild = {};
  let current = byId.root;
  let folder = 'read';
  let userMoved = false;
  let swapT = 0;
  const view = { x: 0, y: 0, s: 1 };

  // ── input kind: the hints follow whichever the visitor is using ──
  let lastMove = 0;
  window.addEventListener('pointermove', (e) => {
    if (e.pointerType === 'touch') return;
    root.dataset.input = 'pointer';
    lastMove = Date.now();
  }, { passive: true });
  window.addEventListener('keydown', () => { root.dataset.input = 'keys'; }, true);

  // ── tree helpers ──
  const parentOf = (n) => byId[n.dataset.parent];
  const children = (id) => nodes.filter((n) => n.dataset.parent === id);
  const isLeaf = (n) => n.dataset.parent && n.dataset.parent !== 'root';
  const isFolder = (n) => n.classList.contains('node-folder');
  function chain(n) { const out = []; for (; n; n = parentOf(n)) out.push(n); return out; }
  const pathOf = (n) => chain(n).reverse().map((m) => m.dataset.name).join(' / ');
  // Layout box of a node in stage coordinates, which pan and zoom do not change.
  function box(n) {
    const c = n.parentNode;
    return { x: c.offsetLeft + n.offsetLeft, y: c.offsetTop + n.offsetTop, w: n.offsetWidth, h: n.offsetHeight };
  }

  function showFolder(id) {
    folder = id;
    nodes.forEach((n) => {
      if (isLeaf(n)) n.hidden = n.dataset.parent !== id;
      if (isFolder(n)) n.classList.toggle('open', n.dataset.id === id);
    });
    navLinks.forEach((a) => a.classList.toggle('active', a.hash === '#f-' + id));
  }

  // ── drawing ──
  function curve(x1, y1, x2, y2) {
    const mx = (x1 + x2) / 2;
    return `M${x1} ${y1} C${mx} ${y1} ${mx} ${y2} ${x2} ${y2}`;
  }
  function draw() {
    const on = chain(current);
    svg.replaceChildren();
    svg.setAttribute('width', stage.offsetWidth);
    svg.setAttribute('height', stage.offsetHeight);
    const hot = [];
    nodes.forEach((n) => {
      const p = parentOf(n);
      if (!p || n.hidden) return;
      const a = box(p), b = box(n);
      const path = document.createElementNS(NS, 'path');
      path.setAttribute('d', curve(a.x + a.w, a.y + a.h / 2, b.x, b.y + b.h / 2));
      path.setAttribute('pathLength', '1');
      if (on.includes(n)) { path.setAttribute('class', 'on'); hot.push(path); } else svg.appendChild(path);
    });
    hot.forEach((p) => svg.appendChild(p));
    drawMini();
  }
  // The chip carries the same tree as dots, with the current path in the accent colour.
  function drawMini() {
    if (!chipMini) return;
    chipMini.replaceChildren();
    const folders = children('root'), leaves = children(folder), on = chain(current);
    const y = (count, i) => 18 + (i - (count - 1) / 2) * (count > 5 ? 5 : 6.5);
    const add = (tag, attrs) => {
      const el = document.createElementNS(NS, tag);
      Object.keys(attrs).forEach((k) => el.setAttribute(k, attrs[k]));
      chipMini.appendChild(el);
    };
    const dot = (x, cy, w, cls) => add('rect', { x, y: cy - 2, width: w, height: 4, rx: 1.2, class: cls });
    folders.forEach((f, i) => add('path', { d: curve(12, 18, 24, y(folders.length, i)), class: on.includes(f) ? 'l on' : 'l' }));
    const fy = y(folders.length, folders.indexOf(byId[folder]));
    leaves.forEach((l, i) => add('path', { d: curve(36, fy, 46, y(leaves.length, i)), class: on.includes(l) ? 'l on' : 'l' }));
    dot(2, 18, 10, 'd root');
    folders.forEach((f, i) => dot(24, y(folders.length, i), 12, on.includes(f) ? 'd on' : 'd'));
    leaves.forEach((l, i) => dot(46, y(leaves.length, i), 16, on.includes(l) ? 'd on' : 'd'));
  }

  // ── camera ──
  const HINT = 48; // the hint row at the bottom of the canvas
  function applyView(anim) {
    stage.classList.toggle('anim', !!anim && !reduced);
    stage.style.transform = `translate(${view.x}px,${view.y}px) scale(${view.s})`;
  }
  function fit(anim) {
    const gw = graph.clientWidth, gh = graph.clientHeight - HINT, sw = stage.offsetWidth, sh = stage.offsetHeight;
    if (!sw || !sh || gw <= 0 || gh <= 0) return;
    view.s = Math.max(0.45, Math.min(1.25, (gw - 40) / sw, (gh - 32) / sh));
    view.x = (gw - sw * view.s) / 2;
    view.y = (gh - sh * view.s) / 2 + 8;
    userMoved = false;
    applyView(anim);
  }
  function zoomAt(factor, cx, cy, anim) {
    const s = Math.max(0.45, Math.min(2.4, view.s * factor)), k = s / view.s;
    view.x = cx - (cx - view.x) * k;
    view.y = cy - (cy - view.y) * k;
    view.s = s;
    userMoved = true;
    applyView(anim);
  }
  // After a pan or zoom, keep the selected node on the canvas.
  function reveal(n) {
    if (!userMoved) return;
    const b = box(n), pad = 10, gw = graph.clientWidth, gh = graph.clientHeight - HINT;
    const l = view.x + b.x * view.s, t = view.y + b.y * view.s, r = l + b.w * view.s, bt = t + b.h * view.s;
    const dx = l < pad ? pad - l : r > gw - pad ? gw - pad - r : 0;
    const dy = t < pad ? pad - t : bt > gh - pad ? gh - pad - bt : 0;
    if (dx || dy) { view.x += dx; view.y += dy; applyView(true); }
  }

  // ── selection ──
  function showPane(n) {
    panes.forEach((p) => { p.hidden = p.dataset.pane !== n.dataset.id; });
    paneHost.scrollTop = 0;
    playClips();
  }

  // ── clips: a pane can show a short silent video in place of its screenshot ──
  // <figure class="pane-shot" data-clip="clip-name"> plays assets/clip-name-dark.webm
  // (or -light, or .mp4). The screenshot stays as the picture until the video can play,
  // and is all there is without JavaScript or with "reduce motion".
  const clipOf = new Map();
  let clipsOff = false;
  function clipFig() { const pane = paneOf[current.dataset.id]; return pane && !pane.hidden ? pane.querySelector('.pane-shot[data-clip]') : null; }
  function ensureClip(fig) {
    const base = 'assets/' + fig.dataset.clip + (root.dataset.theme === 'dark' ? '-dark' : '-light');
    let v = clipOf.get(fig);
    if (v && v.dataset.base === base) return v;
    const btn = fig.querySelector('.shot-trigger');
    if (v) { v.remove(); btn.classList.remove('has-clip'); }
    v = document.createElement('video');
    v.className = 'shot-clip';
    v.muted = true; v.playsInline = true; v.preload = 'auto'; v.tabIndex = -1;
    v.setAttribute('aria-hidden', 'true');
    v.dataset.base = base;
    [['webm', 'video/webm'], ['mp4', 'video/mp4']].forEach(([ext, type]) => {
      const s = document.createElement('source'); s.src = base + '.' + ext; s.type = type; v.appendChild(s);
    });
    v.addEventListener('canplay', () => { v.classList.add('ready'); btn.classList.add('has-clip'); }, { once: true });
    // Not the loop attribute: the tour needs to know when a clip has played through once.
    v.addEventListener('ended', () => { v.dataset.played = '1'; v.currentTime = 0; if (!clipsOff) v.play().catch(() => {}); });
    v.lastChild.addEventListener('error', () => { btn.classList.remove('has-clip'); v.remove(); clipOf.delete(fig); });
    btn.appendChild(v);
    clipOf.set(fig, v);
    let t = fig.querySelector('.clip-toggle');
    if (!t) {
      t = document.createElement('button');
      t.type = 'button'; t.className = 'clip-toggle';
      t.addEventListener('click', () => { clipsOff = !clipsOff; playClips(); });
      fig.appendChild(t);
    }
    return v;
  }
  function playClips() {
    const fig = reduced ? null : clipFig();
    clipOf.forEach((v, f) => { if (f !== fig) v.pause(); });
    document.querySelectorAll('.clip-toggle').forEach((t) => {
      t.setAttribute('aria-label', clipsOff ? 'Play video' : 'Pause video');
      t.setAttribute('aria-pressed', clipsOff ? 'false' : 'true');
    });
    if (!fig) return;
    const v = ensureClip(fig);
    if (clipsOff || document.hidden || !seen()) { v.pause(); return; }
    if (v.paused) { delete v.dataset.played; v.play().catch(() => {}); }
  }
  new MutationObserver(playClips).observe(root, { attributes: true, attributeFilter: ['data-theme'] });
  function select(n, instant) {
    if (!n || (n === current && !instant)) return;
    const p = parentOf(n);
    if (p) lastChild[p.dataset.id] = n.dataset.id;
    current = n;
    if (isLeaf(n)) showFolder(n.dataset.parent);
    else if (isFolder(n)) showFolder(n.dataset.id);
    nodes.forEach((m) => { if (m === n) m.setAttribute('aria-current', 'true'); else m.removeAttribute('aria-current'); });
    if (chipPath) chipPath.textContent = pathOf(n);
    draw();
    reveal(n);
    if (!fromScroll) syncScroll(n, false);
    clearTimeout(swapT);
    if (instant || reduced) { paneHost.classList.remove('swap'); showPane(n); return; }
    paneHost.classList.add('swap');
    swapT = setTimeout(() => { showPane(n); paneHost.classList.remove('swap'); }, 110);
  }

  // Enter, or a click on the node that is already selected: follow the pane's
  // link, look at its screenshot closely, or step into a folder.
  function open(n) {
    // A pane that is still fading in is shown at once, so a quick Enter is not lost.
    clearTimeout(swapT);
    paneHost.classList.remove('swap');
    showPane(n);
    const pane = paneOf[n.dataset.id];
    const link = pane && pane.querySelector('.pane-link');
    const pic = pane && pane.querySelector('.shot-trigger');
    if (link) {
      const el = document.getElementById(link.hash.slice(1));
      if (el) {
        el.scrollIntoView({ behavior: reduced ? 'auto' : 'smooth', block: 'start' });
        // Move focus with the view, so the next Tab reaches the section's own links.
        el.tabIndex = -1;
        el.focus({ preventScroll: true });
      }
    } else if (pic) pic.click();
    else { const kid = children(n.dataset.id)[0]; if (kid) select(kid); }
  }

  // ── scroll steps: while the explorer is pinned, the page scroll walks the map ──
  // The track is one step tall per stop (the root, then every feature). Scrolling
  // across a step selects its node. Selecting a node any other way moves the page
  // to that node's step; the explorer is pinned, so that move is not visible.
  const stops = [byId.root].concat(nodes.filter(isLeaf));
  let fromScroll = false, lastStop = 0, jumping = 0, booting = false;
  root.style.setProperty('--stops', stops.length);
  function stopOf(n) {
    let i = stops.indexOf(n);
    if (i < 0 && isFolder(n)) { const kid = children(n.dataset.id)[0]; i = stops.indexOf(kid); }
    return i < 0 ? stops.length - 1 : i;
  }
  function range() { return Math.max(0, track.offsetHeight - explorer.offsetHeight); }
  function trackTop() { return track.getBoundingClientRect().top + scrollY - (header ? header.offsetHeight : 0); }
  function stopTop(i) { return trackTop() + (i + 0.5) * range() / stops.length; }
  function pinned() { const s = scrollY - trackTop(); return root.classList.contains('pin') && s >= 0 && s <= range(); }
  function syncScroll(n, always, smooth) {
    if (!root.classList.contains('pin')) {
      if (always) scrollTo({ top: trackTop(), behavior: smooth ? 'smooth' : 'auto' });
      return;
    }
    if (!always && !pinned()) return;
    lastStop = stopOf(n);
    if (smooth) { clearTimeout(jumping); jumping = setTimeout(() => { jumping = 0; }, 1200); }
    scrollTo({ top: stopTop(lastStop), behavior: smooth ? 'smooth' : 'instant' });
  }
  window.addEventListener('scrollend', () => { clearTimeout(jumping); jumping = 0; });
  function stepFromScroll() {
    if (!root.classList.contains('pin') || !range()) return;
    const s = scrollY - trackTop();
    const i = Math.max(0, Math.min(stops.length - 1, Math.floor(s / range() * stops.length)));
    if (i === lastStop) return;
    lastStop = i;
    if (jumping || booting) return;
    stopTour();
    fromScroll = true;
    select(stops[i]);
    fromScroll = false;
  }

  function goMap() {
    syncScroll(current, true, !reduced);
    graph.focus({ preventScroll: true });
  }

  // ── pointer: hover reads, click opens, drag pans, pinch zooms ──
  let drag = null, dragged = false;
  nodes.forEach((n) => {
    n.addEventListener('click', (e) => {
      e.preventDefault();
      if (dragged) return;
      // Focus the map first: opening a screenshot then moves focus into the viewer.
      graph.focus({ preventScroll: true });
      if (current === n) open(n); else select(n);
    });
    // Only a real pointer move counts; a node that scrolls under a resting cursor does not.
    n.addEventListener('mouseenter', () => {
      if (root.dataset.input !== 'pointer' || drag || Date.now() - lastMove > 250) return;
      stopTour();
      select(n);
    });
  });
  graph.addEventListener('pointerdown', (e) => {
    if (e.button !== 0 || e.target.closest('button')) return;
    if (e.pointerType === 'touch') return; // a finger scrolls the page
    drag = { id: e.pointerId, x: e.clientX, y: e.clientY, vx: view.x, vy: view.y };
    dragged = false;
  });
  window.addEventListener('pointermove', (e) => {
    if (!drag || e.pointerId !== drag.id) return;
    const dx = e.clientX - drag.x, dy = e.clientY - drag.y;
    if (!dragged && Math.abs(dx) + Math.abs(dy) < 5) return;
    if (!dragged) { dragged = true; graph.classList.add('dragging'); }
    view.x = drag.vx + dx;
    view.y = drag.vy + dy;
    userMoved = true;
    applyView(false);
  });
  function endDrag() {
    if (!drag) return;
    drag = null;
    graph.classList.remove('dragging');
    setTimeout(() => { dragged = false; }, 0);
  }
  window.addEventListener('pointerup', endDrag);
  window.addEventListener('pointercancel', endDrag);
  // A plain wheel keeps scrolling the page; a pinch (ctrl+wheel) zooms the map.
  graph.addEventListener('wheel', (e) => {
    if (!e.ctrlKey) return;
    e.preventDefault();
    const r = graph.getBoundingClientRect();
    zoomAt(Math.exp(-e.deltaY * 0.01), e.clientX - r.left, e.clientY - r.top, false);
  }, { passive: false });

  paneHost.addEventListener('click', (e) => {
    const row = e.target.closest('[data-goto]');
    const link = e.target.closest('.pane-link');
    if (row) { e.preventDefault(); stopTour(); select(byId[row.dataset.goto]); graph.focus({ preventScroll: true }); }
    else if (link) { e.preventDefault(); open(current); }
  });

  // ── keys ──
  function key(e) {
    const k = e.key, cx = graph.clientWidth / 2, cy = graph.clientHeight / 2;
    let next = null;
    if (k === '=' || k === '+') zoomAt(1.2, cx, cy, true);
    else if (k === '-' || k === '−') zoomAt(1 / 1.2, cx, cy, true);
    else if (k === '0') fit(true);
    else if (k === 'Enter') open(current);
    else if (k === 'ArrowLeft') next = parentOf(current);
    else if (k === 'ArrowRight') next = byId[lastChild[current.dataset.id]] || children(current.dataset.id)[0];
    else if (k === 'ArrowDown' || k === 'ArrowUp') {
      const sib = children(current.dataset.parent || '');
      const i = sib.indexOf(current) + (k === 'ArrowDown' ? 1 : -1);
      next = sib[Math.max(0, Math.min(sib.length - 1, i))];
    } else return false;
    if (next) select(next);
    e.preventDefault();
    return true;
  }
  graph.addEventListener('keydown', (e) => {
    if (e.metaKey || e.ctrlKey || e.altKey || e.target.closest('button')) return;
    stopTour();
    key(e);
  });
  document.addEventListener('keydown', (e) => {
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey) return;
    const a = document.activeElement;
    if (a && a.matches('input, textarea, select, [contenteditable="true"]')) return;
    if (document.querySelector('.overlay:not([hidden])')) return;
    if (e.key === 'm' || e.key === 'M') {
      e.preventDefault();
      stopTour();
      goMap();
      const cap = document.querySelector('kbd[data-key="m"]');
      if (cap) { cap.classList.add('hit'); setTimeout(() => cap.classList.remove('hit'), 160); }
      return;
    }
    // From the top of the page, ← and → step straight into the map.
    if (a && a !== document.body) return;
    if (e.key !== 'ArrowRight' && e.key !== 'ArrowLeft') return;
    if (!seen()) return;
    stopTour();
    graph.focus({ preventScroll: true });
    key(e);
  });
  if (chip) chip.addEventListener('click', () => { stopTour(); goMap(); });

  // ── pin: scrolling grows the explorer to the full window, then it stays while you browse ──
  const pinMQ = matchMedia('(min-width: 901px) and (min-height: 620px) and (prefers-reduced-motion: no-preference)');
  let pinQueued = false;
  function pinNow() {
    pinQueued = false;
    const hh = header ? header.offsetHeight : 0;
    root.style.setProperty('--hh', hh + 'px');
    root.style.setProperty('--vw', root.clientWidth + 'px');
    root.classList.toggle('pin', pinMQ.matches);
    let p = 0;
    if (pinMQ.matches) {
      const top = track.getBoundingClientRect().top - hh, start = top + scrollY;
      p = start > 0 ? Math.max(0, Math.min(1, 1 - top / start)) : 1;
      p = p * p * (3 - 2 * p);
    }
    explorer.style.setProperty('--p', p.toFixed(4));
    stepFromScroll();
    if (seen() !== wasSeen) arm();
  }
  function queuePin() { if (!pinQueued) { pinQueued = true; requestAnimationFrame(pinNow); } }
  window.addEventListener('scroll', queuePin, { passive: true });
  window.addEventListener('resize', queuePin);

  // ── tour: with no input, walk through every feature; any real input stops it ──
  const tourBtn = document.getElementById('tour-toggle');
  const tourLabel = document.getElementById('tour-label');
  const tourBar = document.getElementById('tour-bar');
  const tour = nodes.filter(isLeaf);
  const STEP = 5200;
  let touring = !reduced, wasSeen = false, tourT = 0, waited = 0;
  function seen() {
    const r = explorer.getBoundingClientRect(), vh = innerHeight;
    return !document.hidden && Math.min(r.bottom, vh) - Math.max(r.top, 0) > vh * 0.4;
  }
  function bar(run) {
    tourBar.classList.remove('run');
    if (!run) return;
    tourBar.getBoundingClientRect();
    tourBar.classList.add('run');
  }
  // One timer, re-armed whenever the tour starts or stops or the map enters the view,
  // so the progress bar and the step always agree.
  function arm() {
    clearInterval(tourT);
    wasSeen = seen();
    playClips();
    const run = touring && wasSeen;
    // A screen reader hears pane changes the visitor makes, not the ones the tour makes.
    paneHost.setAttribute('aria-live', touring ? 'off' : 'polite');
    bar(run);
    if (!run) return;
    tourT = setInterval(() => {
      // Never change the pane under an open dialog or under a focused control.
      if (root.classList.contains('zooming') || document.querySelector('.overlay:not([hidden])')) return;
      if (paneHost.contains(document.activeElement)) return;
      // Let a clip play through once before moving on (at most two extra steps).
      const fig = clipFig(), clip = fig && clipOf.get(fig);
      if (clip && !clip.paused && !clip.dataset.played && waited < 2) { waited += 1; bar(true); return; }
      waited = 0;
      select(tour[(tour.indexOf(current) + 1) % tour.length]);
      bar(true);
    }, STEP);
  }
  function setTour(on) {
    touring = on;
    tourBtn.setAttribute('aria-pressed', on ? 'true' : 'false');
    tourLabel.textContent = on ? 'Pause tour' : 'Play tour';
    arm();
  }
  function stopTour() { if (touring) setTour(false); }
  tourBtn.hidden = false;
  tourBtn.addEventListener('click', () => setTour(!touring));
  graph.addEventListener('pointerdown', (e) => { if (!e.target.closest('.tour-toggle')) stopTour(); }, true);
  paneHost.addEventListener('pointerdown', stopTour, true);
  paneHost.addEventListener('focusin', stopTour);
  // Turning on "reduce motion" while the page is open stops the tour.
  matchMedia('(prefers-reduced-motion: reduce)').addEventListener('change', (e) => { if (e.matches) stopTour(); });
  document.addEventListener('visibilitychange', arm);

  // The chip shows only when the map is out of view and the footer is not in view.
  if (chip && 'IntersectionObserver' in window) {
    const footer = document.querySelector('.site-footer');
    let mapIn = true, footIn = false;
    const io = new IntersectionObserver((entries) => {
      entries.forEach((en) => { if (en.target === track) mapIn = en.isIntersecting; else footIn = en.isIntersecting; });
      chip.hidden = mapIn || footIn;
    }, { threshold: 0.02 });
    io.observe(track);
    if (footer) io.observe(footer);
  }

  // ── links to a pane, from the header, the palette, or the address bar ──
  function show(id) {
    const pane = document.getElementById(id);
    const n = pane && pane.dataset.pane && byId[pane.dataset.pane];
    if (!n) return false;
    stopTour();
    select(n);
    goMap();
    return true;
  }
  window.rmdvMap = { show };

  // ── start ──
  if ('ResizeObserver' in window) new ResizeObserver(() => { draw(); if (!userMoved) fit(false); }).observe(graph);
  showFolder(folder);
  const fromHash = location.hash && document.getElementById(location.hash.slice(1));
  const first = (fromHash && fromHash.dataset.pane && byId[fromHash.dataset.pane]) || current;
  if (first !== current) touring = false;
  select(first, true);
  fit(false);
  if (!reduced) { stage.classList.add('intro'); setTimeout(() => stage.classList.remove('intro'), 1400); }
  window.addEventListener('load', () => { draw(); if (!userMoved) fit(false); pinNow(); });
  if (first !== byId.root) {
    // A link to a pane: the browser also scrolls to the anchor by itself, at a time of
    // its own. Hold the selection for a moment, then put the page at that node's step.
    booting = true;
    const land = () => { syncScroll(first, true, false); graph.focus({ preventScroll: true }); };
    window.addEventListener('load', land);
    setTimeout(() => { land(); booting = false; }, 900);
  }
  pinNow();
  setTour(touring);
})();
