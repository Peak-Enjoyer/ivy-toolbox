/* Liquid glass: a look for the whole window that goes over every theme.
   1. Water: the landscape of the theme lies under a sheet of real moving water (waves are worked out on the graphics card).
   2. Panes: every panel is a piece of glass. Its edge bends what lies behind it, worked out from the shape of the glass.
   3. Life: what is chosen is a drop that flows from place to place; panes rise, squash and catch the light of the pointer. */
const GLASS = { on: false, clear: 62, thick: 62, frost: 26, flow: 60 };
const GLASS_LOOKS = [["Water", { clear: 88, thick: 82, frost: 6, flow: 88 }], ["Liquid glass", { clear: 62, thick: 62, frost: 26, flow: 60 }], ["Frosted", { clear: 46, thick: 44, frost: 78, flow: 40 }], ["Crystal", { clear: 94, thick: 100, frost: 0, flow: 34 }], ["Calm", { clear: 30, thick: 30, frost: 50, flow: 12 }]];
let glaze = { ...GLASS }, water = null;
const clampTo = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
// A spring: shoots over a little and settles.
const SPRING = "linear(0, .009, .035 2.1%, .141, .281 6.7%, .723 12.9%, .938 16.7%, 1.017, 1.077, 1.121, 1.149 24.3%, 1.159, 1.163, 1.161, 1.154 29.9%, 1.129 32.8%, 1.051 39.6%, 1.017 43.1%, .991, .977 51%, .974 53.8%, .975 57.1%, .997 69.8%, 1.003 76.9%, 1)";

/* ---- 1. the water */
const VERT = `#version 300 es
in vec2 a; out vec2 uv; void main(){ uv = a * .5 + .5; gl_Position = vec4(a, 0., 1.); }`;
// How waves go on: each place follows its neighbours and remembers where it was. Touches press it down.
const WAVES = `#version 300 es
precision highp float; in vec2 uv; out vec4 o; uniform sampler2D w; uniform vec2 px; uniform float ratio; uniform vec4 touch[8]; uniform int n;
void main(){ vec2 c = texture(w, uv).rg;
  float s = texture(w, uv + vec2(px.x, 0.)).r + texture(w, uv - vec2(px.x, 0.)).r + texture(w, uv + vec2(0., px.y)).r + texture(w, uv - vec2(0., px.y)).r;
  float h = (s * .5 - c.g) * .986;
  for (int i = 0; i < n; i++) { vec2 d = uv - touch[i].xy; d.x *= ratio; h -= touch[i].w * exp(-dot(d, d) / (touch[i].z * touch[i].z)); }
  o = vec4(clamp(h, -2., 2.), c.r, 0., 1.); }`;
