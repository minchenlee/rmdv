// rmdv.mclee.dev — website keyboard layer; app bindings remain documentation.
(function () {
  'use strict';

  const mac = /Mac|iP(hone|ad|od)/.test(navigator.platform);
  const $ = (s) => document.querySelector(s);
  const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;

  // Non-mac: show Ctrl and Alt instead of ⌘ and ⌥ on every keycap marked data-mod.
  if (!mac) {
    document.querySelectorAll('kbd[data-mod]').forEach((k) => {
      if (k.textContent === '⌘') k.textContent = 'Ctrl';
      if (k.textContent === '⌥') k.textContent = 'Alt';
    });
    document.querySelectorAll('[data-modtext]').forEach((t) => {
      t.textContent = t.textContent.replace('⌘', 'Ctrl+').replace('⇧', 'Shift+');
    });
  }

  const zh = document.documentElement.lang.startsWith('zh');
  const say = (en, tw) => (zh ? tw : en);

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

  // ── scrollspy: highlight the section under the cursor ──
  const navLinks = [...document.querySelectorAll('.top-nav a[href^="#"]')];
  const spied = navLinks
    .map((a) => document.getElementById(a.hash.slice(1)))
    .filter(Boolean);
  if ('IntersectionObserver' in window && spied.length) {
    const spy = new IntersectionObserver((entries) => {
      entries.forEach((e) => {
        navLinks.forEach((a) => {
          if (a.hash === '#' + e.target.id) a.classList.toggle('active', e.isIntersecting);
        });
      });
    }, { rootMargin: '-30% 0px -60% 0px' });
    spied.forEach((s) => spy.observe(s));
  }

  // Nav clicks glide; j/k stays instant (CSS scroll-behavior is auto).
  navLinks.forEach((a) =>
    a.addEventListener('click', (e) => {
      const el = document.getElementById(a.hash.slice(1));
      if (!el) return;
      e.preventDefault();
      el.scrollIntoView({ behavior: reduced ? 'auto' : 'smooth', block: 'start' });
      history.replaceState(null, '', a.hash);
    })
  );

  // ── download: pick this visitor's build ────────────────
  // Every link in the page already works without JavaScript. This points the
  // main button at the right file and moves that system to the top of Install.
  const primary = $('#dl-primary');
  const note = $('#dl-note');
  const ua = navigator.userAgent;
  const phone = /Android|iP(hone|ad|od)/.test(ua) || (mac && navigator.maxTouchPoints > 1);
  const os = phone ? null : mac ? 'mac' : /Win/.test(ua) ? 'windows' : /Linux|X11/.test(ua) ? 'linux' : null;
  const assets = { mac: 'aarch64.dmg', 'mac-intel': 'x86_64.dmg', windows: 'x64-setup.exe', linux: 'x86_64.AppImage' };

  function offer(build) {
    const link = document.querySelector(`[data-asset="${assets[build]}"]`);
    if (!link) return;
    primary.textContent = primary.dataset[os];
    primary.href = link.href;
    primary.dataset.asset = assets[build];
    note.textContent = note.dataset[build === 'mac-intel' ? 'macIntel' : build];
  }
  if (os && primary) {
    offer(os);
    const row = document.querySelector(`.install-row[data-os="${os}"]`);
    row.classList.add('yours');
    row.parentElement.prepend(row);
    // Safari and Firefox do not say which chip a Mac has; Chromium browsers do.
    // While the chip is unknown, the Intel build is offered beside the button.
    if (os === 'mac') {
      const chipUnknown = () => { $('#dl-intel').hidden = false; };
      const hints = navigator.userAgentData?.getHighEntropyValues?.(['architecture']);
      if (!hints) chipUnknown();
      else hints.then((v) => {
        if (v.architecture === 'x86') offer('mac-intel');
        else if (v.architecture !== 'arm') chipUnknown();
      }).catch(chipUnknown);
    }
  }

  // The links name the release this page was written for. Ask GitHub for a
  // newer one only once the visitor interacts or reaches Install: the API
  // rate-limits anonymous callers, and a refusal must not cost a page load.
  let releasesResolved = false;
  function resolveReleases() {
    if (releasesResolved || !document.querySelector('[data-asset]')) return;
    releasesResolved = true;
    fetch('https://api.github.com/repos/minchenlee/rmdv/releases/latest',
      typeof AbortSignal.timeout === 'function' ? { signal: AbortSignal.timeout(5000) } : {})
      .then((r) => (r.ok ? r.json() : null))
      .then((rel) => {
        if (!rel || !rel.assets) return;
        document.querySelectorAll('[data-asset]').forEach((a) => {
          const hit = rel.assets.find((as) => as.name.endsWith(a.dataset.asset));
          if (hit) a.href = hit.browser_download_url;
        });
        if (rel.tag_name) {
          document.querySelectorAll('[data-version]').forEach((v) => { v.textContent = rel.tag_name; });
        }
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

  // ── copy buttons ───────────────────────────────────────
  document.querySelectorAll('.copy').forEach((b) => {
    const label = b.textContent;
    b.addEventListener('click', () => {
      const text = b.parentElement.querySelector('code').textContent;
      navigator.clipboard?.writeText(text).then(() => {
        b.textContent = b.dataset.done;
        $('#sr-status').textContent = b.dataset.done;
        setTimeout(() => { b.textContent = label; }, 1600);
      }).catch(() => {});
    });
  });

  // ── the recording ──────────────────────────────────────
  // The poster is an ordinary image. The video loads after it, plays only
  // while on screen, and never starts by itself under reduced motion or
  // data saving; the button and the steps still play it.
  const video = $('#tour-video');
  if (video) {
    const button = $('#tour-play');
    const steps = [...document.querySelectorAll('.tour-step')];
    const starts = steps.map((s) => Number(s.dataset.at));
    let wanted = !reduced && !navigator.connection?.saveData;
    let visible = false;

    const label = () => {
      button.classList.toggle('paused', video.paused);
      button.setAttribute('aria-label', video.paused ? button.dataset.play : button.dataset.pause);
    };
    // Cloudflare's static files ignore Range requests, and Chrome cannot jump to
    // a step in a video from such a server. So fetch the whole file, in the
    // first format this browser can decode, and play it from memory.
    let loaded;
    const load = () => loaded ??= (async () => {
      const source = [...video.querySelectorAll('source')].find((s) => video.canPlayType(s.type));
      const answer = await fetch(source.src);
      if (!answer.ok) throw new Error(`${answer.status}`);
      video.preload = 'auto';
      video.src = URL.createObjectURL(await answer.blob());
    })().catch(() => { loaded = undefined; });
    const play = async () => {
      await load();
      if (wanted && visible) await video.play().catch(() => {});
    };
    const paint = () => {
      const t = video.currentTime;
      steps.forEach((s, i) => {
        const end = starts[i + 1] ?? (video.duration || starts[i] + 1);
        s.querySelector('progress').value = Math.max(0, Math.min(1, (t - starts[i]) / (end - starts[i])));
      });
    };
    button.hidden = false;
    label();
    video.addEventListener('playing', () => { video.classList.add('on'); label(); });
    video.addEventListener('pause', label);
    video.addEventListener('timeupdate', paint);
    button.addEventListener('click', () => {
      wanted = video.paused;
      if (wanted) play(); else video.pause();
    });
    steps.forEach((s, i) => s.addEventListener('click', () => {
      wanted = true;
      const seek = () => { video.currentTime = starts[i] + 0.01; play(); };
      if (video.readyState >= 1) seek();
      else {
        video.addEventListener('loadedmetadata', seek, { once: true });
        load();
      }
    }));
    const watch = () => new IntersectionObserver(([e]) => {
      visible = e.isIntersecting;
      if (visible && wanted) play();
      else if (!visible) video.pause();
    }, { threshold: 0.25 }).observe(video);
    if (document.readyState === 'complete') watch();
    else window.addEventListener('load', watch, { once: true });
  }

  // ── theme gallery ──────────────────────────────────────
  const themeShot = $('#theme-shot');
  const themeButtons = [...document.querySelectorAll('.theme-picker button')];
  themeButtons.forEach((b) => b.addEventListener('click', () => {
    themeButtons.forEach((o) => o.setAttribute('aria-pressed', String(o === b)));
    // Decode first so the picture swaps without a blank frame.
    const next = new Image();
    next.src = `/assets/theme-${b.value}.webp`;
    next.decode().catch(() => {}).then(() => {
      if (b.getAttribute('aria-pressed') === 'true') themeShot.src = next.src;
    });
  }));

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
      status.textContent = say('Keyboard shortcuts dialog opened', '快捷鍵視窗已打開');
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
  const sections = [...document.querySelectorAll('section.chapter[id]')].map((s) => ({
    label: say('Go to: ', '前往：') + s.querySelector('h2').textContent.trim(),
    hint: '',
    run: () => s.scrollIntoView({ behavior: reduced ? 'auto' : 'smooth', block: 'start' }),
  }));
  const go = (url) => () => { location.href = url; };
  // On a documentation page: every other page.
  const docs = [...document.querySelectorAll('.docs-nav a')].map((a) => ({
    label: a.textContent, hint: '', run: go(a.href),
  }));
  const home = zh ? '/zh-tw/' : '/';
  const commands = [
    ...docs,
    { label: say('Switch light or dark', '切換深淺色'), hint: 't', run: toggleTheme },
    { label: say('Go to top', '回到最上面'), hint: 'g', run: () => window.scrollTo({ top: 0 }) },
    ...sections,
    { label: say('Download rmdv', '下載 rmdv'), hint: '', run: () => (primary ? primary.click() : go(home + '#install')()) },
    { label: say('Open the GitHub repository', '打開 GitHub'), hint: '', run: go('https://github.com/minchenlee/rmdv') },
    { label: say('Read the changelog', '看更新紀錄'), hint: '', run: go(home + 'changelog/') },
    { label: say('中文版', 'English version'), hint: '', run: go($('.top-nav .lang').href) },
    { label: say('Keyboard shortcuts', '快捷鍵'), hint: mac ? '⌘/' : 'Ctrl+/', run: () => openOverlay(cheat) },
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
      li.textContent = say('No matching commands', '沒有符合的指令');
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
    status.textContent = say(filtered.length + (filtered.length === 1 ? ' command' : ' commands'), filtered.length + ' 個指令');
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

  $('#theme-toggle')?.addEventListener('click', toggleTheme);
  const paletteHint = $('#palette-hint');
  if (paletteHint) paletteHint.addEventListener('click', () => openOverlay(palette));

  // ── image lightbox — click a screenshot to view full-size ──
  const lightbox = $('#lightbox');
  if (lightbox) {
    const lbImg = $('#lightbox-img');
    const stage = $('#lightbox-stage');
    const closeBtn = $('#lightbox-close');
    let lastFocus = null;

    function openLightbox(src, alt) {
      lastFocus = document.activeElement;
      lbImg.src = src;
      lbImg.alt = alt || '';
      stage.classList.remove('zoomed');
      lightbox.hidden = false;
      requestAnimationFrame(() => lightbox.classList.add('in'));
      closeBtn.focus();
    }

    function closeLightbox() {
      lightbox.classList.remove('in');
      const finish = () => {
        lightbox.hidden = true;
        lbImg.removeAttribute('src');
        stage.classList.remove('zoomed');
        if (lastFocus && lastFocus.focus) lastFocus.focus();
      };
      // Wait for the fade-out, then hide. Fixed timeout (not transitionend)
      // so an interrupted/absent transition can't leave it stuck open.
      if (reduced) finish();
      else setTimeout(finish, 180);
    }

    document.querySelectorAll('.shot-trigger').forEach((button) => {
      button.addEventListener('click', () => {
        // Of the light and dark pictures, open the one on screen, at 2x.
        const img = [...button.querySelectorAll('img')].find((i) => i.offsetParent);
        if (img) openLightbox(img.srcset.split(', ').pop().split(' ')[0], img.alt);
      });
    });

    // Click the image toggles native-size zoom; the stage scrolls when zoomed.
    lbImg.addEventListener('click', (e) => {
      e.stopPropagation();
      stage.classList.toggle('zoomed');
    });
    // Click anywhere off the image (backdrop / stage padding) closes.
    stage.addEventListener('click', closeLightbox);
    closeBtn.addEventListener('click', closeLightbox);
    document.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && !lightbox.hidden) { e.preventDefault(); closeLightbox(); }
    });
  }

})();
