/* rmdv landing: the laptop around the explorer, drawn with WebGL.
   The explorer is the screen. CSS tilts and scales it (style.css, ".pin .explorer");
   this file draws the body behind it with the same camera, so the two line up:
   perspective 1800px, tilt TILT·q, scale 1 − SHRINK·q, where q = 1 − scroll progress.
   The shape is modelled in code (a distance field), so there is no model file.
   Without WebGL the CSS-drawn laptop stays. */
(function () {
  'use strict';
  const root = document.documentElement;
  const track = document.getElementById('map-track');
  const explorer = document.getElementById('map');
  const header = document.querySelector('header.top');
  if (!track || !explorer) return;
  const TILT = 14 * Math.PI / 180, SHRINK = 0.61, DIST = 1800;

  const VERT = 'attribute vec2 a;void main(){gl_Position=vec4(a,0.,1.);}';
  const FRAG = `
precision highp float;
uniform vec2 uRes, uO, uS;
uniform float uDpr, uA, uK, uD, uFade, uDark;
const float BT = 14., BS = 14., BB = 18., T = 14., TB = 30.;
const float CB = 0.4695, SB = 0.8829;            // deck: 62 degrees forward of the lid plane

float rr(vec2 p, vec2 b, float r) { vec2 q = abs(p) - b + r; return length(max(q, 0.)) + min(max(q.x, q.y), 0.) - r; }
float ext(float d2, float dz, float e) { vec2 w = vec2(d2, dz) + e; return length(max(w, 0.)) + min(max(w.x, w.y), 0.) - e; }

float HW, DP;                                    // half width of the body, depth of the deck
vec3 deck(vec3 p) { vec2 q = p.yz - vec2(uS.y + BB + 4., -T * .5); return vec3(p.x, q.x * CB + q.y * SB, -q.x * SB + q.y * CB); }
vec2 wellHalf() { return vec2(.87 * HW, .25 * DP); }
vec2 wellC() { return vec2(0., .325 * DP); }
vec2 padHalf() { return vec2(.42 * HW, .175 * DP); }
vec2 padC() { return vec2(0., .775 * DP); }

vec2 map(vec3 p) {
  // lid
  float l2 = rr(p.xy - vec2(0., (uS.y + BB - BT) * .5), vec2(HW, (uS.y + BT + BB) * .5), 22.);
  vec2 r = vec2(ext(l2, abs(p.z + T * .5) - T * .5, 2.5), 1.);
  // deck, with the keyboard well and the thumb scoop cut out
  vec3 c = deck(p);
  float d2 = rr(c.xy - vec2(0., DP * .5 - 8.), vec2(HW, DP * .5), 24.);
  float dd = ext(d2, abs(c.z + TB * .5) - TB * .5, 5.);
  vec2 wc = c.xy - wellC(), wh = wellHalf();
  float w2 = rr(wc, wh, 9.);
  dd = max(dd, -max(w2, -(c.z + 3.2)));
  dd = max(dd, -max(rr(c.xy - vec2(0., DP - 8.), vec2(.17 * HW, 8.), 7.), -(c.z + 3.5)));
  if (dd < r.x) r = vec2(dd, 2.);
  // keys: 14 by 6
  vec2 cell = 2. * wh / vec2(14., 6.);
  vec2 g = wc + wh;
  vec2 id = clamp(floor(g / cell), vec2(0.), vec2(13., 5.));
  float dk = ext(rr(g - (id + .5) * cell, cell * .5 - 3.6, 5.), abs(c.z + 2.) - 1.2, .9);
  if (dk < r.x) r = vec2(dk, 3.);
  // hinge
  float dh = max(length(vec2(p.y - (uS.y + BB + 2.5), p.z + T * .5)) - 7.5, abs(p.x) - .8 * HW);
  if (dh < r.x) r = vec2(dh, 4.);
  return r;
}
vec3 nrm(vec3 p) {
  vec2 e = vec2(.35, 0.);
  return normalize(vec3(map(p + e.xyy).x - map(p - e.xyy).x, map(p + e.yxy).x - map(p - e.yxy).x, map(p + e.yyx).x - map(p - e.yyx).x));
}
vec3 env(vec3 r) {
  float up = smoothstep(-.35, .9, -r.y);
  vec3 c = mix(vec3(.16, .17, .2), vec3(1.), up);
  c += .7 * pow(max(dot(r, normalize(vec3(-.45, -.75, .5))), 0.), 28.);
  return c * mix(1., .62, uDark);
}
void main() {
  HW = uS.x * .5 + BS; DP = 1.38 * HW;
  vec2 P = vec2(gl_FragCoord.x, uRes.y - gl_FragCoord.y) / uDpr - uO;
  float ca = cos(uA), sa = sin(uA);
  vec3 ro = vec3(0., uD * sa, uD * ca) / uK;
  vec3 rd = normalize(vec3(P, -uD));
  rd = vec3(rd.x, rd.y * ca + rd.z * sa, -rd.y * sa + rd.z * ca);
  float t = 0., mn = 1e9, m = 0.; bool hit = false;
  for (int i = 0; i < 110; i++) {
    vec2 h = map(ro + rd * t);
    mn = min(mn, h.x * uD / max(t, 1.));
    if (h.x < .25) { hit = true; m = h.y; break; }
    t += h.x * .92;
    if (t > 9000.) break;
  }
  vec3 al = mix(vec3(.79, .80, .82), vec3(.33, .34, .37), uDark);
  vec4 o = vec4(0.);
  if (hit) {
    vec3 p = ro + rd * t, n = nrm(p), v = -rd, r = reflect(rd, n);
    vec3 L = normalize(vec3(-.4, -.8, .55));
    float dif = max(dot(n, L), 0.), fr = pow(1. - max(dot(n, v), 0.), 4.);
    float ao = clamp(.5 + .5 * map(p + n * 7.).x / 7., 0., 1.) * clamp(.55 + .45 * map(p + n * 22.).x / 22., 0., 1.);
    vec3 col; float a = 1.;
    vec3 c = deck(p);
    if (m < 1.5) {
      col = al * (.42 + .58 * dif) + env(r) * (.10 + .5 * fr);
      if (n.z > .6) {
        // front of the lid: black glass to within a hair of the edge; the screen itself is the page
        float rim = rr(p.xy - vec2(0., (uS.y + BB - BT) * .5), vec2(HW, (uS.y + BT + BB) * .5), 22.);
        vec3 glass = vec3(.012) + env(r) * (.03 + .35 * fr);
        col = mix(glass, col, smoothstep(-4.2, -3., rim));
        a = smoothstep(-.8, .8, rr(p.xy - vec2(0., uS.y * .5), uS * .5, 9.));
      }
    } else if (m < 2.5) {
      col = al * (.40 + .60 * dif) + env(r) * (.08 + .5 * fr);
      float w2 = rr(c.xy - wellC(), wellHalf(), 9.);
      if (w2 < .5 && c.z < -1.5) col = vec3(.018) + env(r) * .012;
      else if (c.z > -.6) col *= 1. - .14 * (1. - smoothstep(0., 1.3, abs(rr(c.xy - padC(), padHalf(), 9.))));
    } else if (m < 3.5) {
      col = vec3(.035) * (.5 + dif) + env(r) * (.018 + .28 * fr);
    } else {
      col = vec3(.03) + env(r) * (.03 + .3 * fr);
    }
    col *= mix(.45, 1., ao);
    o = vec4(col * a, a);
  } else {
    // a soft shadow on the surface the laptop stands on
    vec3 q = vec3(0., uS.y + BB + 4., -T * .5);
    vec3 nd = vec3(0., -SB, CB);
    float den = dot(rd, nd);
    float sh = 0.;
    if (den < -1e-4) {
      float tt = (-(TB + 3.) - dot(ro - q, nd)) / den;
      if (tt > 0.) {
        vec3 c = deck(ro + rd * tt);
        float d = rr(c.xy - vec2(0., DP * .5 - 8.), vec2(HW, DP * .5), 24.);
        sh = mix(.26, .5, uDark) * exp(-max(d, 0.) / 46.);
      }
    }
    float edge = clamp(1. - mn, 0., 1.);
    o = vec4(al * .7 * edge, edge);
    o = o + vec4(0., 0., 0., sh) * (1. - o.a);
  }
  gl_FragColor = o * uFade;
}`;

  let gl = null, canvas = null, U = {}, queued = false, p = 0, shown = false;
  function init() {
    canvas = document.createElement('canvas');
    canvas.className = 'laptop-gl';
    canvas.setAttribute('aria-hidden', 'true');
    gl = canvas.getContext('webgl', { alpha: true, premultipliedAlpha: true, antialias: false });
    if (!gl) return false;
    const sh = (type, src) => { const s = gl.createShader(type); gl.shaderSource(s, src); gl.compileShader(s); return gl.getShaderParameter(s, gl.COMPILE_STATUS) ? s : null; };
    const vs = sh(gl.VERTEX_SHADER, VERT), fs = sh(gl.FRAGMENT_SHADER, FRAG);
    if (!vs || !fs) return false;
    const prog = gl.createProgram();
    gl.attachShader(prog, vs); gl.attachShader(prog, fs); gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) return false;
    gl.useProgram(prog);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    const loc = gl.getAttribLocation(prog, 'a');
    gl.enableVertexAttribArray(loc);
    gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0);
    ['uRes', 'uO', 'uS', 'uDpr', 'uA', 'uK', 'uD', 'uFade', 'uDark'].forEach((n) => { U[n] = gl.getUniformLocation(prog, n); });
    track.insertBefore(canvas, track.firstChild);
    canvas.addEventListener('webglcontextlost', () => { root.classList.remove('gl'); canvas.hidden = true; gl = null; });
    return true;
  }
  function draw() {
    queued = false;
    if (!gl) return;
    const q = 1 - p, on = root.classList.contains('pin') && q > 0.002;
    if (on !== shown) { shown = on; canvas.hidden = !on; }
    root.classList.toggle('gl', root.classList.contains('pin'));
    if (!on) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const vw = root.clientWidth, vh = window.innerHeight;
    const w = Math.round(vw * dpr), h = Math.round(vh * dpr);
    if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; gl.viewport(0, 0, w, h); }
    const r = track.getBoundingClientRect(), hh = header ? header.offsetHeight : 0;
    const W = explorer.offsetWidth, H = explorer.offsetHeight;
    gl.uniform2f(U.uRes, w, h);
    gl.uniform1f(U.uDpr, dpr);
    gl.uniform2f(U.uO, r.left + r.width / 2, Math.max(r.top, hh));
    gl.uniform2f(U.uS, W, H);
    gl.uniform1f(U.uA, TILT * q);
    gl.uniform1f(U.uK, 1 - SHRINK * q);
    gl.uniform1f(U.uD, DIST);
    gl.uniform1f(U.uFade, Math.min(1, q * 5));
    gl.uniform1f(U.uDark, root.dataset.theme === 'dark' ? 1 : 0);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }
  function queue() { if (!queued) { queued = true; requestAnimationFrame(draw); } }

  if (!init()) { gl = null; return; }
  // map.js calls this with the scroll progress each time it changes.
  window.rmdvLaptop = (progress) => { p = progress; draw(); };
  window.addEventListener('resize', queue);
  new MutationObserver(queue).observe(root, { attributes: true, attributeFilter: ['data-theme', 'class'] });
})();