// What is seen: the landscape bent by the waves, lights of the theme drifting in it, and the sun on the crests.
const LOOK = `#version 300 es
precision highp float; in vec2 uv; out vec4 o; uniform sampler2D w, scene; uniform vec2 px; uniform float ratio, t, flow, veil, art, day; uniform vec3 b1, b2, c1, c2, c3;
float blob(vec2 p, vec2 at, float r){ vec2 d = p - at; return exp(-dot(d, d) / (r * r)); }
void main(){ vec2 q = vec2(uv.x, 1. - uv.y), p = vec2(q.x * ratio, q.y);
  vec2 slope = vec2(texture(w, uv + vec2(px.x, 0.)).r - texture(w, uv - vec2(px.x, 0.)).r, texture(w, uv - vec2(0., px.y)).r - texture(w, uv + vec2(0., px.y)).r);
  vec2 swell = vec2(sin(p.y * 7. + t * .55 + sin(p.x * 3. + t * .3)), cos(p.x * 6. - t * .45 + sin(p.y * 4. - t * .25)));
  vec2 bend = slope * .07 + swell * .0034 * flow;
  vec2 at = clamp(q + bend, .001, .999);
  vec3 base = mix(b1, b2, clamp(at.y * .75 + at.x * .25, 0., 1.)), col = mix(base, texture(scene, at).rgb, art * (1. - veil));
  vec2 m = p + bend * 2.5; float T = t * .11;
  float l1 = blob(m, vec2(ratio * (.5 + .42 * sin(T * 1.1)), .34 + .3 * cos(T * .9)), .46), l2 = blob(m, vec2(ratio * (.5 + .46 * cos(T * .8 + 2.)), .62 + .3 * sin(T * 1.2 + 1.)), .52), l3 = blob(m, vec2(ratio * (.5 + .4 * sin(T * .6 + 4.)), .5 + .4 * sin(T * .7 + 3.)), .4);
  float k = day > .5 ? .3 : .26; col = mix(col, c1, l1 * k); col = mix(col, c2, l2 * k); col = mix(col, c3, l3 * k * .7);
  // Light dancing on the ground, as in a pool.
  vec2 i = (p + bend * 2.) * 7. - 250., g = i; float c = 1.; for (int n = 0; n < 4; n++) { float s = t * .4 * (1. - 3.5 / float(n + 1)); g = i + vec2(cos(s - g.x) + sin(s + g.y), sin(s - g.y) + cos(s + g.x)); c += 1. / length(vec2(i.x / (sin(g.x + s) / .005), i.y / (cos(g.y + s) / .005))); }
  float pool = clamp(pow(abs(1.17 - pow(c / 4., 1.4)), 8.), 0., 1.); col += pool * flow * (day > .5 ? .13 : .085) * mix(vec3(1.), c1, .45);
  vec3 up = normalize(vec3(-slope * 3.2 - swell * .05 * flow, 1.)); float shine = pow(max(dot(up, normalize(vec3(-.45, -.62, .64))), 0.), 26.), side = dot(up.xy, vec2(-.6, -.8));
  col += shine * .7 + side * (day > .5 ? .22 : .17); o = vec4(clamp(col, 0., 1.), 1.); }`;

