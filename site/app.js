// rmdv.mclee.dev — website keyboard layer; app bindings remain documentation.
(function () {
  'use strict';

  const mac = /Mac|iP(hone|ad|od)/.test(navigator.platform);
  const $ = (s) => document.querySelector(s);
  const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;

  // Non-mac: show Ctrl instead of ⌘ on every keycap marked data-mod.
  if (!mac) {
    document.querySelectorAll('kbd[data-mod]').forEach((k) => {
      if (k.textContent === '⌘') k.textContent = 'Ctrl';
    });
  }

  // ── theme ──────────────────────────────────────────────
  function setTheme(t) {
    document.documentElement.dataset.theme = t;
    localStorage.setItem('rmdv-theme', t);
  }
  function toggleTheme() {
    const next = document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark';
    // View Transition crossfade where supported — a snap, not a lerp.
    if (document.startViewTransition && !reduced) {
      document.startViewTransition(() => setTheme(next));
    } else {
      setTheme(next);
    }
  }

  // ── keycap echo: pressing a real key depresses its keycap ──
  function echo(ch) {
    document.querySelectorAll('kbd[data-key]').forEach((k) => {
      if (k.dataset.key !== ch) return;
      k.classList.add('hit');
      setTimeout(() => k.classList.remove('hit'), 160);
    });
  }

  const themeToggle = $('#theme-toggle');
  if (themeToggle) themeToggle.addEventListener('click', toggleTheme);

  // ── in-page links ──────────────────────────────────────
  // A link to a node of the map (map.js) selects that node; any other target
  // glides into view. j/k stays instant (CSS scroll-behavior is auto).
  function goTo(id) {
    if (window.rmdvMap && window.rmdvMap.show(id)) return true;
    const el = document.getElementById(id);
    if (!el) return false;
    el.scrollIntoView({ behavior: reduced ? 'auto' : 'smooth', block: 'start' });
    return true;
  }
  document.querySelectorAll('.top-nav a[href^="#"], .hero a[href^="#"]').forEach((a) =>
    a.addEventListener('click', (e) => {
      if (!goTo(a.hash.slice(1))) return;
      e.preventDefault();
      history.replaceState(null, '', a.hash);
    })
  );

  // ── resolve real download URLs from the latest release ─
  // Progressive enhancement: buttons already link to the releases page, so
  // this is deferred until the visitor scrolls to Install or interacts. The
  // GitHub API rate-limits unauthenticated callers (a 403 the browser logs as
  // a console error); firing lazily keeps it off the initial page load.
  let releasesResolved = false;
  function resolveReleases() {
    if (releasesResolved) return;
    releasesResolved = true;
    fetch('https://api.github.com/repos/minchenlee/rmdv/releases/latest',
      typeof AbortSignal.timeout === 'function' ? { signal: AbortSignal.timeout(5000) } : {})
      .then((r) => (r.ok ? r.json() : null))
      .then((rel) => {
        if (!rel || !rel.assets) return;
        document.querySelectorAll('[data-asset]').forEach((a) => {
          const suffix = a.dataset.asset;
          const hit = rel.assets.find((as) => as.name.endsWith(suffix));
          if (hit) a.href = hit.browser_download_url;
        });
        // The primary button keeps href="#install" (Apple Silicon and Intel
        // builds live there). Only refresh the static version next to it.
        const version = $('#dl-version');
        if (version && rel.tag_name) version.textContent = rel.tag_name;
      })
      .catch(() => {});
  }

  const installSection = document.getElementById('install');
  if ('IntersectionObserver' in window && installSection) {
    const ro = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting)) { resolveReleases(); ro.disconnect(); }
    });
    ro.observe(installSection);
  } else {
    resolveReleases();
  }
  ['pointerdown', 'keydown', 'focusin'].forEach((ev) =>
    window.addEventListener(ev, resolveReleases, { once: true, passive: true })
  );

  // ── overlays ───────────────────────────────────────────
  const palette = $('#palette');
  const cheat = $('#cheat');
  const input = $('#palette-input');
  const list = $('#palette-list');
  let lastFocus = null;

  const status = $('#sr-status');

  function openOverlay(el) {
    closeOverlays();
    lastFocus = document.activeElement;
    el.hidden = false;
    if (el === palette) {
      input.value = '';
      render('');
      input.focus();
    } else {
      el.querySelector('.panel').focus({ preventScroll: true });
      status.textContent = 'Keyboard shortcuts dialog opened';
    }
  }
  function closeOverlays() {
    const was = !palette.hidden || !cheat.hidden;
    palette.hidden = true;
    cheat.hidden = true;
    if (was) {
      status.textContent = '';
      if (lastFocus) lastFocus.focus({ preventScroll: true });
    }
    return was;
  }
  [palette, cheat].forEach((ov) =>
    ov.addEventListener('mousedown', (e) => { if (e.target === ov) closeOverlays(); })
  );

  // ── command palette ────────────────────────────────────
  const sections = [...document.querySelectorAll('section[id], footer')].map((s) => ({
    label: 'Go to: ' + (s.querySelector('h2')?.textContent.replace('##', '').trim() || 'Footer'),
    hint: '',
    run: () => s.scrollIntoView({ behavior: reduced ? 'auto' : 'smooth', block: 'start' }),
  }));
  // One command per node of the map.
  const features = [...document.querySelectorAll('.pane[id]')].map((p) => ({
    label: 'Show: ' + p.querySelector('h3').textContent.trim(),
    hint: '',
    run: () => goTo(p.id),
  }));
  const commands = [
    { label: 'Toggle theme', hint: 't', run: toggleTheme },
    { label: 'Go to top', hint: 'g', run: () => window.scrollTo({ top: 0 }) },
    ...sections,
    ...features,
    { label: 'Download latest release', hint: '', run: () => { location.href = $('#dl-primary').href; } },
    { label: 'Open GitHub repository', hint: '', run: () => { location.href = 'https://github.com/minchenlee/rmdv'; } },
    { label: 'View releases / changelog', hint: '', run: () => { location.href = 'https://github.com/minchenlee/rmdv/releases'; } },
    { label: 'Copy: cargo build --release', hint: '', run: () => navigator.clipboard?.writeText('git clone https://github.com/minchenlee/rmdv && cd rmdv && cargo build --release') },
    { label: 'Keyboard shortcuts', hint: mac ? '⌘/' : 'Ctrl+/', run: () => openOverlay(cheat) },
  ];

  let filtered = commands;
  let sel = 0;

  // Subsequence fuzzy match, the same feel as the app's ⌘P.
  function fuzzy(q, s) {
    q = q.toLowerCase(); s = s.toLowerCase();
    let i = 0;
    for (const ch of s) if (ch === q[i]) i++;
    return i === q.length;
  }

  function render(q) {
    filtered = q ? commands.filter((c) => fuzzy(q, c.label)) : commands;
    sel = Math.min(sel, Math.max(0, filtered.length - 1));
    list.innerHTML = '';
    if (!filtered.length) {
      const li = document.createElement('li');
      li.className = 'empty';
      li.textContent = 'No matching commands';
      list.appendChild(li);
      return;
    }
    filtered.forEach((c, i) => {
      const li = document.createElement('li');
      li.id = 'cmd-' + i;
      li.setAttribute('role', 'option');
      if (i === sel) li.className = 'sel';
      const name = document.createElement('span');
      name.textContent = c.label;
      li.appendChild(name);
      if (c.hint) {
        const k = document.createElement('span');
        k.className = 'pk';
        k.textContent = c.hint;
        li.appendChild(k);
      }
      li.addEventListener('mousemove', () => { sel = i; paint(); });
      li.addEventListener('click', () => { closeOverlays(); c.run(); });
      list.appendChild(li);
    });
    status.textContent = filtered.length + (filtered.length === 1 ? ' command' : ' commands');
    paint();
  }
  function paint() {
    [...list.children].forEach((li, i) => {
      li.classList.toggle('sel', i === sel);
      li.setAttribute('aria-selected', i === sel ? 'true' : 'false');
    });
    const cur = list.children[sel];
    input.setAttribute('aria-activedescendant', cur ? cur.id : '');
    cur?.scrollIntoView({ block: 'nearest' });
  }

  input.addEventListener('input', () => { sel = 0; render(input.value); });
  input.addEventListener('keydown', (e) => {
    if (e.key === 'ArrowDown' || (e.ctrlKey && e.key === 'n')) {
      sel = (sel + 1) % filtered.length; paint(); e.preventDefault();
    } else if (e.key === 'ArrowUp' || (e.ctrlKey && e.key === 'p')) {
      sel = (sel - 1 + filtered.length) % filtered.length; paint(); e.preventDefault();
    } else if (e.key === 'Enter') {
      const c = filtered[sel];
      if (c) { closeOverlays(); c.run(); }
      e.preventDefault();
    }
  });

  // ── global keys ────────────────────────────────────────
  const SCROLL = 90;
  document.addEventListener('keydown', (e) => {
    // Shadow-DOM controls can handle a key before it reaches this document
    // listener. Do not let a handled event trigger a second page shortcut.
    if (e.defaultPrevented) return;

    const mod = mac ? e.metaKey : e.ctrlKey;
    const typing = document.activeElement?.matches(
      'input, textarea, select, [contenteditable="true"]'
    );

    // Browsers such as Firefox reserve ⌘⇧P / Ctrl⇧P before a page can receive
    // it. Plain p is reliable and follows the website's j/k/g/G/t key model.
    const paletteKey = !e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey
      && e.key === 'p' && !typing;
    if (paletteKey) {
      e.preventDefault();
      if (palette.hidden) openOverlay(palette);
      echo('p');
      return;
    }

    // ⌘/ (Ctrl+/ elsewhere) — same shortcut as rmdv's native help sheet.
    const shortcutsKey = mod && !e.shiftKey && e.key === '/';
    if (shortcutsKey) {
      e.preventDefault();
      cheat.hidden ? openOverlay(cheat) : closeOverlays();
      echo('/');
      return;
    }

    if (e.key === 'Escape') {
      if (closeOverlays()) e.preventDefault();
      return;
    }

    // App shortcuts shown in the controls table are documentation only. The
    // website does not capture them or override browser/system behavior.
    if (!palette.hidden || !cheat.hidden) return;
    const inControl = document.activeElement?.matches(
      'input, textarea, select, button, summary, a, [contenteditable="true"]'
    );

    // Everything below: plain keys only — never steal native keyboard behavior
    // from an interactive control (in particular, Space toggles a FAQ summary).
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    if (inControl) return;

    switch (e.key) {
      case 'j': window.scrollBy({ top: SCROLL }); echo('j'); break;
      case 'k': window.scrollBy({ top: -SCROLL }); echo('k'); break;
      case 'g': window.scrollTo({ top: 0 }); echo('g'); break;
      case 'G': window.scrollTo({ top: document.body.scrollHeight }); echo('G'); break;
      case ' ':
        window.scrollBy({ top: (e.shiftKey ? -1 : 1) * innerHeight * 0.85 });
        e.preventDefault();
        break;
      case 't': toggleTheme(); echo('t'); break;
      default: return;
    }
  });

  const paletteHint = $('#palette-hint');
  if (paletteHint) paletteHint.addEventListener('click', () => openOverlay(palette));

  // ── screenshot viewer ──────────────────────────────────
  // The picture grows out of its place. The wheel (or a pinch) zooms at the
  // cursor, a drag pans, and the page behind is blurred and does not scroll.
  const zoom = $('#zoom');
  if (zoom) {
    const zi = $('#zoom-img');
    const zv = $('#zoom-video');
    const zoomClose = $('#zoom-close');
    let src = null, trigger = null, back = null, base = null, maxS = 4, open = false, hideT = 0;
    let pos = { x: 0, y: 0, s: 1 };

    // The drawn area of an <img>, without the bands that object-fit: contain leaves.
    function drawn(img) {
      const r = img.getBoundingClientRect();
      const nw = img.videoWidth || img.naturalWidth || img.width, nh = img.videoHeight || img.naturalHeight || img.height;
      let w = r.width, h = w * nh / nw;
      if (h > r.height + 1) { h = r.height; w = h * nw / nh; }
      const top = getComputedStyle(img).objectPosition.endsWith(' 0%') ? r.top : r.top + (r.height - h) / 2;
      return { x: r.left + (r.width - w) / 2, y: top, w, h, ratio: nw / nh };
    }
    function fitRect(ratio) {
      const vw = innerWidth, vh = innerHeight, pad = vw < 620 ? 8 : 40;
      const w = Math.min(vw - pad * 2, (vh - pad * 2) * ratio);
      return { x: (vw - w) / 2, y: (vh - w / ratio) / 2, w, h: w / ratio };
    }
    function apply(anim) {
      zi.classList.toggle('anim', !!anim && !reduced);
      zi.style.transform = `translate(${pos.x}px,${pos.y}px) scale(${pos.s})`;
      // A playing clip rides on top of the picture with the same transform.
      if (zv && !zv.hidden) { zv.classList.toggle('anim', !!anim && !reduced); zv.style.transform = zi.style.transform; }
    }
    function clamp() {
      const w = base.w * pos.s, h = base.h * pos.s;
      pos.x = w <= innerWidth ? (innerWidth - w) / 2 : Math.min(40, Math.max(innerWidth - w - 40, pos.x));
      pos.y = h <= innerHeight ? (innerHeight - h) / 2 : Math.min(40, Math.max(innerHeight - h - 40, pos.y));
    }
    function zoomAt(f, cx, cy, anim) {
      const s = Math.max(1, Math.min(maxS, pos.s * f)), k = s / pos.s;
      pos = { x: cx - (cx - pos.x) * k, y: cy - (cy - pos.y) * k, s };
      clamp(); apply(anim);
    }
    function reset(anim) { pos = { x: base.x, y: base.y, s: 1 }; apply(anim); }
    function toSource() { const d = drawn(src); pos = { x: d.x, y: d.y, s: d.w / base.w }; }

    function openZoom(btn) {
      // Each trigger holds one picture, or a dark and a light one; take the visible one.
      const img = [...btn.querySelectorAll('img')].find((i) => i.offsetParent !== null);
      if (!img || open) return;
      const clip = zv && btn.querySelector('video.shot-clip.ready');
      clearTimeout(hideT);
      open = true; src = clip || img; trigger = btn;
      // Focus returns to where it was: the thumbnail, or the map when Enter opened the viewer.
      back = document.activeElement && document.activeElement !== document.body ? document.activeElement : btn;
      const d = drawn(src);
      base = fitRect(d.ratio);
      maxS = Math.max(2.5, Math.min(5, ((src.videoWidth || img.naturalWidth) * 2) / base.w));
      zi.src = img.currentSrc || img.src;
      zi.alt = img.alt;
      zi.style.width = base.w + 'px';
      zi.style.height = base.h + 'px';
      const full = zi.src.replace('-1x.webp', '.webp');
      if (clip) {
        zv.src = clip.currentSrc;
        zv.currentTime = clip.currentTime;
        zv.style.width = base.w + 'px';
        zv.style.height = base.h + 'px';
        zv.hidden = false;
        zv.play().catch(() => {});
      } else if (full !== zi.src) {
        const hi = new Image();
        hi.onload = () => { if (open && src === img) zi.src = full; };
        hi.src = full;
      }
      zoom.hidden = false;
      document.documentElement.classList.add('zooming');
      toSource(); apply(false);
      src.classList.add('zoom-src');
      zoom.getBoundingClientRect();
      requestAnimationFrame(() => { zoom.classList.add('in'); reset(true); });
      zoomClose.focus({ preventScroll: true });
    }
    function closeZoom() {
      if (!open) return;
      open = false;
      zoom.classList.remove('in');
      toSource(); apply(true);
      const s = src, t = back && back.isConnected ? back : trigger;
      // Fixed timeout (not transitionend), so an interrupted transition cannot leave it open.
      hideT = setTimeout(() => {
        zoom.hidden = true;
        document.documentElement.classList.remove('zooming');
        s.classList.remove('zoom-src');
        if (zv && !zv.hidden) { zv.pause(); zv.hidden = true; zv.removeAttribute('src'); zv.load(); }
        if (t && t.focus) t.focus({ preventScroll: true });
      }, reduced ? 0 : 340);
    }

    document.addEventListener('click', (e) => {
      const btn = e.target.closest && e.target.closest('.shot-trigger');
      if (btn) openZoom(btn);
    });
    zoom.addEventListener('wheel', (e) => {
      e.preventDefault();
      if (open) zoomAt(Math.exp(-e.deltaY * (e.ctrlKey ? 0.012 : 0.0028)), e.clientX, e.clientY, false);
    }, { passive: false });
    zoom.addEventListener('click', (e) => { if (e.target === zoom) closeZoom(); });
    zoomClose.addEventListener('click', closeZoom);
    zi.addEventListener('dblclick', (e) => {
      if (pos.s > 1.05) reset(true); else zoomAt(2.2, e.clientX, e.clientY, true);
    });

    let drag = null;
    zi.addEventListener('pointerdown', (e) => {
      if (e.button !== 0) return;
      drag = { id: e.pointerId, x: e.clientX, y: e.clientY, px: pos.x, py: pos.y };
      zi.setPointerCapture(e.pointerId);
      zi.classList.add('grab');
    });
    zi.addEventListener('pointermove', (e) => {
      if (!drag || e.pointerId !== drag.id) return;
      pos.x = drag.px + e.clientX - drag.x;
      pos.y = drag.py + e.clientY - drag.y;
      clamp(); apply(false);
    });
    const drop = () => { drag = null; zi.classList.remove('grab'); };
    zi.addEventListener('pointerup', drop);
    zi.addEventListener('pointercancel', drop);

    // While the viewer is open it owns the keyboard, so the page behind does not scroll or react.
    window.addEventListener('keydown', (e) => {
      if (!open) return;
      // The shortcut sheet would open under the viewer; keep it closed until the viewer is.
      if ((e.metaKey || e.ctrlKey) && e.key === '/') { e.preventDefault(); e.stopImmediatePropagation(); return; }
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      const cx = innerWidth / 2, cy = innerHeight / 2;
      const pan = { ArrowLeft: [80, 0], ArrowRight: [-80, 0], ArrowUp: [0, 80], ArrowDown: [0, -80] }[e.key];
      if (pan) { pos.x += pan[0]; pos.y += pan[1]; clamp(); apply(true); }
      if (pan) { /* handled above */ }
      else if (e.key === 'Escape') closeZoom();
      else if (e.key === '=' || e.key === '+') zoomAt(1.4, cx, cy, true);
      else if (e.key === '-' || e.key === '−') zoomAt(1 / 1.4, cx, cy, true);
      else if (e.key === '0') reset(true);
      else if ((e.key === 'Enter' || e.key === ' ') && document.activeElement === zoomClose) closeZoom();
      e.preventDefault();
      e.stopImmediatePropagation();
    }, true);
    window.addEventListener('resize', closeZoom);
  }

})();
