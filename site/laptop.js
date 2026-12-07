/* rmdv landing: the laptop around the explorer, drawn with WebGL.
   The explorer is the screen. CSS tilts and scales it (style.css, ".pin .explorer");
   this file draws the body behind it with the same camera, so the two line up:
   perspective DIST, eye raised by RAISE·q, tilt TILT·q, scale 1 − SHRINK·q,
   where q = 1 − scroll progress. Keep these four numbers equal to the CSS.
   The canvas sits in the page and scrolls with it, so the body and the screen
   move together. The shape is modelled in code (a distance field, in millimetres),
   so there is no model file. Without WebGL the CSS-drawn laptop stays. */
(function () {
  'use strict';
  const root = document.documentElement;
  const track = document.getElementById('map-track');
  const explorer = document.getElementById('map');
  if (!track || !explorer) return;
  const TILT = 12 * Math.PI / 180, SHRINK = 0.64, DIST = 1800, RAISE = 420;
  const PAD = 90, BELOW = 300;                   // canvas room above and below the explorer, px

  const VERT = 'attribute vec2 a;void main(){gl_Position=vec4(a,0.,1.);}';
  const FRAG = `
precision highp float;
uniform vec2 uRes, uO, uS;
uniform float uSS, uA, uK, uD, uE, uFade, uDark;
const float BT = 14., BS = 14., BB = 16.;
const float CB = 0.4695, SB = 0.8829;            // deck: 62 degrees forward of the lid plane

float HW, K, T, TB, DP;                          // half width px, px per mm, lid and base thickness, deck depth
float rr(vec2 p, vec2 b, float r) { vec2 q = abs(p) - b + r; return length(max(q, 0.)) + min(max(q.x, q.y), 0.) - r; }
float ext(float d2, float dz, float e) { vec2 w = vec2(d2, dz) + e; return length(max(w, 0.)) + min(max(w.x, w.y), 0.) - e; }
float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }

vec3 deck(vec3 p) { vec2 q = p.yz - vec2(uS.y + BB + 1.2 * K, -T * .5); return vec3(p.x, q.x * CB + q.y * SB, -q.x * SB + q.y * CB); }
float lid2(vec3 p) { return rr(p.xy - vec2(0., (uS.y + BB - BT) * .5), vec2(HW, (uS.y + BT + BB) * .5), 5.5 * K); }
float deck2(vec3 c) { return rr(c.xy - vec2(0., DP * .5 - 2. * K), vec2(HW, DP * .5), 10. * K); }
// keyboard 272.6 x 112.8 mm, 19 mm below the hinge; trackpad 130 x 78 mm
vec2 wellC() { return vec2(0., 75.4 * K); }
vec2 wellH() { return vec2(136.3, 56.4) * K; }
vec2 padC() { return vec2(0., 175. * K); }
vec2 padH() { return vec2(65., 39.) * K; }

// The key under a point of the keyboard, as (centre, half size) in key units (18.8 mm).
vec4 keyAt(vec2 g) {
  float row = clamp(floor(g.y), 0., 5.), x = clamp(g.x, 0., 14.499), a, b, y0 = row, y1 = row + 1.;
  if (row < .5 || (row > 1.5 && row < 2.5)) { if (x < 1.5) { a = 0.; b = 1.5; } else { a = 1.5 + floor(x - 1.5); b = a + 1.; } }
  else if (row < 1.5) { if (x < 13.) { a = floor(x); b = a + 1.; } else { a = 13.; b = 14.5; } }
  else if (row < 3.5) { if (x < 1.75) { a = 0.; b = 1.75; } else if (x >= 12.75) { a = 12.75; b = 14.5; } else { a = 1.75 + floor(x - 1.75); b = a + 1.; } }
  else if (row < 4.5) { if (x < 2.25) { a = 0.; b = 2.25; } else if (x >= 12.25) { a = 12.25; b = 14.5; } else { a = 2.25 + floor(x - 2.25); b = a + 1.; } }
  else if (x < 3.) { a = floor(x); b = a + 1.; }
  else if (x < 4.25) { a = 3.; b = 4.25; }
  else if (x < 9.25) { a = 4.25; b = 9.25; }
  else if (x < 10.5) { a = 9.25; b = 10.5; }
  else if (x < 11.5) { a = 10.5; b = 11.5; }
  else {                                         // arrow keys: half height, up and down stacked
    a = 11.5 + floor(x - 11.5); b = a + 1.;
    if (a > 12.4 && a < 12.6 && g.y < 5.5) { y0 = 5.; y1 = 5.5; } else { y0 = 5.5; y1 = 6.; }
  }
  return vec4((a + b) * .5, (y0 + y1) * .5, (b - a) * .5, (y1 - y0) * .5);
}

vec2 map(vec3 p) {
  vec2 r = vec2(ext(lid2(p), abs(p.z + T * .5) - T * .5, .9 * K), 1.);
  vec3 c = deck(p);
  float dd = ext(deck2(c), abs(c.z + TB * .5) - TB * .5, 1.6 * K);
  vec2 wc = c.xy - wellC(), wh = wellH();
  dd = max(dd, -max(rr(wc, wh + .7 * K, 2.4 * K), -(c.z + 1.5 * K)));                       // keyboard well
  dd = max(dd, -max(rr(c.xy - padC(), padH(), 2.6 * K), -(c.z + .12 * K)));                 // trackpad, a hair lower
  dd = max(dd, -max(rr(c.xy - vec2(0., DP - 2. * K), vec2(13., 2.6) * K, 2.2 * K), -(c.z + 1.4 * K)));   // thumb scoop
  if (dd < r.x) r = vec2(dd, 2.);
  float u = 18.8 * K;
  vec2 g = (wc + wh) / u;
  vec4 k = keyAt(g);
  float dk = ext(rr((g - k.xy) * u, k.zw * u - 1. * K, 1.5 * K), abs(c.z + .95 * K) - .65 * K, .35 * K);
  if (dk < r.x) r = vec2(dk, 3.);
  float dp = ext(rr(c.xy - padC(), padH() - .25 * K, 2.4 * K), abs(c.z + .6 * K) - .5 * K, .2 * K);   // trackpad glass
  if (dp < r.x) r = vec2(dp, 5.);
  float dh = max(length(vec2(p.y - (uS.y + BB + .9 * K), p.z + T * .5)) - 2.1 * K, abs(p.x) - .83 * HW);
  if (dh < r.x) r = vec2(dh, 4.);
  return r;
}
vec3 nrm(vec3 p) {
  vec2 e = vec2(.3, 0.);
  return normalize(vec3(map(p + e.xyy).x - map(p - e.xyy).x, map(p + e.yxy).x - map(p - e.yxy).x, map(p + e.yyx).x - map(p - e.yyx).x));
}
// A small studio: a bright ceiling, a soft box in front and above, a rim strip on the left.
vec3 env(vec3 r) {
  float up = smoothstep(-.4, .7, -r.y);
  vec3 c = mix(vec3(.10, .105, .12), vec3(.82, .84, .88), up);
  c += 1.1 * smoothstep(.78, .97, dot(r, normalize(vec3(.1, -.85, .5))));
  c += .5 * smoothstep(.86, .99, dot(r, normalize(vec3(-.9, -.25, .35))));
  return c * mix(1., .6, uDark);
}
void main() {
  HW = uS.x * .5 + BS; K = 2. * HW / 312.6; T = 4.2 * K; TB = 11.2 * K; DP = 221.2 * K;
  vec2 P = vec2(gl_FragCoord.x, uRes.y - gl_FragCoord.y) / uSS - uO;
  float ca = cos(uA), sa = sin(uA);
  vec3 ro = vec3(0., -uE * ca + uD * sa, uE * sa + uD * ca) / uK;
  vec3 rd = normalize(vec3(P.x, P.y + uE, -uD));
  rd = vec3(rd.x, rd.y * ca + rd.z * sa, -rd.y * sa + rd.z * ca);
  // skip rays that cannot reach the laptop
  vec3 bc = vec3(0., uS.y * .75, DP * .25);
  float bR = 1.25 * max(HW, uS.y);
  vec3 oc = ro - bc;
  float bb = dot(oc, rd), bd = bb * bb - dot(oc, oc) + bR * bR;
  float t = max(0., -bb - sqrt(max(bd, 0.))), mn = 1e9, m = 0.; bool hit = false;
  if (bd > 0.) for (int i = 0; i < 120; i++) {
    vec2 h = map(ro + rd * t);
    mn = min(mn, h.x * uD / max(t, 1.));
    if (h.x < .12) { hit = true; m = h.y; break; }
    t += h.x * .9;
    if (t > -bb + bR) break;
  }
  vec3 al = mix(vec3(.80, .81, .83), vec3(.30, .31, .34), uDark);
  vec3 glow = mix(vec3(.96, .95, .94), vec3(.20, .23, .30), uDark);       // light from the screen
  vec4 o = vec4(0.);
  if (hit) {
    vec3 p = ro + rd * t, n = nrm(p), v = -rd, r = reflect(rd, n);
    vec3 L = normalize(vec3(-.35, -.8, .5));
    vec3 c = deck(p);
    float dif = max(dot(n, L), 0.), fr = pow(1. - max(dot(n, v), 0.), 4.);
    float ao = clamp(.45 + .55 * map(p + n * 1.2 * K).x / (1.2 * K), 0., 1.) * clamp(.6 + .4 * map(p + n * 6. * K).x / (6. * K), 0., 1.);
    float grain = 1. + .035 * (hash(floor(p.xy * 2.2) + floor(p.z * 2.2)) - .5);
    // the screen lights the deck near the hinge
    float spill = exp(-max(c.y, 0.) / (70. * K)) * max(dot(n, normalize(vec3(0., -.5, .2))), 0.) * step(1.5, m);
    vec3 col; float a = 1.;
    if (m < 1.5) {                                // lid
      col = al * grain * (.40 + .60 * dif) + env(r) * (.10 + .55 * fr);
      if (n.z > .6) {
        vec3 glass = vec3(.008) + env(r) * (.02 + .3 * fr);
        col = mix(glass, col, smoothstep(-1.05 * K, -.75 * K, lid2(p)));
        a = smoothstep(-.6, .6, rr(p.xy - vec2(0., uS.y * .5), uS * .5, 9.));
      }
    } else if (m < 2.5) {                         // deck
      col = al * grain * (.40 + .60 * dif) + env(r) * (.08 + .5 * fr);
      float w2 = rr(c.xy - wellC(), wellH() + .7 * K, 2.4 * K);
      if (w2 < .3 * K && c.z < -.5 * K) col = vec3(.012) + env(r) * .008;
      else if (c.z > -.4 * K) {
        // speaker grilles beside the keyboard: rows of small holes
        vec2 sg = vec2(abs(c.x) - 146.3 * K, c.y - wellC().y);
        if (abs(sg.x) < 4.2 * K && abs(sg.y) < 54. * K) {
          vec2 cell = fract(c.xy / (1.25 * K)) - .5;
          float sharp = clamp((1.25 * K * uK - 1.6) / 2.4, 0., 1.);
          float hole = mix(.42, 1. - smoothstep(.22, .36, length(cell)), sharp);
          col *= 1. - .62 * hole;
        }
      }
      col += glow * spill * .22;
    } else if (m < 3.5) {                         // keys
      float top = smoothstep(.5, .9, n.z * CB - n.y * SB);
      col = vec3(.028) * (.55 + .9 * dif) + env(r) * (.012 + .22 * fr) * mix(1.6, .7, top);
      col += glow * spill * .05;
    } else if (m < 4.5) {                         // hinge
      col = vec3(.02) + env(r) * (.02 + .25 * fr);
    } else {                                      // trackpad glass
      col = al * (.42 + .58 * dif) * .97 + env(r) * (.10 + .6 * fr) + glow * spill * .1;
    }
    col *= mix(.38, 1., ao);
    o = vec4(col * a, a);
  } else {
    // a soft shadow on the surface the laptop stands on
    vec3 q = vec3(0., uS.y + BB + 1.2 * K, -T * .5), nd = vec3(0., -SB, CB);
    float den = dot(rd, nd), sh = 0.;
    if (den < -1e-4) {
      float tt = (-(TB + .8 * K) - dot(ro - q, nd)) / den;
      if (tt > 0.) {
        float d = deck2(deck(ro + rd * tt));
        sh = mix(.30, .55, uDark) * (.65 * exp(-max(d, 0.) / (7. * K)) + .35 * exp(-max(d, 0.) / (34. * K)));
      }
    }
    float edge = clamp(1. - mn, 0., 1.);
    o = vec4(al * .6 * edge, edge);
    o += vec4(0., 0., 0., sh) * (1. - o.a);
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
    const sh = (type, src) => { const s = gl.createShader(type); gl.shaderSource(s, src); gl.compileShader(s); if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) { console.warn('rmdv laptop: ' + gl.getShaderInfoLog(s)); return null; } return s; };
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
    ['uRes', 'uO', 'uS', 'uSS', 'uA', 'uK', 'uD', 'uE', 'uFade', 'uDark'].forEach((n) => { U[n] = gl.getUniformLocation(prog, n); });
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
    const vw = root.clientWidth, ch = window.innerHeight + PAD + BELOW;
    // Two samples per CSS pixel each way for smooth edges, less on very large windows.
    const ss = Math.min(2, Math.max(1, Math.sqrt(5.5e6 / (vw * ch))));
    const w = Math.round(vw * ss), h = Math.round(ch * ss);
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w; canvas.height = h; gl.viewport(0, 0, w, h);
      canvas.style.setProperty('height', ch + 'px');
      canvas.style.setProperty('top', -PAD + 'px');
    }
    gl.uniform2f(U.uRes, w, h);
    gl.uniform1f(U.uSS, w / vw);
    gl.uniform2f(U.uO, vw / 2, PAD);
    gl.uniform2f(U.uS, explorer.offsetWidth, explorer.offsetHeight);
    gl.uniform1f(U.uA, TILT * q);
    gl.uniform1f(U.uK, 1 - SHRINK * q);
    gl.uniform1f(U.uD, DIST);
    gl.uniform1f(U.uE, RAISE * q);
    gl.uniform1f(U.uFade, Math.min(1, q * 4));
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