class Water {
  constructor(cv) {
    this.cv = cv; this.touches = []; this.t = 30; this.rest = 0; this.next = 1;
    cv.addEventListener("webglcontextlost", e => { e.preventDefault(); this.gl = null; }); cv.addEventListener("webglcontextrestored", () => { this.start(); this.paint(); wake(); });
    this.start();
  }
  start() {
    const gl = this.cv.getContext("webgl2", { alpha: false, antialias: false, depth: false, powerPreference: "low-power" }); this.gl = null;
    if (!gl || !(gl.getExtension("EXT_color_buffer_float") || gl.getExtension("EXT_color_buffer_half_float"))) return;
    const make = frag => {
      const p = gl.createProgram(); for (const [kind, src] of [[gl.VERTEX_SHADER, VERT], [gl.FRAGMENT_SHADER, frag]]) { const s = gl.createShader(kind); gl.shaderSource(s, src); gl.compileShader(s); if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) console.error(gl.getShaderInfoLog(s)); gl.attachShader(p, s); }
      gl.bindAttribLocation(p, 0, "a"); gl.linkProgram(p); if (!gl.getProgramParameter(p, gl.LINK_STATUS)) return null;
      const u = {}; for (let i = 0; i < gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i++) { const n = gl.getActiveUniform(p, i).name; u[n.replace("[0]", "")] = gl.getUniformLocation(p, n); } return { p, u };
    };
    const waves = make(WAVES), look = make(LOOK); if (!waves || !look) return;
    const b = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, b); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    Object.assign(this, { gl, waves, look, sea: null, scene: this.picture(gl.LINEAR) });
  }
  picture(how) { const { gl } = this.gl ? this : { gl: this.cv.getContext("webgl2") }, x = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, x); for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, how], [gl.TEXTURE_MAG_FILTER, how], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v); return x; }
  // The landscape as a picture, once for every theme and size. Returns a tiny copy, to see how bright it is where.
  set(theme, day, art) {
    const W = this.cv.clientWidth, H = this.cv.clientHeight; if (!W || !H) return null;
    const d = Math.min(window.devicePixelRatio || 1, Math.sqrt(2.4e6 / (W * H))), p = palette(theme, day); this.cv.width = W * d; this.cv.height = H * d; this.ratio = W / H; this.p = p; this.day = day; this.art = art; this.veil = day ? .42 : .36;
    const c = this.land = document.createElement("canvas"); c.width = this.cv.width; c.height = this.cv.height; const g = c.getContext("2d"); g.setTransform(d, 0, 0, d, 0, 0); if (art) paintScene(g, W, H, theme, day);
    this.paint();
    const s = document.createElement("canvas"); s.width = 60; s.height = 40; const q = s.getContext("2d", { willReadFrequently: true }); q.imageSmoothingQuality = "high"; q.drawImage(c, 0, 0, 60, 40); const px = q.getImageData(0, 0, 60, 40).data, [a, b] = [p.bg1, p.bg2].map(rgbOf), out = [];
    for (let i = 0; i < 2400; i++) { const k = (i / 60 | 0) / 39 * .75 + i % 60 / 59 * .25, v = art ? 1 - this.veil : 0; out.push([0, 1, 2].map(j => (a[j] + (b[j] - a[j]) * k) * (1 - v) + px[i * 4 + j] * v)); }
    return out;
  }
  paint() { const gl = this.gl; if (!gl || !this.land) return; gl.bindTexture(gl.TEXTURE_2D, this.scene); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, this.land);
    const w = 288, h = Math.max(40, Math.round(288 / this.ratio)); this.px = [1 / w, 1 / h];
    for (const s of this.sea || []) { gl.deleteTexture(s.x); gl.deleteFramebuffer(s.f); }
    this.sea = [0, 1].map(() => { const x = this.picture(gl.LINEAR), f = gl.createFramebuffer(); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RG16F, w, h, 0, gl.RG, gl.HALF_FLOAT, null); gl.bindFramebuffer(gl.FRAMEBUFFER, f); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, x, 0); gl.clearColor(0, 0, 0, 1); gl.clear(gl.COLOR_BUFFER_BIT); return { x, f, w, h }; }); }
  // A touch on the water: where (0 to 1, from the top left), how wide, how hard.
  drop(x, y, size, force) { if (this.touches.length < 40) this.touches.push([x, 1 - y, size, force * glaze.flow / 60]); }
  draw(dt) {
    const gl = this.gl; if (!gl || !this.sea || gl.isContextLost()) return; const flow = glaze.flow / 60; this.t += dt * (.35 + .65 * flow);
    // Now and then a drop falls by itself, so the water never lies quite still.
    if (flow > 0 && (this.next -= dt) < 0) { this.next = 1.4 + Math.random() * 3.2; this.drop(Math.random(), Math.random(), .03 + Math.random() * .03, .5); }
    gl.useProgram(this.waves.p); gl.uniform1i(this.waves.u.w, 0); gl.uniform2fv(this.waves.u.px, this.px); gl.uniform1f(this.waves.u.ratio, this.ratio); gl.activeTexture(gl.TEXTURE0);
    this.rest = Math.min(5, this.rest + dt * 62);
    for (; this.rest >= 1; this.rest--) { const now = this.touches.splice(0, 8), [from, to] = this.sea; gl.bindFramebuffer(gl.FRAMEBUFFER, to.f); gl.viewport(0, 0, to.w, to.h); gl.bindTexture(gl.TEXTURE_2D, from.x); gl.uniform1i(this.waves.u.n, now.length); if (now.length) gl.uniform4fv(this.waves.u.touch, now.flat()); gl.drawArrays(gl.TRIANGLES, 0, 3); this.sea.reverse(); }
    const { p, u } = this.look, rgb = c => rgbOf(c).map(v => v / 255), P = this.p; gl.useProgram(p); gl.bindFramebuffer(gl.FRAMEBUFFER, null); gl.viewport(0, 0, this.cv.width, this.cv.height);
    gl.bindTexture(gl.TEXTURE_2D, this.sea[0].x); gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, this.scene); gl.uniform1i(u.w, 0); gl.uniform1i(u.scene, 1); gl.uniform2fv(u.px, this.px);
    for (const [k, v] of [["ratio", this.ratio], ["t", this.t], ["flow", flow], ["veil", this.veil], ["art", this.art ? 1 : 0], ["day", this.day ? 1 : 0]]) gl.uniform1f(u[k], v);
    for (const [k, v] of [["b1", P.bg1], ["b2", P.bg2], ["c1", P.first], ["c2", P.second], ["c3", P.third]]) gl.uniform3fv(u[k], rgb(v));
    gl.drawArrays(gl.TRIANGLES, 0, 3); gl.activeTexture(gl.TEXTURE0);
  }
}

/* ---- 2. the panes */
const PANES = "#menu, #hero, #levels, #finder, #alert, .who, .level, .power, #adjust, .aside, .box, .tile, .app, .preset, .theme, .pick, .tabs, .group, .room:not(.see), #tkeys, .mlist button, .stages > div, .steps > div, .recbox, .mark > div, .adder";
// Big ones split the light into its colors at the edge, as real glass does.
const RICH = "#menu, #hero, #levels, #finder, .aside, .box";
// The many small ones get by with two colors instead of three: a third less work, and hardly to be told apart.
const FAIR = ".tile";
/* A picture that says for every dot how far to look to the side. Near its edge glass is steep, so light that comes
   through there was bent the most (Snell's law, glass 1.5); in the middle it goes straight through.
   Only the four corners and one line out of each straight edge are pictures, a few hundred dots each, and the graphics card
   stretches the lines: the whole browser hands these pictures on for every single frame, so their size is what counts. */
const STEEP = (() => { const v = []; for (let i = 0; i <= 64; i++) { const x = Math.max(.012, i / 64), u = 1 - x, y = (1 - u ** 4) ** .25, a = Math.atan(u ** 3 * (1 - u ** 4) ** -.75), b = Math.asin(Math.sin(a) / 1.5); v.push((y + .55) * Math.tan(a - b)); } const top = Math.max(...v); return v.map(x => x / top); })();
const cuts = new Map();
function bendPiece(q, rim, sx, sy) {
  const key = [q, rim.toFixed(1), sx, sy].join(); let made = cuts.get(key); if (made) return made;
  // sx, sy: which way the middle of the pane lies. Zero: the piece is the same all along this way.
  const n = Math.max(6, Math.ceil(q * (sx && sy ? .6 : 1))), W = sx ? n : 1, H = sy ? n : 1, c = document.createElement("canvas"); c.width = W; c.height = H; const g = c.getContext("2d"), im = g.createImageData(W, H), px = new Uint32Array(im.data.buffer); px.fill(0xff808080);
  for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
    const dx = sx ? q - ((sx > 0 ? x : n - 1 - x) + .5) / n * q : 0, dy = sy ? q - ((sy > 0 ? y : n - 1 - y) + .5) / n * q : 0, l = Math.hypot(dx, dy), far = q - l; if (!l || far >= rim) continue;
    const at = clampTo(far / rim, 0, 1) * 64, i = Math.min(63, at | 0), m = STEEP[i] + (STEEP[i + 1] - STEEP[i]) * (at - i); px[y * W + x] = 0xff800000 | Math.round(128 + sy * dy / l * m * 127) << 8 | Math.round(128 + sx * dx / l * m * 127);
  }
  g.putImageData(im, 0, 0); made = c.toDataURL(); if (cuts.size > 200) cuts.clear(); cuts.set(key, made); return made;
}
const bends = new Map(); let bendN = 0, tier = 0; // tier: 1 without colored edges, 2 bending only on the big ones, 3 only frosted
function bendFor(w, h, r, rich) {
  const key = [w, h, r, rich].join(); let b = bends.get(key); if (b) { bends.delete(key); bends.set(key, b); return b.id; }
  const rim = clampTo(9 + glaze.thick * .26, 6, Math.min(w, h) * .46), far = rim * glaze.thick / 100 * 3.2, q = Math.min(Math.max(r, Math.ceil(rim)), Math.floor(w / 2), Math.floor(h / 2)), id = "bend" + ++bendN;
  // The lines first, all along the edge, and the corners over their ends: so there is no seam.
  const at = (sx, sy, x, y, W, H, n) => `<feImage href="${bendPiece(q, rim, sx, sy)}" x="${x}" y="${y}" width="${W}" height="${H}" preserveAspectRatio="none" result="${n}"/>`;
  const parts = at(0, 1, 0, 0, w, q, "t") + at(0, -1, 0, h - q, w, q, "b0") + (h > q * 2 ? at(1, 0, 0, q, q, h - q * 2, "l") + at(-1, 0, w - q, q, q, h - q * 2, "r0") : "") + at(1, 1, 0, 0, q, q, "tl") + at(-1, 1, w - q, 0, q, q, "tr") + at(1, -1, 0, h - q, q, q, "bl") + at(-1, -1, w - q, h - q, q, q, "br");
  const map = `<feFlood flood-color="rgb(128,128,128)" result="n"/>${parts}<feMerge result="m">${["n", "t", "b0", ...(h > q * 2 ? ["l", "r0"] : []), "tl", "tr", "bl", "br"].map(k => `<feMergeNode in="${k}"/>`).join("")}</feMerge>`;
  const move = (s, out) => `<feDisplacementMap in="SourceGraphic" in2="m" scale="${(far * s).toFixed(1)}" xChannelSelector="R" yChannelSelector="G" result="${out}"/>`, only = (i, from, out) => `<feColorMatrix in="${from}" values="${[0, 1, 2].map(j => i.includes(j) ? [0, 1, 2].map(n => n === j ? 1 : 0).join(" ") + " 0 0" : "0 0 0 0 0").join(" ")} 0 0 0 1 0" result="${out}"/>`;
  const f = document.createElementNS("http://www.w3.org/2000/svg", "filter"); for (const [k, v] of Object.entries({ id, x: 0, y: 0, width: w, height: h, filterUnits: "userSpaceOnUse", primitiveUnits: "userSpaceOnUse", "color-interpolation-filters": "sRGB" })) f.setAttribute(k, v);
  f.innerHTML = map + (rich === 1 ? move(1.07, "a") + only([0], "a", "r") + move(.93, "b") + only([1, 2], "b", "g") + `<feBlend in="r" in2="g" mode="screen"/>` : rich ? move(1.1, "a") + only([0], "a", "r") + move(1, "b") + only([1], "b", "g") + move(.88, "c") + only([2], "c", "u") + `<feBlend in="r" in2="g" mode="screen" result="x"/><feBlend in="x" in2="u" mode="screen"/>` : move(1, "a"));
  let box = $("#bends"); if (!box) { box = document.createElementNS("http://www.w3.org/2000/svg", "svg"); box.id = "bends"; box.setAttribute("aria-hidden", "true"); document.body.append(box); } box.append(f); bends.set(key, { id, f });
  while (bends.size > 90) { const [k, old] = bends.entries().next().value; old.f.remove(); bends.delete(k); }
  return id;
}
const panes = new Set(), waiting = new Set(); let bendT = 0;
const paneSize = new ResizeObserver(list => { for (const e of list) { const s = e.borderBoxSize[0]; e.target.pane = [s.inlineSize, s.blockSize]; waiting.add(e.target); } clearTimeout(bendT); bendT = setTimeout(shape, document.body.classList.contains("pulling") ? 220 : 24); });
function shape() {
  for (const e of waiting) {
    if (!e.isConnected || !glaze.on) continue; const [w, h] = (e.pane || [0, 0]).map(Math.round), rich = e.matches(RICH) ? 2 : e.matches(FAIR) ? 1 : 0;
    if (w < 24 || h < 24 || !glaze.thick || tier > 2 || tier > 1 && !rich || e.parentElement && e.parentElement.closest(PANES)) { e.style.removeProperty("--bend"); continue; }
    e.style.setProperty("--bend", `url(#${bendFor(w, h, Math.round(parseFloat(getComputedStyle(e).borderTopLeftRadius)) || 0, tier ? 0 : rich)})`);
  }
  waiting.clear();
}
function look4panes() {
  for (const e of panes) if (!e.isConnected) { paneSize.unobserve(e); panes.delete(e); }
  for (const e of document.querySelectorAll(PANES)) if (!panes.has(e)) { panes.add(e); paneSize.observe(e, { box: "border-box" }); }
}
function reshape() { for (const b of bends.values()) b.f.remove(); bends.clear(); for (const e of panes) waiting.add(e); shape(); }

/* ---- the colors. However clear the glass is set, what is written on it can always be read. By night the glass is smoked
   and by day it is milky, just as much as the brightest and darkest places behind it ask for; only where that is
   not enough does it get more color of its own. */
let behind = null;
const dimmed = (v, d, day) => { if (!day) return v.map(x => x * (1 - d)); const c = 1 - .62 * d, b = 1 / (.5 + .5 * c); return v.map(x => Math.min(255, ((x - 127.5) * c + 127.5) * b)); };
const over = (c, back, a) => { const v = rgbOf(c); return hexOf([0, 1, 2].map(i => v[i] * a + back[i] * (1 - a))); }, thin = (c, a) => `rgba(${rgbOf(c).join()},${a.toFixed(3)})`;
function glassColors(theme, day, to = document.documentElement) {
  const p = palette(theme, day), q = palette(theme, false), put = (k, v) => to.style.setProperty("--" + k, v), soft = mix(p.soft, p.text, .5), faint = mix(p.faint, p.text, .3);
  let least = .9, dim = 0; const fits = () => { let bad = 0; for (const b of behind) { const c = over(p.panel, dimmed(b, dim, day), least); if (contrast(p.text, c) < 6 || contrast(soft, c) < 4.6) bad++; } return bad <= behind.length * .015; };
  if (behind) for (least = .1; least < .9; least += .04) { for (dim = 0; dim < .72 && !fits(); dim += .06); if (fits()) break; }
  const a = least + (.94 - least) * (1 - glaze.clear / 100) ** 1.15, dark = Math.max(day ? .9 : .66, 1 - glaze.clear / 100 * .4);
  put("panel", thin(p.panel, a)); put("solid", p.panel); put("raise", thin(p.text, day ? .075 : .1)); put("field", thin(day ? "#ffffff" : p.bg1, day ? .4 : .34)); put("line", thin(p.text, .15)); put("line2", thin(p.text, .36)); put("soft", soft); put("faint", faint);
  // The menu is glass like everything else, so it is written in the colors of the page.
  put("ink", p.text); put("inksoft", soft); put("menusel", thin(p.text, .12)); put("menuicon", p.link); put("menuline", thin(p.text, .15)); put("menu1", p.panel); put("menu2", p.panel);
  const room = mix(q.bg1, "#050507", .55); put("room", thin(room, dark)); put("room2", thin(mix(room, q.bg2, .4), dark)); put("r-panel", thin(q.panel, .5)); put("r-raise", thin(q.text, .1)); put("r-field", thin(q.bg1, .5)); put("r-line", thin(q.text, .16)); put("r-line2", thin(q.text, .36));
  const light9 = 1 - .62 * dim; put("dim", day ? `contrast(${light9.toFixed(3)}) brightness(${(1 / (.5 + .5 * light9)).toFixed(3)})` : `brightness(${(1 - dim).toFixed(3)})`);
  put("clear", glaze.clear / 100); put("thick", glaze.thick / 100); put("frost", (glaze.frost / 100) ** 1.5 * 34 + .4 + "px"); put("shine", (day ? .75 : .42) * (.35 + glaze.thick / 100 * .9)); put("glow", day ? "255,255,255" : rgbOf(mix(p.first, "#ffffff", .62)).join());
  if (to === document.documentElement) glaze.now = { a, dim }; // for Claude, see aiglass.js
  // The title bar goes on with what lies right below it.
  if (behind) { const top = behind.slice(0, 60), v = [0, 1, 2].map(i => top.reduce((s, c) => s + c[i], 0) / 60); UI.bar = hexOf(v); UI.back = UI.bar; }
}
// Everything at once: after a change of theme, size of the window, or one of the sliders.
function applyGlass() {
  glaze = { ...GLASS, ...(more().glass || {}) }; const b = document.body, was = b.classList.contains("glass"); b.classList.toggle("glass", glaze.on); document.documentElement.classList.toggle("glassy", glaze.on);
  if (!glaze.on) { if (was) { for (const e of panes) { paneSize.unobserve(e); e.style.removeProperty("--bend"); } panes.clear(); for (const x of bends.values()) x.f.remove(); bends.clear(); } return; }
  water ||= new Water($("#water")); behind = water.set(THEME(UI.theme), UI.day, !more().noart); b.classList.toggle("dry", !water.gl);
  glassColors(THEME(UI.theme), UI.day); look4panes(); flowing.observe(b, { subtree: true, childList: true, attributes: true, attributeFilter: ["aria-selected", "aria-pressed", "aria-current"] }); if (!was) remember();
}
function setGlass(v, live) {
  const was = glaze; (more().glass = { ...(more().glass || {}), ...v }); saveUi(); if (!live || "on" in v) { applyTheme(); wake(); if (S) again(); if (glaze.on && !was.on) { rise(); water.drop(.5, .4, .09, 1.6); } return; }
  glaze = { ...glaze, ...v }; glassColors(THEME(UI.theme), UI.day); if ("thick" in v) { clearTimeout(setGlass.t); setGlass.t = setTimeout(reshape, 70); } wake();
}

/* ---- 3. life */
// What is chosen in a row is one drop of light. When another one is chosen, the drop flows over there.
const ROWS = "#menu, .tabs, .two, #places", CHOSEN = ":is([aria-selected=true], [aria-pressed=true], [aria-current=page])", lastDrop = new Map();
const rowKey = r => r.id || view + "|" + [...r.children].map(c => c.textContent).join("|");
function whereDrop(r) { const e = r.querySelector(CHOSEN); if (!e) return null; const a = e.getBoundingClientRect(), b = r.getBoundingClientRect(); return a.width ? { e, x: a.left - b.left, y: a.top - b.top, w: a.width, h: a.height } : null; }
function remember() { for (const r of document.querySelectorAll(ROWS)) { const d = whereDrop(r); if (d) lastDrop.set(rowKey(r), d); } }
function flow() {
  flow.t = 0; if (!glaze.on) return; look4panes(); const still = more().still;
  for (const r of document.querySelectorAll(ROWS)) {
    const d = whereDrop(r); if (!d) continue; const k = rowKey(r), was = lastDrop.get(k); lastDrop.set(k, d); if (!was || still) continue;
    const dx = was.x - d.x, dy = was.y - d.y; if (Math.abs(dx) + Math.abs(dy) < 3) continue;
    // On its way it is drawn out long and thin, then it swings into its new shape.
    const sx = was.w / d.w, sy = was.h / d.h, far = Math.min(1, Math.hypot(dx, dy) / 260), side = Math.abs(dx) > Math.abs(dy);
    const from = `translate(${dx}px, ${dy}px) scale(${sx}, ${sy})`, mid = side ? `translate(${dx * .34}px, ${dy * .34}px) scale(${1 + .5 * far}, ${1 - .34 * far})` : `translate(${dx * .34}px, ${dy * .34}px) scale(${1 - .1 * far}, ${1 + .8 * far})`;
    d.e.animate([{ transform: from, easing: "cubic-bezier(.5,0,.6,1)" }, { transform: mid, offset: .3, easing: SPRING }, { transform: "none" }], { duration: 720, pseudoElement: "::before" });
  }
  if (lastDrop.size > 60) lastDrop.clear();
}
const flowing = new MutationObserver(() => { if (!flow.t) flow.t = requestAnimationFrame(flow); });
// A page comes up out of the water, pane after pane.
function rise() {
  if (!glaze.on || more().still || document.hidden) return; look4panes(); let i = 0; const page = $(".page.open"); if (!page) return;
  for (const e of [...$("#head").querySelectorAll(".who, .level, .power, #adjust"), ...page.querySelectorAll(PANES)]) {
    if (e.parentElement.closest(".box, .aside, .app, .tile, .room")) continue; const r = e.getBoundingClientRect(); if (!r.width || r.top > innerHeight || r.bottom < 0) continue;
    e.animate([{ transform: "translateY(34px) scale(.9)", opacity: 0 }, { opacity: 1, offset: .35 }, { transform: "none", opacity: 1 }], { duration: 820, delay: Math.min(i++ * 26, 420), easing: SPRING, fill: "backwards" });
  }
}
// The pointer is a lamp and a finger: panes catch its light at the edge that faces it, and it draws a wake in the water.
const lamp = { x: -1, y: -1, new: false };
addEventListener("pointermove", e => {
  if (!glaze.on) return; const x = e.clientX, y = e.clientY, far = lamp.x < 0 ? 0 : Math.hypot(x - lamp.x, y - lamp.y); if (far < 2 && lamp.x >= 0) return;
  if (water && far) water.drop(x / innerWidth, y / innerHeight, .016, Math.min(.42, far * .011)); Object.assign(lamp, { x, y, new: true });
}, { passive: true });
addEventListener("pointerdown", e => {
  if (!glaze.on || more().still) return; if (water) water.drop(e.clientX / innerWidth, e.clientY / innerHeight, .034, 1.15);
  const b = e.target.closest("button, .tile, .preset, .theme, .pick"); if (!b || b.closest(".board, .room, .tile > input") || b.matches(".key, .scr, .half")) return;
  // Pressed glass gives way and springs back.
  const r = b.getBoundingClientRect(), k = clampTo(1 - 9 / Math.max(r.width, 60), .86, .985); b.animate([{ scale: 1 }, { scale: k, offset: .16, easing: SPRING }, { scale: 1 }], { duration: 760 });
  const s = el("i", { className: "splash" }); s.style.cssText = `left:${e.clientX}px;top:${e.clientY}px`; document.body.append(s); s.onanimationend = () => s.remove();
}, { passive: true });
function catchLight() {
  if (!lamp.new) return; lamp.new = false; const { x, y } = lamp, list = [];
  for (const e of panes) { const r = e.getBoundingClientRect(); if (r.width && r.bottom > 0 && r.top < innerHeight) list.push([e, r]); }
  for (const [e, r] of list) {
    const dx = clampTo((x - r.left - r.width / 2) / (r.width / 2 + 160), -1, 1), dy = clampTo((y - r.top - r.height / 2) / (r.height / 2 + 160), -1, 1), out = Math.hypot(Math.max(r.left - x, 0, x - r.right), Math.max(r.top - y, 0, y - r.bottom)), near = Math.round(clampTo(1 - out / 190, 0, 1) * 20) / 20, say = (dx.toFixed(1) + dy.toFixed(1) + near).replace(/-0\.0/g, "0.0");
    if (near) { e.style.setProperty("--gx", Math.round(x - r.left) + "px"); e.style.setProperty("--gy", Math.round(y - r.top) + "px"); }
    if (e.lit === say) continue; e.lit = say; e.style.setProperty("--lx", dx.toFixed(1)); e.style.setProperty("--ly", dy.toFixed(1)); e.style.setProperty("--near", near);
  }
}
/* If a PC cannot keep up, the glass gets simpler by itself, step by step, until everything runs smoothly again. */
let slow = 0, seenN = 0;
function pace(ms, want) { if (++seenN < 30) return; slow = slow * .96 + (ms > want * 1.9 ? 1 : 0) * .04; if (slow > .5 && tier < 3) { tier++; slow = 0; seenN = -40; reshape(); } }
