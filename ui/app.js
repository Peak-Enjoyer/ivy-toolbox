"use strict";
const $ = s => document.querySelector(s);
const send = (cmd, o) => window.ipc && window.ipc.postMessage(JSON.stringify({ cmd, ...o }));
const el = (tag, props, ...kids) => { const e = document.createElement(tag); for (const k in props || {}) k in e ? e[k] = props[k] : e.setAttribute(k, props[k]); e.append(...kids); return e; };
const SETS = [["#ff5f6d","#ffc371"],["#00e5ff","#0066ff","#9d4dff"],["#ff2bd6","#7a3cff","#00c8ff"],["#7dff00","#00d9a0","#0077ff"],["#ff0033","#ff7a00","#ffe08a"],["#1fa85a","#b7e36a","#0a5c36"],["#ffffff","#a8ccff","#4d7dff"],["#ff0066","#00e5ff","#ffe600","#7dff00","#9d4dff"]];
let S = null, UI = window.UI || { theme: "trixie", day: false, zoom: 1, more: {} }, tab = null, brush = "#ff7a2f", pts = [], stepX = 8, stepY = 8, frame = null, thumbs = {};

const SIDE = "Side Monitors";
const HOW_MANY = { solid: [1, 1], spin: [1, 1], candle: [1, 1], cinema: [1, 1], heart: [1, 1], drift: [2, 2] }; // fewest and most colors, otherwise 1 to 8
const UNIT = { "temp.green": " °C", "temp.red": " °C", "load.cgreen": " °C", "load.cred": " °C", "load.ggreen": " °C", "load.gred": " °C", "load.mgreen": " °C", "load.mred": " °C", "timer.minutes": " min" };
const PAIRS = { "temp.green": "red", "temp.red": "green", "load.cgreen": "cred", "load.cred": "cgreen", "load.ggreen": "gred", "load.gred": "ggreen", "load.mgreen": "mred", "load.mred": "mgreen" };
let push = 0;
// The gauges: 0 CPU usage, 1 its temperature, 2 both, 3 to 5 the same for the GPU, 6 memory, 7 VRAM.
const gauge = k => val(mode("load"), mode("load").params.find(p => p.key === k));
const shown = (m, p) => m.id !== "load" || !/^[cgm](green|red)$/.test(p.key) || [gauge("left"), gauge("right")].some(x => ({ c: [1, 2], g: [4, 5], m: [8] })[p.key[0]].includes(x));
function drawDeg() {
  const d = $("#deg"), s = S.strip || {}, deg = t => t == null ? "…" : Math.round(t) + " °C", pc = v => v == null ? "…" : Math.round(v) + "%";
  if (!d) return;
  if (S.cfg.mode === "temp") { d.textContent = s.temp == null ? "Reading the temperature…" : "Your CPU is at " + deg(s.temp); return; }
  const say = k => { const [cpu, mem] = s.load || [], g = s.gpu, gp = g ? g.busy * 100 : null, gt = g ? g.temp : null;
    return ["CPU " + pc(cpu), "CPU " + deg(s.temp), `CPU ${pc(cpu)}, ${deg(s.temp)}`, "GPU " + pc(gp), "GPU " + deg(gt), `GPU ${pc(gp)}, ${deg(gt)}`, "Memory " + pc(mem), g && g.gb != null ? `VRAM ${g.gb.toFixed(1)} GB, ${pc(g.vram * 100)}` : "VRAM …", "VRAM " + deg(g ? g.vram_temp : null)][gauge(k)]; };
  d.replaceChildren(el("span", {}, el("small", {}, "Left"), say("left")), el("span", {}, el("small", {}, "Right"), say("right")));
}
const mode = id => S.modes.find(m => m.id === id);
const mcfg = id => (S.cfg.modes[id] ||= { vals: {}, colors: [] });
const val = (m, p) => mcfg(m.id).vals[p.key] ?? p.def;
const colors = m => mcfg(m.id).colors.length ? mcfg(m.id).colors : m.colors;
// Light from the music, colors from the screen: its own colors rest then.
const mixed = (m, set = mcfg(m.id)) => m.params.some(p => p.key === "screen") && ((set.vals || {}).screen ?? 0) > .5;
const MIXED = "Its colors come from your main screen. The music sets how bright they are.";

/* ---- controls */
function range(min, max, v, show, on) {
  const out = el("output", {}, show(v));
  const i = el("input", { type: "range", min, max, step: 1, value: v });
  const fill = () => i.style.setProperty("--v", (i.value - min) / (max - min) * 100 + "%");
  i.oninput = () => { fill(); out.textContent = show(+i.value); on(+i.value); };
  fill();
  return [i, out];
}
function slider(label, min, max, v, show, on) {
  const [i, out] = range(min, max, v, show, on);
  i.setAttribute("aria-label", label);
  return el("div", { className: "row" }, el("div", { className: "top" }, el("span", {}, label), out), i);
}
function flip(label, v, on, small) {
  const i = el("input", { type: "checkbox", checked: v });
  i.onchange = () => on(i.checked);
  const t = el("span", {}, label);
  if (small) t.append(el("small", {}, small));
  return el("label", { className: "flip" }, t, i);
}
function button(text, on, cls = "btn") { return el("button", { className: cls, onclick: on }, text); }

/* ---- mode list */
function drawTabs() {
  const groups = [...new Set(S.modes.map(m => m.group))];
  const all = ["Favorites", ...groups];
  tab ??= S.cfg.favs.length ? "Favorites" : mode(S.cfg.mode).group;
  $("#tabs").replaceChildren(...all.map(g => el("button", { role: "tab", "aria-selected": g === tab, onclick: () => { tab = g; drawTabs(); drawGrid(); drawSide(); $("#grid").scrollTop = 0; } }, g)));
}

/* ---- the window: menu, head of the page, sizes */
const PATHS = {
  ai: AIICON,
  home: '<path d="M4 11l8-7 8 7v8.500a.5.500 0 0 1-.5.500H14.500v-5.500h-5V20H4.500a.5.500 0 0 1-.5-.500z"/>', light: '<rect x="4.500" y="7" width="15" height="9.500" rx="1.500"/><path d="M4.500 3.500h15M1.800 7v9M22.200 7v9M9 20.500h6"/>',
  side: '<rect x="6.700" y="5.500" width="10.600" height="10" rx="1.300"/><path d="M4 7L1.500 5.500v10L4 14M20 7l2.500-1.500v10L20 14M9 19.500h6"/>', glow: '<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="1.800"/><path d="M12 10.200C11 7 13 5 15.500 5.600M13.600 12.900c3.300-.700 5 1.600 3.900 3.900M10.400 12.900C8.200 15.400 5.400 14.700 4.800 12.200"/>',
  halo: '<path d="M3 5h18M3 5v11M21 5v11"/><path d="M6 8.500v6M18 8.500v6M9 8h6" opacity=".55"/><path d="M8 20h8"/>', frost: '<path d="M12 2.500v19M3.800 7.200l16.400 9.600M20.200 7.200L3.800 16.800M9.500 4.500L12 7l2.500-2.500M9.500 19.500L12 17l2.500 2.500"/>',
  screen: '<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M2 12h2M20 12h2M4.900 4.900l1.400 1.400M17.700 17.700l1.400 1.400M4.900 19.100l1.400-1.400M17.700 6.300l1.400-1.400"/>', volume: '<path d="M4 9.500h3.500L12 5.500v13l-4.500-4H4z"/><path d="M15.500 9a4 4 0 0 1 0 6M18 6.500a7.500 7.500 0 0 1 0 11"/>',
  bar: '<rect x="2.500" y="3.500" width="19" height="17" rx="3"/><rect x="5.500" y="14" width="13" height="4" rx="2"/><path d="M8.300 16h.01M12 16h.01M15.700 16h.01M7 7.500c2-1.500 4 1 6-.5"/>',
  taskbar: '<rect x="2.500" y="4" width="19" height="15" rx="2"/><path d="M2.500 15h19M9.500 17h5M12 6.500v5M10 9.500l2 2 2-2"/>',
  touch: '<rect x="6.500" y="2.500" width="11" height="19" rx="2.500"/><path d="M10.500 5h3M10 18.500h4"/>',
  keyboard: '<rect x="2" y="6" width="20" height="12" rx="2.5"/><path d="M6 10h.01M10 10h.01M14 10h.01M18 10h.01M8 14h8"/>',
  mouse: '<rect x="6.500" y="2.500" width="11" height="19" rx="5.500"/><path d="M12 6.500v3.500M6.500 11.500h11" />', sync: '<path d="M12 3l9 4.800-9 4.800-9-4.800z"/><path d="M3 12.300l9 4.700 9-4.700M3 16.500l9 4.700 9-4.700"/>',
  themes: '<path d="M12 3a9 9 0 1 0 0 18c1.500 0 2-1 1.600-2.200-.5-1.500.4-2.800 2-2.800H18a3 3 0 0 0 3-3c0-5.500-4-10-9-10z"/><circle cx="7.800" cy="11" r=".9"/><circle cx="11" cy="7.300" r=".9"/><circle cx="15.800" cy="8.500" r=".9"/>', settings: '<path d="M4 7h9M19 7h1M4 17h1M11 17h9"/><circle cx="16" cy="7" r="2.600"/><circle cx="8" cy="17" r="2.600"/>',
  search: '<circle cx="10.500" cy="10.500" r="6.500"/><path d="M15.500 15.500L21 21"/>', fold: '<rect x="3" y="4.500" width="18" height="15" rx="2.500"/><path d="M9 4.500v15M16 9.500L13.500 12l2.500 2.500"/>', unfold: '<rect x="3" y="4.500" width="18" height="15" rx="2.500"/><path d="M9 4.500v15M13.500 9.500L16 12l-2.500 2.500"/>',
  panel: '<rect x="3" y="4.500" width="18" height="15" rx="2.500"/><path d="M15 4.500v15M17.500 8.500h1M17.500 11.500h1"/>', minus: '<path d="M6 12h12"/>', plus: '<path d="M6 12h12M12 6v12"/>', warn: '<path d="M12 4l9 16H3zM12 10v4.500M12 17.300v.2"/>',
  sun: '<circle cx="12" cy="12" r="4"/><path d="M12 3v2M12 19v2M3 12h2M19 12h2M5.600 5.600L7 7M17 17l1.400 1.400M5.600 18.400L7 17M17 7l1.400-1.400"/>', moon: '<path d="M19.500 14.500A8 8 0 0 1 9.500 4.500a8 8 0 1 0 10 10z"/>',
};
const icon = n => { const t = document.createElement("template"); t.innerHTML = `<svg class="i" viewBox="0 0 24 24" aria-hidden="true">${PATHS[n]}</svg>`; return t.content.firstChild; };

// What the window looks like. `UI` is there before the page is, so it opens in the right colors.
const more = () => (UI.more ||= {});
const saveUi = () => { dressClaude(); clearTimeout(saveUi.t); saveUi.t = setTimeout(() => send("ui", { v: { theme: UI.mine, day: UI.day, back: UI.back, bar: UI.bar, more: UI.more } }), 250); };
const SIZES = { menu: ["--w-menu", 226, 176, 360], side: ["--w-side", 320, 250, 620], cool: ["--w-cool", 316, 200, 560], stage: ["--h-stage", 300, 150, 640] };
// In a small window the menu shows its pictures only; the button lays it over the page for a moment.
const narrow = () => { const n = innerWidth <= 980; document.body.classList.toggle("slim", n); if (!n) document.body.classList.remove("menuopen"); document.body.classList.toggle("small", !document.body.classList.contains("menuopen") && (n || !!more().small)); };
function applySizes() {
  const root = document.documentElement.style, m = more();
  for (const k in SIZES) { const v = (m.sizes || {})[k]; v ? root.setProperty(SIZES[k][0], v + "px") : root.removeProperty(SIZES[k][0]); }
  root.setProperty("--card", m.card || 1); root.setProperty("--round", m.round ?? 1);
  narrow(); document.body.classList.toggle("noside", !!m.noside);
  document.documentElement.classList.toggle("still", !!m.still);
}
/* ---- the picture of a theme: one's own file, one out of the library of IVY Frost, or a loop that came with it */
let PICS = window.PICS || {}, choosing = null;
const picOf = t => { const v = (more().pics || {})[t.id]; return v !== undefined && (v !== "own" || PICS[t.id]) ? v : PICS[t.id] ? "own" : t.pic || ""; };
// `calm`: a small still one, for lists.
function picEl(t, calm, id = picOf(t)) {
  if (!id) return null; const gone = e => () => { const b = e.closest(".tpic"); if (b) b.classList.add("gone"); };
  const img = src => { const i = el("img", { src, alt: "", draggable: false }); i.onerror = gone(i); return i; }, box = m => { const b = el("span", { className: "tpic", "data-pic": t.id }, m); m.onload = m.onloadedmetadata = () => fitPic(b); return b; };
  if (id === "own") return box(img(url("theme", t.id) + "?" + PICS[t.id]));
  const e = S && S.library.find(x => x.id === id);
  if (calm || more().still) return box(img(url("thumb", id)));
  if (e && e.still) return box(img(url("play", id)));
  const v = el("video", { src: url("play", id), poster: url("thumb", id), muted: true, loop: true, playsInline: true, disablePictureInPicture: true }); v.onerror = () => { const b = v.parentNode, i = img(url("thumb", id)); i.onload = () => b && fitPic(b); v.replaceWith(i); };
  v.onloadeddata = films; return box(v);
}
/* How big the picture is in its round frame and where: [size, right, down], the last two in hundredths of the frame.
   At size 1 the short side fills the frame, whatever the shape of the picture. */
const fitOf = id => (more().fits || {})[id] || [1, 0, 0];
function fitPic(b) {
  const m = b.querySelector("img, video"), w = m && (m.naturalWidth || m.videoWidth), h = m && (m.naturalHeight || m.videoHeight); if (!w || !h) return;
  const [z, x, y] = fitOf(b.dataset.pic);
  Object.assign(m.style, { position: "absolute", maxWidth: "none", width: Math.max(1, w / h) * 100 + "%", height: Math.max(1, h / w) * 100 + "%", left: 50 + x + "%", top: 50 + y + "%", transform: `translate(-50%, -50%) scale(${z})` });
}
function setFit(id, fit, shape = [1, 1]) {
  const m = more(), f = { ...(m.fits || {}) };
  if (fit) {
    const z = Math.max(.4, Math.min(4, fit[0])), far = k => shape[k] * z * 50 + 20, held = (v, k) => Math.round(Math.max(-far(k), Math.min(far(k), v)) * 10) / 10; // some of it always stays in sight
    fit = [Math.round(z * 100) / 100, held(fit[1], 0), held(fit[2], 1)];
  }
  if (!fit || fit[0] === 1 && !fit[1] && !fit[2]) delete f[id]; else f[id] = fit;
  m.fits = f; if (!Object.keys(f).length) delete m.fits;
  for (const b of document.querySelectorAll(".tpic[data-pic]")) if (b.dataset.pic === id) fitPic(b);
  saveUi();
}
// Films rest together with the drawings: when nobody can see the window, nothing moves.
function films() { const on = !more().still && !document.hidden && !covered; for (const v of document.querySelectorAll(".tpic video")) on && v.offsetWidth ? v.play().catch(() => {}) : v.pause(); }
for (const e of ["focus", "blur"]) addEventListener(e, () => films()); document.addEventListener("visibilitychange", () => films());
function drawArt() {
  const t = THEME(UI.theme), art = !more().noart, id = art ? picOf(t) : "", key = [t.id, id, PICS[t.id], more().still, !!S].join();
  document.body.classList.toggle("noart", !art); document.body.classList.toggle("haspic", !!id);
  for (const [n, calm] of [["#heropic", false], ["#headpic", false]]) { const b = $(n); if (b.dataset.key === key) continue; b.dataset.key = key; const p = picEl(t, calm); b.replaceChildren(...(p ? [p] : [])); }
  if (art) { sceneOn($("#heroart"), t, UI.day); sceneOn($("#headart"), t, UI.day); }
  films();
}
let deco, heroDeco, fresh = 0, covered = false;
function applyTheme() {
  const t = THEME(UI.theme), p = applyColors(t, UI.day);
  UI.back = p.bg1; UI.bar = p.menu1; UI.ink = p.ink;
  pcBackKey = ""; applyGlass(); sizeDeco(); dressClaude();
}
const edgeOf = () => $("#menuback").offsetWidth, decoEdge = () => glaze.on ? 0 : edgeOf();
function sizeDeco() {
  const t = THEME(UI.theme), quiet = more().plain ? { ...t, motif: "none" } : t;
  deco ||= new Deco($("#deco"), {}); heroDeco ||= new Deco($("#herodeco"), { dense: 2.1, least: .16, size: 1.05, big: 1.25, frame: true });
  deco.set(quiet, UI.day, decoEdge()); if (view === "home") { heroDeco.set(quiet, UI.day, 1e5); heroDeco.edge = 0; heroDeco.pageColors = heroDeco.menuColors; }
  drawArt(); fresh = 1;
}
// The drawings move thirty times a second, however fast the monitor is, also while you work in another program: fewer
// looked like stuttering on the next monitor. The program says when other windows cover this one completely: then they rest.
const moving = () => !more().still && !document.hidden && !covered && (glaze.on || !more().plain && deco && deco.motif !== "none");
let decoAt = 0, decoTime = 20;
// Everything that moves goes along with the same picture: each picture of the window costs the same, whatever is new in it.
// The floating round picture is an animation of the style sheet, standing still, and is set here.
let drift = [], driftAt = -1e9;
function sway(now) {
  if (now - driftAt > 1000) { driftAt = now; drift = document.getAnimations().filter(a => a.animationName === "bob"); }
  for (const a of drift) a.currentTime = decoTime * 1000;
}
// The wandering light does not follow that clock: it slides on the graphics card, at the full rate of the monitor also
// while you work elsewhere, and between two of them it costs nothing at all.
for (const e of ["#menu", "#hero"]) $(e).append(el("span", { className: "streak" }, el("i")));
function shine() {
  if (!glaze.on || !moving()) return;
  [...document.querySelectorAll(".streak i")].filter(i => i.offsetWidth).forEach((i, n) => i.animate([{ transform: "translateX(-112%)" }, { transform: "translateX(112%)" }], { duration: 2800, delay: n * 420, easing: "cubic-bezier(.42,.02,.38,1)" }));
}
setInterval(shine, 11000);
// What the program shows in small (strip, monitors, PC, cooler, keyboard) waits for the next picture.
const later = new Map(), showLater = () => { for (const [f, v] of later) { later.delete(f); f(v); } };
function tick() {
  showLater();
  if (!moving() && !fresh) { tick.on = false; return; }
  const now = performance.now(); decoTime += moving() ? Math.min(.1, (now - decoAt) / 1000) : 0; decoAt = now; fresh = 0;
  if (glaze.on) return tickGlass(now);
  deco.draw(decoTime); if (view === "home") heroDeco.draw(decoTime + 9);
  setTimeout(nextTick, Math.max(4, 33 - (performance.now() - now)));
}
// Water wants sixty pictures a second while you touch it, and half of that when left alone. The drawings keep to thirty.
function tickGlass(now) {
  const was = tick.at || now, ms = now - was; tick.at = now; tick.turn = !tick.turn; const away = !document.hasFocus(), quick = now - (lamp.at || 0) < 2600; if (lamp.new) lamp.at = now;
  water.draw(Math.min(.09, ms / 1000)); sway(now); catchLight(); if (!quick || tick.turn) { deco.draw(decoTime); if (view === "home") heroDeco.draw(decoTime + 9); }
  const want = quick ? 15 : 31;
  // A game in front may take the graphics card for itself: that says nothing about how good the glass may look.
  if (ms < 400 && !away && !tick.away) pace(ms, want + 2); tick.away = away;
  // It sleeps until shortly before the next picture is due, instead of asking at every turn of the monitor.
  setTimeout(() => requestAnimationFrame(nextTick), Math.max(0, want - 12 - (performance.now() - now)));
}
// A drawing that fails must never stop the rest of the window: it is tried again a little later.
const nextTick = () => { try { tick(); } catch (e) { console.error(e); setTimeout(nextTick, 500); } };
const wake = () => { if (!tick.on && deco) { tick.on = true; decoAt = performance.now(); nextTick(); } };
addEventListener("focus", wake); document.addEventListener("visibilitychange", wake);
// `UI.theme` is the theme one sees, `UI.mine` one's own. They differ while a sync preset brought its own look.
const dress = () => (S && S.dress) || {};
UI.mine ||= UI.theme;
function setTheme(id, day = UI.day) {
  if (UI.theme === id && UI.day === day) return;
  // By hand while a preset has a theme on: it is tried on, and the line at the top asks what it is for.
  // A personal place keeps it, like everything else that is changed while it is on.
  if (id !== UI.theme) { if ((dress().id || "").startsWith("mine:")) { dress().brings = true; send("dress", { do: "theme", v: id }); } else if (dress().brings) { dress().tried = true; send("dress", { do: "theme", v: id }); } else UI.mine = id; }
  melt(id, day); saveUi(); drawKeep();
}
function melt(id, day) {
  const run = () => { UI.theme = id; UI.day = day; applyTheme(); if (S) again(); };
  // The whole window melts from one theme into the other.
  if (document.startViewTransition && !more().still && !document.hidden) { const r = document.documentElement.style; r.setProperty("--vx", Math.max(0, lamp.x) + "px"); r.setProperty("--vy", Math.max(0, lamp.y) + "px"); document.startViewTransition(run); } else run();
  wake();
}
/* ---- looks that go with the sync presets */
let wornId, meltAt = 0;
function wearLook(d) {
  if (!d) return; S.dress = d; UI.mine = d.mine;
  if (d.places && S.mine) S.mine.places.forEach((p, i) => { if (d.places[i]) p.dress = d.places[i]; });
  const began = wornId !== undefined && d.id && d.id !== wornId; wornId = d.id;
  if (d.theme !== UI.theme) { meltAt = performance.now(); melt(d.theme, UI.day); saveUi(); }
  // A preset in the theme that is on already: its wave runs over the window all the same.
  else if (began) setTimeout(() => { if (performance.now() - meltAt > 700) wave(); }, 260);
  drawKeep();
}
function wave() {
  if (more().still || document.hidden) return; const w = el("div", { className: "wave" }); w.style.setProperty("--vx", Math.max(0, lamp.x) + "px"); w.style.setProperty("--vy", Math.max(0, lamp.y) + "px");
  w.onanimationend = () => w.remove(); document.body.append(w); setTimeout(() => w.remove(), 1500);
}
function drawKeep() {
  const d = dress(), box = $("#keep"), ask = !!d.name && (d.tried || d.bar), key = ask ? d.id + d.name : ""; if (box.dataset.key === key) return; box.dataset.key = key; box.classList.toggle("show", ask); if (!ask) return box.replaceChildren();
  const done = v => () => { if (v === "own" && d.tried) UI.mine = UI.theme; d.tried = d.bar = false; drawKeep(); send("dress", { do: "keep", v }); };
  box.replaceChildren(icon("themes"), el("span", {}, `You changed the look while ${d.name} is on. What is it for?`), button("For " + d.name, done("preset"), "btn main"), button("My own look", done("own")), button("Only this once", done("once")));
}
const colorsOf = id => (THEME(id).n || "").split(" ");
// What a preset wears; what it leaves alone is shown as it is now.
const lookSwitch = () => flip("Change the look with the sync preset", !dress().off, v => { dress().off = !v; send("dress", { do: "off", v: !v }); drawSync(); }, "Each preset brings its theme, taskbar and Start menu. Your own look comes back when it ends. Screen Ambience and PC Load & Heat leave it as it is, until you choose something on their Edit page.");
// Theme, taskbar and Start menu for one preset, each from a list with pictures.
let lookOpen = "";
function lookBox(id, name) {
  const mineAt = id.startsWith("mine:") ? +id.slice(5) : -1, set = S.outfits.sets.find(x => x.id === id), had = (mineAt < 0 ? (S.cfg.sync.looks || {})[id] : S.mine.places[mineAt].dress) || {}, now = { theme: "", bar: "", start: "", ...had }, o = (dress().all || {})[id] || {};
  const choose = (what, v) => { now[what] = v; if (mineAt < 0) (S.cfg.sync.looks ||= {})[id] = now; else S.mine.places[mineAt].dress = now; lookOpen = ""; send("dress", { do: "choose", id, what, v }); };
  const own = S.bar && S.bar.cfg, ownBar = own ? { glass: own.glass, round: own.shape.round, split: own.shape.split } : null, base = colorsOf(o.theme || UI.mine);
  const pic = (colors, bar, start) => outfitSample(colors, bar, start), LAY = { tiles: "Tiles", classic: "Classic", spot: "Spotlight", slim: "Slim" };
  const first = (what, sample) => [...(set ? [["", "Suggested", sample]] : []), ["-", "Don't change", null]];
  const glassName = v => v === "hand" ? "Set by hand" : v.startsWith("for:") ? (S.outfits.sets.find(x => x.id === v.slice(4)) || {}).name : (S.outfits.bars.find(x => x.id === v) || {}).name;
  const lists = {
    theme: ["Theme", now.theme === "-" || !now.theme && !set ? "Don't change" : THEME(now.theme || set.theme).name, () => [...first("theme", set && (() => pic(colorsOf(set.theme)))), ...THEMES.filter(t => !Array.isArray(t)).concat(ownTheme()).map(t => [t.id, t.name, () => pic(colorsOf(t.id))])], () => pic(base)],
    bar: ["Taskbar", now.bar === "-" || !now.bar && !set ? "Don't change" : now.bar ? glassName(now.bar) : set.name, () => [...first("bar", set && (() => pic(base, set.bar))), ...S.outfits.sets.map(x => ["for:" + x.id, x.name, () => pic(base, x.bar)]), ...S.outfits.bars.map(x => [x.id, x.name, () => pic(base, { glass: x.glass, round: x.shape.round, split: x.shape.split })])], () => pic(base, o.bar || ownBar)],
    start: ["Start menu", now.start === "-" || !now.start && !set ? "Don't change" : now.start === "hand" ? LAY[o.start.style] + ", set by hand" : LAY[now.start || set.start.style], () => [...first("start", set && (() => pic(base, o.bar || ownBar, set.start))), ...S.outfits.styles.map(x => [x, LAY[x], () => pic(base, o.bar || ownBar, { style: x, fill: 60 })])], () => pic(base, o.bar || ownBar, o.start || (own && own.start))],
  };
  const row = ([what, [label, said, list, small]]) => {
    const open = lookOpen === what, head = el("button", { className: "lookrow", "aria-expanded": open, onclick: () => { lookOpen = open ? "" : what; drawSync(); } }, small(), el("span", {}, el("b", {}, label), el("small", {}, said)), icon(open ? "minus" : "plus"));
    return el("div", {}, head, ...(open ? [el("div", { className: "looklist" }, ...list().map(([v, n, make]) => el("button", { className: now[what] === v ? "on" : "", "aria-pressed": now[what] === v, onclick: () => choose(what, v) }, make ? make() : el("div", { className: "gscene none" }, "—"), n)))] : []));
  };
  // Every part can be tuned by hand. It is kept for this preset at once, like its lights.
  const bar9 = structuredClone(o.bar || ownBar), begin9 = structuredClone(o.start || (own && { style: own.start.style, fill: own.start.fill })), pc = v => Math.round(v) + "%";
  const tune = (at, v, over) => { const [, a, k] = at.split("/"); (a === "glass" ? bar9.glass : a === "start" ? begin9 : bar9)[k] = v; now[a === "start" ? "start" : "bar"] = "hand"; send("dress", { do: "tune", id, at, v }); if (over) drawSync.soon = setTimeout(drawSync, 260); };
  const pull = (label, at, lo, hi, v, turned) => { const s = slider(label, lo, hi, Math.round(turned ? 100 - v : v), pc, x => tune(at, turned ? 100 - x : x)); s.querySelector("input").addEventListener("change", e => e.target.blur()); return s; };

  const fine = bar9 && begin9 ? el("details", { className: "more looktune", open: lookBox.fine }, el("summary", {}, "Tune the taskbar and the Start menu"),
    pull("See-through", "/glass/solid", 0, 100, bar9.glass.solid, true), pull("Blur", "/glass/blur", 0, 100, bar9.glass.blur), pull("Bent edge", "/glass/bend", 0, 100, bar9.glass.bend), pull("Rainbow in the edge", "/glass/prism", 0, 100, bar9.glass.prism), pull("Light on the rim", "/glass/rim", 0, 100, bar9.glass.rim),
    pull("Shining line around it", "/glass/neon", 0, 100, bar9.glass.neon), pull("Colors drift", "/glass/flow", 0, 100, bar9.glass.flow), pull("Colors behind it", "/glass/vivid", 0, 200, bar9.glass.vivid), pull("Shadow", "/glass/shade", 0, 100, bar9.glass.shade), pull("Roundness", "/shape/round", 0, 100, bar9.round),
    glassWheel({ colors: { ...bar9.glass }, solid: bar9.glass.solid, neon: bar9.glass.neon, set: tune, drop: true, done: () => setTimeout(() => { if (view === "sync" && !glassWheel.held) drawSync(); }, 400) }),
    flip("Three drops", bar9.split, v => tune("/shape/split", v, true), "Start, programs and clock as separate pieces."), pull("Start menu: filled behind the writing", "/start/fill", 0, 100, begin9.fill)) : "";
  if (fine) fine.ontoggle = () => lookBox.fine = fine.open;
  const changed = now.theme || now.bar || now.start;
  return el("section", { className: "app lookbox" }, el("h3", {}, "Look"), el("p", { className: "hint" }, dress().off ? "Switched off: “Change the look with the sync preset” on the page of the presets." : `What IVY Toolbox, the taskbar and its Start menu wear while ${name} is on.`),
    ...Object.entries(lists).map(row), fine, ...(changed ? [button(set ? "Back to the suggested look" : "No look for this one", () => { if (mineAt < 0) delete S.cfg.sync.looks[id]; else S.mine.places[mineAt].dress = {}; lookOpen = ""; send("dress", { do: "reset", id }); })] : []));
}
let toastT;
function toast(text) { const t = $("#toast"); t.textContent = text; t.classList.add("show"); clearTimeout(toastT); toastT = setTimeout(() => t.classList.remove("show"), 1300); }

/* Bigger and smaller: everything at once */
const STEPS = [.5, .6, .7, .8, .9, 1, 1.1, 1.2, 1.3, 1.4, 1.5, 1.65, 1.8, 2, 2.25, 2.5];
function setZoom(z, quiet) {
  z = Math.max(.5, Math.min(2.5, Math.round(z * 100) / 100)); UI.zoom = z; send("zoom", { v: z }); drawZoom(); if (!quiet) toast("Size " + Math.round(z * 100) + "%");
}
const zoomBy = up => { const z = UI.zoom || 1; setZoom(up > 0 ? STEPS.find(s => s > z + .001) ?? 2.5 : [...STEPS].reverse().find(s => s < z - .001) ?? .5); };
function drawZoom() {
  const b = (n, t, f) => { const e = el("button", { className: "tiny", title: t, "aria-label": t, onclick: f }); e.append(icon(n)); return e; };
  $("#zoom").replaceChildren(b("minus", "Everything smaller (Ctrl + −)", () => zoomBy(-1)), el("button", { className: "now", title: "Back to 100% (Ctrl + 0)", onclick: () => setZoom(1) }, Math.round((UI.zoom || 1) * 100) + "%"), b("plus", "Everything bigger (Ctrl + +)", () => zoomBy(1)));
  const s = $("#zoomslider"); if (s && document.activeElement !== s) { s.value = Math.round((UI.zoom || 1) * 100); s.oninput.show(); }
}
addEventListener("wheel", e => { if (!e.ctrlKey) return; e.preventDefault(); e.stopPropagation(); const now = performance.now(); if (now - (zoomBy.at ?? -1e3) < 90) return; zoomBy.at = now; zoomBy(e.deltaY < 0 ? 1 : -1); }, { passive: false, capture: true });

/* Handles between the parts: pull, use the arrow keys, or double-click for the usual size */
function pull(grip) {
  const k = grip.dataset.pull, [name, usual, lo, hi] = SIZES[k], flat = grip.classList.contains("flat"), now = () => parseFloat(getComputedStyle(document.documentElement).getPropertyValue(name)) || usual;
  // The panel on the right grows to the left.
  const sign = k === "side" ? -1 : 1, set = v => {
    const room = k === "side" ? innerWidth - edgeOf() - 380 - (view === "frost" ? $("#cool").offsetWidth : 0) : k === "cool" ? innerWidth - edgeOf() - 380 - $("#knobs").offsetWidth : hi;
    v = Math.round(Math.max(lo, Math.min(hi, Math.max(lo, room), v))); (more().sizes ||= {})[k] = v; document.documentElement.style.setProperty(name, v + "px"); resized();
  };
  grip.title = "Pull to resize. Double-click for the usual size.";
  grip.onpointerdown = e => { if (e.button) return; grip.setPointerCapture(e.pointerId); const from = flat ? e.clientY : e.clientX, was = flat ? $("#stage").offsetHeight : now(); grip.classList.add("held"); document.body.classList.add("pulling"); document.body.style.cursor = flat ? "ns-resize" : "ew-resize";
    grip.onpointermove = m => set(was + ((flat ? m.clientY : m.clientX) - from) * sign); };
  grip.onpointerup = grip.onpointercancel = () => { if (!grip.onpointermove) return; grip.onpointermove = null; grip.classList.remove("held"); document.body.classList.remove("pulling"); document.body.style.cursor = ""; if (k === "menu") sizeDeco(), wake(); saveUi(); };
  grip.ondblclick = () => { delete (more().sizes || {})[k]; applySizes(); resized(); if (k === "menu") sizeDeco(), wake(); saveUi(); };
  grip.onkeydown = e => { const d = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -1, ArrowDown: 1 }[e.key]; if (!d) return; e.preventDefault(); set(now() + d * 16 * sign); saveUi(); };
}
const foldMenu = () => { if (innerWidth <= 980) { document.body.classList.toggle("menuopen"); narrow(); return drawFold(); } more().small = !more().small; applySizes(); drawFold(); sizeDeco(); wake(); resized(); saveUi(); };
function drawFold() { $("#fold").replaceChildren(icon(document.body.classList.contains("small") ? "unfold" : "fold")); }
$("#adjust").append(icon("panel"));
$("#adjust").onclick = () => { if (innerWidth <= 980) document.body.classList.toggle("drawer"); else { more().noside = !more().noside; applySizes(); saveUi(); resized(); } drawAdjust(); };
const drawAdjust = () => $("#adjust").setAttribute("aria-pressed", innerWidth <= 980 ? document.body.classList.contains("drawer") : !more().noside);

/* ---- the apps: how each one is called, how it is doing, and its switch and brightness */
const lightWords = () => { const st = S.strip || {}, c = S.cfg; return !c.on ? [null, "Off"] : st.other ? [false, "SyncLight has the light"] : !st.connected ? [false, "Light not found"] : st.button ? [false, "Light runs on its own"] : [true, mode(c.mode).name]; };
const sideWords = () => { const w = S.cfg.side.when, on = (S.strip || {}).side; return on ? [true, "Glowing now"] : w === "off" ? [null, "Off"] : [true, w === "on" ? "On" : "Ready for the next full-screen game"]; };
// IVY Keyboard is only there once it was switched on in the settings.
const there = v => v !== "keyboard" || !!S && K().active, appsOf = g => Object.keys(APPS).filter(v => APPS[v].group === g && there(v));
const APPS = {
  home: { name: "Home", icon: "home" },
  light: { name: "IVY Light", group: "Lights", icon: "light", about: "The light strip behind your main monitor", find: "strip lamp mode effect", words: lightWords, on: () => S.cfg.on, turn: v => { S.cfg.on = v; send("on", { v }); }, level: () => S.cfg.brightness, dim: v => { S.cfg.brightness = v; send("bright", { v }); } },
  side: { name: "Side Monitors", group: "Lights", icon: "side", about: "Your other monitors carry on the colors of the game", find: "ambilight glow screens", words: sideWords, on: () => S.cfg.side.when !== "off", turn: v => { const w = v ? "auto" : "off"; S.cfg.side.when = w; send("side_when", { v: w }); }, level: () => S.cfg.side.brightness, dim: v => { S.cfg.side.brightness = v; send("side_level", { v }); }, least: 0 },
  glow: { name: "IVY Glow", group: "Lights", icon: "glow", about: "The lights inside your PC: fans, cooler, graphics card, RAM", find: "pc rgb fan", words: () => pcWords(), on: () => G().on, turn: v => { G().on = v; saveGlow(); }, level: () => G().bright, dim: v => { G().bright = v; saveGlow(); } },
  halo: { name: "IVY Halo", group: "Lights", icon: "halo", about: "The LED strip on the walls of your room", find: "room wall bluetooth", words: () => { if ((S.room || {}).link === "on" && !H().on) return [null, "Off"]; const w = haloWords(), left = (S.room || {}).left; return [w[0], w[1] + (left != null ? ` · off in ${left} min` : "")]; }, on: () => H().on, turn: v => { H().on = v; saveHalo(); }, level: () => H().look.bright, dim: v => { ownLook(l => l.bright = v); markLooks(); } },
  frost: { name: "IVY Frost", group: "Screens", icon: "frost", about: "Loops, pictures and live numbers on your water cooler", find: "cooler pump water picture video gif", words: () => coolWords(), on: () => F().on, turn: v => { F().on = v; frostSave(); }, level: () => F().brightness, dim: v => { F().brightness = v; frostSave(); }, least: 5 },
  screen: { name: "IVY Bright", group: "Screens", icon: "screen", about: "The brightness of your monitors, together or one by one", find: "monitor brightness dim dark", words: () => [true, (S.screens || []).length + ((S.screens || []).length === 1 ? " monitor" : " monitors")] },
  bar: { name: "Floating Taskbar", group: "Screens", icon: "bar", about: "A taskbar and Start menu of liquid glass, on every monitor", find: "task bar dock start menu launcher icons size spacing auto hide glass acrylic liquid blur transparent see-through pill icons float mac start", words: () => { const b = S.bar || {}; return !b.there ? [null, "Not installed"] : b.runs ? [true, ((b.presets || []).find(p => p.id === b.cfg.preset) || { name: "On" }).name] : b.cfg.on ? [false, "Not running"] : [null, "Off"]; }, on: () => S.bar.cfg.on, turn: v => { S.bar.cfg.on = v; S.bar.runs = v; send("bar", { v }); } },
  taskbar: { name: "Taskbar Fix", group: "Screens", icon: "taskbar", about: "A hidden taskbar opens sooner, smoothly and without a jump, on every monitor", find: "task bar auto hide start menu pixels edge bottom distance smooth animation glide slide fade out all monitors displays", words: () => !S.cfg.taskbar.on ? [null, "Off"] : !(S.taskbar || {}).hides ? [null, "Windows does not hide the taskbar"] : [true, `Opens ${S.cfg.taskbar.reach} pixels from the bottom`], on: () => S.cfg.taskbar.on, turn: v => { S.cfg.taskbar.on = v; send("taskbar", { v: S.cfg.taskbar }); } },
  volume: { name: "IVY Volume", group: "Sound and devices", icon: "volume", about: "Scroll at the bottom of any monitor for the volume", find: "sound louder mute scroll", words: () => S.cfg.volume.on ? [true, "Scrolling is on"] : [null, "Off"], on: () => S.cfg.volume.on, turn: v => { S.cfg.volume.on = v; send("volume", { v: S.cfg.volume }); } },
  mouse: { name: "IVY Mouse", group: "Sound and devices", icon: "mouse", about: "Your mouse: buttons, DPI, macros and light", find: "gear dpi macro button polling", words: () => mouseWords() },
  keyboard: { name: "IVY Keyboard", group: "Sound and devices", icon: "keyboard", about: "Your keyboard: light for every key, other keys, layers and game mode", find: "gear remap layer macro rgb key game mode wasd", words: () => keyboardWords(), on: () => K().on && KL().on, turn: v => { if (v) K().on = true; KL().on = v; saveKeys(); },
    level: () => KL().show === "own" ? ((K().own || {}).bright ?? 5) * 20 : KL().bright, dim: v => { if (KL().show === "own" && K().own) K().own.bright = Math.round(v / 20); else KL().bright = v; saveKeys(); } },
  touch: { name: "IVY Touch", group: "Sound and devices", icon: "touch", about: "Your phone in a window: tap with the mouse, type with the keyboard", find: "phone android mirror scrcpy poco xiaomi screen wireless debugging adb screenshot record", words: () => touchWords() },
  ai: { name: "IVY AI", group: "Everything together", icon: "ai", about: "The Claude app in this window, with your chats and Claude Code", find: "claude code chat assistant anthropic artificial intelligence", words: () => aiWords() },
  sync: { name: "Sync Presets", group: "Everything together", icon: "sync", about: "One click sets the lights, the cooler and the whole look together", find: "my presets personal scene" },
  themes: { name: "Themes", icon: "themes", about: "Colors and sizes of this window", find: "color look pony dark light day night zoom size" },
  settings: { name: "Settings", icon: "settings", about: "The program, your light strip and all shortcuts", find: "options start windows" },
};
function drawMenu() {
  const go1 = v => { const b = el("button", { className: "go", "data-go": v, title: APPS[v].name + (APPS[v].about ? ": " + APPS[v].about : ""), onclick: () => go(v) }); b.append(icon(APPS[v].icon), el("span", {}, APPS[v].name), el("i", { className: "none" })); return b; };
  const kids = [go1("home"), go1("sync"), go1("ai")];
  for (const g of ["Lights", "Screens", "Sound and devices"]) kids.push(el("h3", {}, g), ...appsOf(g).map(go1));
  $("#links").replaceChildren(...kids); $("#footlinks").replaceChildren(go1("themes"), go1("settings"));
  $("#find").replaceChildren(icon("search"), el("span", {}, "Search"), el("kbd", {}, "Ctrl K"));
  $("#brand .home").onclick = () => go("home"); $("#fold").onclick = foldMenu; drawFold(); drawZoom(); drawDots();
}
function drawDots() {
  for (const b of document.querySelectorAll("#menu .go")) {
    const a = APPS[b.dataset.go], w = S && a.words ? a.words() : null, dot = b.lastElementChild;
    b.dataset.go === view ? b.setAttribute("aria-current", "page") : b.removeAttribute("aria-current");
    dot.className = !w ? "none" : w[0] ? "ok" : w[0] === null ? "" : "bad"; dot.title = w ? w[1] : "";
  }
}
// The top of a page is the same everywhere: name, how it is doing, brightness, switch.
{ const l = $("#hlevel"), i = el("input", { type: "range", min: 1, max: 100, "aria-label": "Brightness" }), o = el("output"); l.append(icon("screen"), i, o);
  i.oninput = () => { const a = APPS[view], v = +i.value; i.style.setProperty("--v", (v - i.min) / (100 - i.min) * 100 + "%"); o.textContent = v + "%"; a.dim(v); if (view === "light") drawTop(); };
  $("#hpower input").onchange = e => turn(view, e.target.checked); }
function drawHead() {
  if (!S) return; const a = APPS[view], w = a.words ? a.words() : null, i = $("#hlevel input");
  $("#hname").textContent = a.name; const st = $("#hstate"); st.firstElementChild.style.display = w ? "" : "none"; st.firstElementChild.className = "dot " + (!w || w[0] === null ? "" : w[0] ? "ok" : "bad"); st.lastElementChild.textContent = w ? w[1] : a.about || "";
  $("#hlevel").style.display = a.level ? "" : "none"; $("#hpower").style.display = a.on ? "" : "none";
  if (a.level && document.activeElement !== i) { i.min = a.least ?? 1; i.value = Math.round(a.level()); i.style.setProperty("--v", (i.value - i.min) / (100 - i.min) * 100 + "%"); i.nextElementSibling.textContent = i.value + "%"; }
  if (a.on) { $("#hpower input").checked = a.on(); $("#hpower span").textContent = a.on() ? "On" : "Off"; }
}
$("#hlevel input").addEventListener("change", e => e.target.blur());
$("#main").addEventListener("pointerdown", () => { if (document.body.classList.contains("menuopen")) foldMenu(); }, true);
function turn(v, on) { APPS[v].turn(on); again(); }
// Something needs you: one place for it, on every page.
function notice(say) {
  const n = $("#alert"), key = say ? say[0] + "|" + (say[1] || "") : ""; if (n.dataset.key === key) return;
  n.dataset.key = key; n.classList.toggle("show", !!say);
  n.replaceChildren(...(say ? [icon("warn"), el("span", {}, say[0]), ...(say[1] ? [button(say[1], say[2], "btn main")] : [])] : []));
}

/* ---- pages */
let view = "home", lightTab = null; const past = [];
const LARGE = ["light", "side", "glow", "halo", "mouse", "keyboard", "touch", "frost"]; // pages with a panel on the right
const PAGES = {
  ai: () => drawAi(),
  home: () => drawHome(true), light: () => { drawTabs(); drawGrid(); drawSide(); place(); drawTop(); }, side: () => { drawGrid(); drawSide(); }, frost: () => { drawShelves(); drawItems(); drawKnobs(); }, glow: () => drawGlowPage(), halo: () => drawHalo(),
  screen: () => drawScreen(), volume: () => drawVolume(), taskbar: () => drawTaskbar(), bar: () => drawBar(), mouse: () => { if (!mRec) drawMouse(); }, keyboard: () => { if (!mRec) drawKeyboard(); }, touch: () => drawTouch(), sync: () => drawSync(), themes: () => drawThemes(), settings: () => drawSettings(),
};
function go(v, back) {
  if (!PAGES[v] || S && !there(v)) v = "home";
  if (view === "light" && tab !== SIDE) lightTab = tab;
  if (v !== view && !back) { past.push(view); if (past.length > 30) past.shift(); }
  if (v !== view) stopRecording();
  if (v !== "halo") hTesting = "";
  view = v; document.body.dataset.view = v; document.body.classList.remove("drawer", "menuopen"); narrow(); drawFold(); document.body.toggleAttribute("data-side", LARGE.includes(v));
  for (const p of document.querySelectorAll(".page")) p.classList.toggle("open", p.dataset.page.split(" ").includes(v));
  send("view", { v }); drawAdjust(); if (!S) return;
  tab = v === "side" ? SIDE : lightTab; notice(null);
  drawHead(); PAGES[v](); drawDots(); sendSlot();
  if (v === "home") { sizeDeco(); wake(); } else drawArt();
  rise();
}
// Everything on the open page once more, after a change.
function again() { drawHead(); PAGES[view](); drawDots(); drawSaving(); }
const goBack = () => { const v = past.pop(); if (v) go(v, true); };
let sizeT = 0;
function resized() { if (sizeT) return; sizeT = requestAnimationFrame(() => { sizeT = 0; narrow(); drawFold(); drawAdjust(); if (!S) return; if (view === "home") drawHome(true); else if (view === "light") place(); else if (view === "side") drawDesk(); else if (view === "glow") { sizePc(); drawPc(); drawMonitor(); } else if (view === "themes") drawThemePictures(); }); }
let decoT;
addEventListener("resize", () => { resized(); clearTimeout(decoT); decoT = setTimeout(() => { if (glaze.on) applyGlass(); sizeDeco(); wake(); }, 60); });

/* ---- search: every page, light, preset, picture, theme and setting */
let foundAt = 0, foundList = [];
function everything() {
  const l = [], add = (name, what, ic, run, words = "") => l.push({ name, what, ic, run, words: (name + " " + what + " " + words).toLowerCase() });
  for (const v in APPS) if (there(v)) add(APPS[v].name, APPS[v].group || "Page", APPS[v].icon, () => go(v), (APPS[v].about || "") + " " + (APPS[v].find || ""));
  S.mine.places.forEach((p, i) => p.used && add(mineName(i), "My preset", "sync", () => mine("load", i), "personal"));
  for (const p of S.presets_sync) add(p.name, "Sync preset", "sync", () => send("preset", { id: p.id }), p.about);
  add("Next of my presets", "Action", "sync", () => mine("next"));
  for (const v in APPS) if (APPS[v].turn && there(v)) add(APPS[v].name + (APPS[v].on() ? ": turn off" : ": turn on"), "Action", APPS[v].icon, () => turn(v, !APPS[v].on()), "switch on off");
  add("Turn off screens", "Action", "screen", () => send("screen_off"), "monitors sleep");
  for (const m of S.modes) add(m.name, "Light mode", "light", () => { go("light"); tab = m.group; choose(m.id); drawTabs(); drawGrid(); drawSide(); }, m.group + " " + m.about);
  for (const e of S.library) add(e.name, "Cooler: " + e.group, "frost", () => { F().item = e.id; F().on = true; frostSave(); shelf = e.group; go("frost"); });
  add(glaze.on ? "Liquid glass off" : "Liquid glass on", "Look", "themes", () => setGlass({ on: !glaze.on }), "transparent glassy transparency blur water effects animation");
  for (const t of THEMES) if (t.id) add(t.name, "Theme", "themes", () => setTheme(t.id), t.about + " pony color");
  add(UI.day ? "Night colors" : "Day colors", "Theme", UI.day ? "moon" : "sun", () => setTheme(UI.theme, !UI.day), "dark light mode day night");
  add("Everything bigger", "Size", "plus", () => zoomBy(1), "zoom in"); add("Everything smaller", "Size", "minus", () => zoomBy(-1), "zoom out"); add("Usual size", "Size", "search", () => setZoom(1), "zoom reset 100%");
  if (TS().paired) add(TS().step === "closed" ? "Open the phone" : "Close the phone", "Action", "touch", () => touchDo(TS().step === "closed" ? "open" : "close"), "window mirror mobile");
  for (const w of ["Picture quality", "Keep the phone awake", "Phone sound on the PC", "Phone screen dark", "Pair a phone"]) add(w, "IVY Touch", "touch", () => go("touch"), "resolution frame rate always on top");
  if (K().active) add(K().game.on ? "Game mode: turn off" : "Game mode: turn on", "Action", "keyboard", () => { K().game.on = !K().game.on; saveKeys(); again(); toast(K().game.on ? "Game mode is on" : "Game mode is off"); }, "windows key alt tab");
  if (K().active) for (const [k, t] of KTABS) if (k !== "macros") add("Keyboard: " + t, "IVY Keyboard", "keyboard", () => { kTab = k; go("keyboard"); }, "layer remap rgb");
  for (const [t, name, words] of SETTINGS) add(name, "Setting", "settings", () => { setTab = t; go("settings"); }, words);
  return l;
}
function openFinder() {
  if (!S || $("#finder").open || mRec) return; const box = $("#finder"), i = box.querySelector("input"), all = everything();
  const draw = () => {
    const words = i.value.toLowerCase().split(/\s+/).filter(Boolean), points = x => { const n = x.name.toLowerCase(); return (n === words.join(" ") ? 0 : n.startsWith(words[0] || "") ? 1 : words.every(w => n.includes(w)) ? 2 : 3) + (x.what === "Theme" ? .2 : 0); };
    foundList = words.length ? all.filter(x => words.every(w => x.words.includes(w))).map((x, k) => [points(x), k, x]).sort((a, b) => a[0] - b[0] || a[1] - b[1]).map(x => x[2]).slice(0, 40) : all.slice(0, 24); foundAt = 0;
    $("#found").replaceChildren(...foundList.map((x, k) => { const b = el("button", { role: "option", "aria-selected": k === 0, onclick: () => use(k), onpointermove: () => mark(k) }); b.append(icon(x.ic), el("span", {}, x.name), el("small", {}, x.what)); return b; }), ...(foundList.length ? [] : [el("p", {}, "Nothing with that name. Try one word, such as “fan”, “purple” or “start”.")])); $("#found").scrollTop = 0;
  };
  const mark = k => { const b = $("#found").children; b[foundAt] && b[foundAt].setAttribute("aria-selected", false); foundAt = k; b[k] && b[k].setAttribute("aria-selected", true); };
  const use = k => { const x = foundList[k]; box.close(); if (x) x.run(); };
  i.value = ""; i.oninput = draw;
  i.onkeydown = e => { if (e.key === "Enter") { e.preventDefault(); use(foundAt); } const d = { ArrowDown: 1, ArrowUp: -1 }[e.key]; if (d && foundList.length) { e.preventDefault(); mark((foundAt + d + foundList.length) % foundList.length); $("#found").children[foundAt].scrollIntoView({ block: "nearest" }); } };
  box.onclick = e => { if (e.target === box) box.close(); }; draw(); box.showModal(); i.focus();
}
$("#find").onclick = openFinder;
addEventListener("keydown", e => {
  if (e.defaultPrevented) return; const c = e.ctrlKey && !e.altKey && !e.metaKey;
  const run = c && ["+", "="].includes(e.key) ? () => zoomBy(1) : c && ["-", "_"].includes(e.key) ? () => zoomBy(-1) : c && e.code === "Digit0" || c && e.code === "Numpad0" ? () => setZoom(1) : c && ["k", "f"].includes(e.key.toLowerCase()) ? openFinder : c && e.key.toLowerCase() === "b" ? foldMenu
    : c && e.key === "," ? () => go("settings") : e.altKey && !e.ctrlKey && e.key === "ArrowLeft" ? goBack : e.key === "Escape" && document.body.classList.contains("drawer") ? () => { document.body.classList.remove("drawer"); drawAdjust(); } : null;
  if (run) { e.preventDefault(); run(); }
});
addEventListener("mouseup", e => { if (e.button === 3 && !mRec) { e.preventDefault(); goBack(); } });

/* ---- IVY Bright */
function setLevel(v) { S.cfg.screen.level = v; send("screen_level", { v }); }
function drawScreen() {
  const c = S.cfg.screen, i = $("#pscreen .all input[type=range]"), held = document.activeElement;
  // While one monitor is being dragged, only the numbers go along.
  if (held && held.matches("#pscreen .one input[type=range]")) return;
  const chips = () => { for (const b of document.querySelectorAll("#pscreen .chips button")) b.setAttribute("aria-pressed", b.textContent === S.cfg.screen.level + "%"); $("#pscreen .huge").textContent = S.cfg.screen.level + "%"; };
  // While the slider is being dragged, the page is not rebuilt under the pointer.
  if (i && document.activeElement === i) { i.value = c.level; i.style.setProperty("--v", c.level + "%"); i.parentElement.querySelector("output").textContent = c.level + "%"; return chips(); }
  const bar = slider("Brightness of all monitors", 0, 100, c.level, v => v + "%", v => { setLevel(v); chips(); ones(); }), list = S.screens || [];
  bar.classList.add("all");
  const one = m => { m.level ??= c.level; const s = slider(m.name + (m.real ? "" : " (dark layer)"), 0, 100, m.level, v => v + "%", v => { m.level = v; (c.own ||= {})[m.id] = v - c.level; send("screen_one", { id: m.id, v }); }); s.classList.add("one"); s.querySelector("input").addEventListener("change", e => { e.target.blur(); drawScreen(); }); return s; };
  const rows = list.map(one), ones = () => list.forEach((m, n) => { m.level = clampTo(c.level + ((c.own || {})[m.id] || 0), 0, 100); const e = rows[n].querySelector("input"); e.value = m.level; e.style.setProperty("--v", m.level + "%"); rows[n].querySelector("output").textContent = m.level + "%"; });
  $("#pscreen").replaceChildren(el("div", { className: "tool" },
    el("section", { className: "box" }, el("div", { className: "huge" }, c.level + "%"), bar,
      el("div", { className: "chips" }, ...[100, 60, 30, 10, 0].map(v => el("button", { "aria-pressed": v === c.level, onclick: () => { setLevel(v); bar.querySelector("input").blur(); drawScreen(); } }, v + "%"))),
      el("p", { className: "hint" }, "Scroll over the IVY Toolbox icon next to the clock to change it, or right-click the icon.")),
    el("section", { className: "box" }, el("h2", {}, "Each monitor"), ...rows,
      el("p", { className: "hint" }, "The slider for all of them moves these along, and each keeps its difference."),
      ...(list.some(m => m.level !== c.level) ? [el("div", { className: "tools" }, button("All the same again", () => { c.own = {}; list.forEach(m => m.level = c.level); send("screen_same"); drawScreen(); }))] : []),
      list.some(m => !m.real) ? el("p", { className: "hint" }, "A monitor with a dark layer does not take brightness commands over its cable. If its own menu has a DDC/CI switch, turn that on.") : "",
      el("div", { className: "tools" }, button("Turn off screens", () => send("screen_off"))))));
}

/* ---- IVY Volume */
function drawVolume() {
  const c = S.cfg.volume, save = () => send("volume", { v: c });
  $("#pvolume").replaceChildren(el("div", { className: "tool" }, el("section", { className: "box" }, el("h2", {}, "How it works"),
      el("p", { className: "hint" }, "Point at the taskbar, or at the bottom edge of any monitor, and turn the mouse wheel: up is louder, down is quieter, 2 at a time.")),
    el("section", { className: "box" }, el("h2", {}, "Where and how"),
      flip("Bottom edge of every monitor", c.edges, v => { c.edges = v; save(); }, "Also where there is no taskbar, and over full-screen games and videos."),
      flip("Alt + scroll in games", c.alt, v => { c.alt = v; save(); }, "For games that hide the pointer and keep it to themselves: hold Alt and scroll."),
      flip("Ctrl + scroll mutes", c.ctrl_mute, v => { c.ctrl_mute = v; save(); }, "Hold Ctrl and scroll down to mute, up to unmute."))));
}

/* ---- Floating Taskbar */
function drawBar() {
  const b = S.bar, page = $("#pbar"); if (glassWheel.held || keyRow.on && page.contains(document.activeElement)) return; if (document.activeElement && document.activeElement.matches("#pbar input[type=range]")) return;
  if (!b || !b.there) return page.replaceChildren(el("div", { className: "tool" }, el("section", { className: "box" }, el("p", { className: "hint", style: "margin-top:0" }, 'The file "IVY Bar.exe" is missing next to IVY Toolbox. It is part of the download.'))));
  const c = b.cfg, g = c.glass, s = c.shape, set = (at, v) => { const [, o, k] = at.split("/"); k ? c[o][k] = v : c[o] = v; send("bar_set", { at, v }); }, now = (at, v) => { set(at, v); drawBar(); };
  const knob = (label, lo, hi, v, show, on) => { const k = slider(label, lo, hi, v, show, on); k.querySelector("input").addEventListener("change", e => e.target.blur()); return k; }, pc = v => Math.round(v) + " %";
  const px = v => Math.round(v) + " pixels", t = c.start, choice = (words, sure, act) => { const e = button(words, act, "btn" + (sure ? " main" : "")); e.setAttribute("aria-pressed", sure); return e; };
  page.replaceChildren(el("div", { className: "tool wide" },
    el("section", { className: "box" }, el("h2", {}, "Looks"), el("div", { className: "glooks" }, ...b.presets.map(p => el("button", { className: p.id === c.preset ? "on" : "", title: p.about, "aria-pressed": p.id === c.preset, onclick: () => { c.preset = p.id; c.glass = { ...p.glass }; c.shape = { ...p.shape }; send("bar_look", { id: p.id }); drawBar(); drawHead(); } }, glassSample(p), p.name)))),
    el("section", { className: "box" }, el("h2", {}, "The glass"),
      knob("See-through", 0, 100, 100 - g.solid, pc, v => set("/glass/solid", 100 - v)), knob("Blur", 0, 100, g.blur, pc, v => set("/glass/blur", v)), knob("Bent edge", 0, 100, g.bend, pc, v => set("/glass/bend", v)), knob("Rainbow in the edge", 0, 100, g.prism, pc, v => set("/glass/prism", v)), knob("Light on the rim", 0, 100, g.rim, pc, v => set("/glass/rim", v)), knob("Colors behind it", 0, 200, g.vivid, pc, v => set("/glass/vivid", v)),
      ),
    el("section", { className: "box" }, el("h2", {}, "Color"), el("p", { className: "hint", style: "margin-top:0" }, "Pull the dot on the wheel, or type a color code. With the strength all the way up the glass has exactly this color; further down more of what is behind it shines through."),
      glassWheel({ colors: { ...g }, solid: g.solid, neon: g.neon, set, drop: true, done: () => setTimeout(() => { if (view === "bar") drawBar(); }, 350) })),
    el("section", { className: "box" }, el("h2", {}, "Icons"),
      knob("Icon size", 16, 80, s.icon, px, v => set("/shape/icon", v)), knob("Distance between icons", 0, 40, s.space, px, v => set("/shape/space", v)), knob("Room at the ends of the bar", 0, 40, s.ends, px, v => set("/shape/ends", v)), knob("Marks under open apps", 0, 8, s.dots, v => v ? px(v) : "None", v => set("/shape/dots", v)), knob("Size of the clock", 60, 160, s.clock, pc, v => set("/shape/clock", v))),
    el("section", { className: "box" }, el("h2", {}, "The bar"),
      knob("Height", 40, 88, s.tall, px, v => set("/shape/tall", v)), knob("Roundness", 0, 100, s.round, pc, v => set("/shape/round", v)), knob("Icons grow under the pointer", 0, 100, s.grow, pc, v => set("/shape/grow", v)),
      flip("Three drops", s.split, v => now("/shape/split", v), "Start, programs and clock are separate pieces that flow into each other."), flip("From side to side", s.wide, v => now("/shape/wide", v), "As long as the monitor."), flip("Only the icons", s.slim, v => now("/shape/slim", v), "Without search, volume and date.")),
    el("section", { className: "box" }, el("h2", {}, "Start menu"),
      flip("Glass Start menu", t.on, v => now("/start/on", v), "It always wears the look of the bar. Off: the button opens the Start menu of Windows."),
      ...(t.on ? [el("div", { className: "row" }, ...[["tiles", "Tiles"], ["classic", "Classic"], ["spot", "Spotlight"], ["slim", "Slim"]].map(([id, n]) => choice(n, t.style === id, () => now("/start/style", id)))),
        knob("Icons in a row", 3, 10, t.cols, v => Math.round(v), v => set("/start/cols", v)), knob("Icon size", 28, 72, t.size, px, v => set("/start/size", v)), knob("Filled behind the writing", 0, 100, t.fill, pc, v => set("/start/fill", v)),
        flip("The Windows key opens it", t.key, v => now("/start/key", v), "Pressed alone. Win+E, Win+L and all other shortcuts stay as they are, and games in full screen get the key untouched. While a program with administrator rights is in front, Windows opens its own menu."),
        flip("In the middle of the monitor", t.middle, v => now("/start/middle", v)), flip("Names under the icons", t.names, v => now("/start/names", v)), flip("Most used apps", t.used, v => now("/start/used", v)), flip("Folders", t.places, v => now("/start/places", v)), flip("Power buttons", t.power, v => now("/start/power", v))] : [])),
    el("section", { className: "box" }, el("h2", {}, "Hide and place"),
      flip("Keep it on the screen", c.stay || c.hide === "never", v => { if (!v && c.hide === "never") now("/hide", "always"); now("/stay", v); }, "It does not hide until you switch this off again. The pin on the bar does the same."),
      keyRow(c.stay_key, "bar_key", k => c.stay_key = k, b.key_ok === false ? "Another program already uses this one. Click to pick another." : "Keeps the bar on the screen or lets it hide again, from anywhere."),
      el("div", { className: "row" }, choice("Hides by itself", c.hide === "always", () => now("/hide", "always")), choice("Hides when a window covers it", c.hide === "overlap", () => now("/hide", "overlap")), choice("Never hides", c.hide === "never", () => now("/hide", "never"))),
      el("p", { className: "hint" }, "Hidden, it comes back when the pointer is this close to the bottom of the monitor. It stays away from full-screen games and videos."),
      knob("Opens this far from the bottom", 2, 200, c.reach, px, v => set("/reach", v)), knob("Floats this high above the bottom", 0, 160, c.gap, px, v => set("/gap", v)), knob("Speed", 0, 100, c.pace, pc, v => set("/pace", v)), knob("Stays when the pointer leaves", 0, 3000, c.linger, v => (v / 1000).toFixed(1) + " seconds", v => set("/linger", v)),
      flip("Hide the Windows taskbar", c.alone, v => now("/alone", v), "It stays away on every monitor while this one runs, and comes back when it is closed. The arrow next to the volume shows it for a moment, with the icons next to its clock."),
      flip("On every monitor", c.everywhere, v => now("/everywhere", v)), flip("Show in screenshots", c.shots, v => now("/shots", v), "Real glass has to leave itself out of every picture of the screen. With this on, it uses the simpler acrylic of Windows and can be photographed.")),
    el("section", { className: "box" }, el("h2", {}, "Good to know"), el("p", { className: "hint", style: "margin-top:0" }, "Right-click the bar for its menu and a right-click on a program for its windows. Drag pinned programs to sort them, turn the wheel over the bar for the volume, press the wheel on a program to open another window of it. "))));
}

/* ---- Taskbar Fix */
function drawTaskbar() {
  const c = S.cfg.taskbar, t = S.taskbar || {}, save = () => { send("taskbar", { v: c }); drawHead(); };
  // While the slider is being dragged, the page is not rebuilt under the pointer.
  if (document.activeElement && document.activeElement.matches("#ptaskbar input[type=range]")) return;
  const far = slider("Distance from the bottom", t.least || 2, t.most || 150, c.reach, v => v + " pixels", v => { c.reach = v; save(); });
  const smooth = (label, key) => { const s = slider(label, 0, t.glide || 800, c[key], v => v ? (v / 1000).toFixed(2) + " seconds" : "Off", v => { c[key] = v; save(); }); s.querySelector("input").step = 10; return s; };
  const soft = smooth("Slide-in smoothness", "glide"), out = smooth("Fade-out smoothness", "fade");
  for (const s of [far, soft, out]) s.querySelector("input").addEventListener("change", e => e.target.blur());
  $("#ptaskbar").replaceChildren(el("div", { className: "tool" },
    t.hides ? "" : el("section", { className: "box" }, el("p", { className: "hint", style: "margin-top:0" }, 'Windows is not set to hide the taskbar, so there is nothing to do here. Right-click the taskbar, open Taskbar settings, then Taskbar behaviors, and switch on "Automatically hide the taskbar".')),
    el("section", { className: "box" }, el("h2", {}, "When it opens"), far,
      el("p", { className: "hint" }, "The taskbar opens when the pointer comes this close to the bottom of a monitor. Higher opens it sooner. Every change counts at once, so you can try it while you set it.")),
    (t.monitors || 1) > 1 ? el("section", { className: "box" }, el("h2", {}, "Where"),
      flip("On every monitor", t.all, v => { t.all = v; send("taskbar_all", { v }); }, "This is the switch “Show my taskbar on all displays” of Windows. Every setting on this page counts for all of them.")) : "",
    el("section", { className: "box" }, el("h2", {}, "How it comes and goes"), soft,
      el("p", { className: "hint" }, "The taskbar glides up. Further right is slower and softer, all the way left it is there at once."), out,
      el("p", { className: "hint" }, "When the pointer leaves, the taskbar sinks and fades. All the way left Windows closes it its own way."),
      flip("Without the jump", c.steady, v => { c.steady = v; save(); }, "When the monitor below has another scaling, Windows first shows the taskbar in the wrong size. This shows it only once it is right."),
      el("p", { className: "hint" }, "It stays closed over full-screen games and videos."))));
}

/* ---- home */
// What is on right now, in words and colors.
function nowOn() {
  const at = S.mine.at; if (at != null) { const p = S.mine.places[at]; return [mineName(at), p.colors || [], "My preset"]; }
  const p = S.presets_sync.find(presetOn); if (p) return [p.name, presetColors(p), "Sync preset"];
  return [S.cfg.on ? mode(S.cfg.mode).name : "Lights off", S.cfg.on && !mixed(mode(S.cfg.mode)) ? colors(mode(S.cfg.mode)) : [], "Light strip"];
}
const fade = l => l.length > 1 ? `linear-gradient(135deg,${l.join(",")})` : l[0] || "linear-gradient(135deg,#ff2d6f,#ffc400,#00e0a0,#3a7bff)";
const SEES = {
  light: () => [el("canvas", { id: "homeglow" }), el("span", { className: "mon" })], side: () => [el("span", { id: "homedesk" })], glow: () => [el("canvas", { id: "homepc" })], halo: () => [el("i", { className: "led", id: "homehalo" })],
  frost: () => [el("span", { className: "pump" }, el("img", { id: "homecool", alt: "" }))], screen: () => [el("span", { className: "big", id: "homelevel" })], volume: () => [icon("volume")], taskbar: () => [icon("taskbar")], bar: () => [icon("bar")], mouse: () => { const s = el("span", { style: "display:contents" }); s.innerHTML = mousePic(null); return [s]; }, keyboard: () => { setTimeout(drawBoardGlow); return [el("canvas", { id: "homekeys", width: 480, height: 150 })]; },
  touch: () => { const s = el("span", { className: "phonepic", id: "homephone" }); s.innerHTML = PHONEPIC; return [s]; },
};
function drawTiles() {
  const kids = [];
  for (const g of ["Lights", "Screens", "Sound and devices"]) { const list = appsOf(g); kids.push(el("section", { style: "--n:" + list.length }, el("h2", { className: "group" }, g), el("div", { className: "tiles" }, ...list.map(v => {
    const a = APPS[v], t = el("article", { className: "tile" }, el("button", { className: "open", title: a.about, onclick: () => go(v) }, el("span", { className: "see room" }, ...SEES[v]()), el("span", { className: "words" }, el("b", {}, a.name), el("span", { className: "state", id: "h_" + v }, el("i", { className: "dot" }), el("span", {})))));
    if (a.on) { const i = el("input", { type: "checkbox", id: "t_" + v, "aria-label": a.name + " on or off" }); i.onchange = () => turn(v, i.checked); t.append(i); }
    return t;
  })))); }
  $("#tiles").replaceChildren(...kids);
}
let homeKey = "";
function drawHome(whole) {
  if (!$("#h_light")) drawTiles();
  for (const v in APPS) { const a = APPS[v], e = $("#h_" + v); if (!e) continue; const w = a.words(); e.firstElementChild.className = "dot " + (w[0] === null ? "" : w[0] ? "ok" : "bad"); e.lastElementChild.textContent = w[1]; e.title = w[1]; const t = $("#t_" + v); if (t) t.checked = a.on(); }
  haloLamp($("#homehalo")); $("#homelevel").textContent = S.cfg.screen.level + "%"; $("#homephone").classList.toggle("on", TS().step === "open");
  const [name, , what] = nowOn(), used = S.mine.places.flatMap((p, i) => p.used ? [i] : []), key = JSON.stringify([name, what, S.mine, S.cfg.sync.before != null]);
  if (key !== homeKey) {
    homeKey = key;
    $("#now").replaceChildren(el("div", {}, el("small", {}, "On now · " + what), el("h1", {}, name), el("p", {}, used.length ? "Pick one of your presets, or open an app below." : "Pick a preset for everything at once, or open an app below.")),
      el("div", { className: "tools" }, ...(used.length > 1 ? [button("Next preset", () => mine("next"))] : []), ...(S.mine.at == null && S.cfg.sync.before ? [button("Back to how it was", () => send("preset_off"))] : []), button("All presets", () => { syncTab = used.length ? "mine" : "ready"; editing = null; go("sync"); })));
    $("#places").replaceChildren(...(used.length ? used.map(i => el("button", { className: "btn", "aria-pressed": S.mine.at === i, onclick: () => mine("load", i) }, el("i", { style: "background:" + fade(S.mine.places[i].colors || []) }), mineName(i)))
      : S.presets_sync.slice(0, 5).map(p => el("button", { className: "btn", "aria-pressed": presetOn(p), onclick: () => send("preset", { id: p.id }) }, el("i", { style: "background:" + fade(presetColors(p)) }), p.name))));
  }
  const L = $("#levels"); if (!L.contains(document.activeElement) || !L.children.length) {
    const s = (v, label) => { const a = APPS[v], e = slider(label, a.least ?? 1, 100, Math.round(a.level()), x => x + "%", a.dim); e.querySelector("input").addEventListener("change", x => x.target.blur()); return e; }, m = slider("Monitors", 0, 100, S.cfg.screen.level, v => v + "%", v => { setLevel(v); $("#homelevel").textContent = v + "%"; }); m.querySelector("input").addEventListener("change", x => x.target.blur());
    L.replaceChildren(m, s("light", "Light strip"), s("side", "Side monitors"), s("glow", "PC lights"), s("frost", "Cooler"), s("halo", "Room"));
  }
  if (!whole) return;
  const ds = S.displays, box = $("#homedesk"), l = Math.min(...ds.map(d => d.x)), t = Math.min(...ds.map(d => d.y)), r = Math.max(...ds.map(d => d.x + d.w)), b = Math.max(...ds.map(d => d.y + d.h));
  const see = box.parentElement, z = Math.min(see.clientWidth * .84 / (r - l), see.clientHeight * .76 / (b - t));
  box.style.width = (r - l) * z + "px"; box.style.height = (b - t) * z + "px"; maps = {};
  box.replaceChildren(...ds.map(d => { const cv = el("canvas", { width: 1, height: 1 }); maps[d.name] = cv; Object.assign(cv.style, { left: (d.x - l) * z + 2 + "px", top: (d.y - t) * z + 2 + "px", width: d.w * z - 4 + "px", height: d.h * z - 4 + "px" }); return cv; }));
  drawHomePc(); drawHomeGlow(); drawBoardGlow();
}
function drawHomeGlow() {
  const cv = $("#homeglow"), W = cv.clientWidth, H = cv.clientHeight; if (!W || !frame) return;
  if (cv.width !== W >> 1) { cv.width = W >> 1; cv.height = H >> 1; }
  const g = cv.getContext("2d"), m = $(".tile .mon"), w = m.offsetWidth, h = m.offsetHeight, x0 = (W - w) / 2, y0 = (H - h) / 2, c = S.cfg;
  g.setTransform(.5, 0, 0, .5, 0, 0); g.clearRect(0, 0, W, H);
  const n = c.left + c.top + c.right + c.bottom, dab = (i, x, y, a, b) => { g.fillStyle = `rgb(${frame[i * 3]},${frame[i * 3 + 1]},${frame[i * 3 + 2]})`; g.fillRect(x - a / 2, y - b / 2, a, b); };
  if (frame.length < n * 3) return;
  let i = 0; const t = 54;
  for (let k = 0; k < c.left; k++, i++) dab(i, x0 - 4, y0 + h * (1 - (k + .5) / c.left), t, h / c.left + 1);
  for (let k = 0; k < c.top; k++, i++) dab(i, x0 + w * (k + .5) / c.top, y0 - 4, w / c.top + 1, t);
  for (let k = 0; k < c.right; k++, i++) dab(i, x0 + w + 4, y0 + h * (k + .5) / c.right, t, h / c.right + 1);
  for (let k = 0; k < c.bottom; k++, i++) dab(i, x0 + w * (1 - (k + .5) / c.bottom), y0 + h + 4, w / c.bottom + 1, t);
}

const F = () => S.cfg.frost, O = () => F().overlay;
const frostSave = () => send("frost", { v: F() });
const look = () => (F().looks[F().item] = { zoom: 1, x: 0, y: 0, turn: 0, mirror: false, flip: false, ends: "auto", speed: 1, ...F().looks[F().item] });
const entry = id => S.library.find(e => e.id === id);
const url = (what, id) => "http://ivy.localhost/" + what + "/" + encodeURIComponent(id);
const WHAT = [["cpu_temp", "CPU temperature"], ["cpu", "CPU usage"], ["cpu_mhz", "CPU speed"], ["gpu_temp", "GPU temperature"], ["gpu", "GPU usage"], ["gpu_mhz", "GPU speed"], ["vram", "VRAM in use"], ["vram_gb", "VRAM in GB"], ["mem", "Memory in use"], ["mem_gb", "Memory in GB"], ["time", "Time"], ["time12", "Time, 12 hours"], ["date", "Date"], ["weekday", "Weekday"], ["text", "Your own text"]];
let shelf = null, knob = "pic", picked = -1;
const starIcon = '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"><path d="M12 3.5l2.6 5.4 5.9.8-4.3 4.1 1 5.9L12 16.9l-5.2 2.8 1-5.9L3.500 9.700l5.900-.8z"/></svg>';

function coolWords() {
  const c = S.cool || {};
  if (!F().on) return [null, "Off"];
  if (c.trcc) return [false, "TRCC has the cooler"];
  if (c.on) return [true, (entry(F().item) || {}).name || "Playing"];
  return [false, c.error === "missing" ? "Cooler not found" : c.error ? "Cannot reach the cooler" : "Connecting…"];
}
function drawCool() {
  const c = S.cool || {}, e = entry(F().item);
  $("#coolname").textContent = e ? e.name : "Nothing chosen";
  if (view !== "frost") return;
  notice(c.trcc && F().on ? ["TRCC is open and holds the cooler.", "Close TRCC", () => send("close_trcc")]
    : c.error === "missing" && F().on ? ["Check the cooler's USB plug inside the PC. It connects by itself."] : c.error && F().on && !c.on ? [c.error + " If TRCC is still open, quit it from its tray icon."] : c.note ? [c.note] : null);
}
function drawCoolKnobs() {
  const f = F();
  $("#coolknobs").replaceChildren(
    el("div", { className: "row" }, el("div", { className: "top" }, el("span", {}, "Turn the whole screen"), el("output", {}, f.mount * 90 + "°")),
      el("div", { className: "pair" }, button("↺ Left", () => { f.mount = (f.mount + 3) % 4; frostSave(); drawCoolKnobs(); }), button("↻ Right", () => { f.mount = (f.mount + 1) % 4; frostSave(); drawCoolKnobs(); }))),
    el("p", { className: "hint" }, "Use this if the picture sits sideways on the cooler. This preview always stays upright."));
}
function drawShelves() {
  const groups = [...new Set(S.library.map(e => e.group))], order = ["Favorites", "My Files", "Claude", "IVY Loops", ...groups.filter(g => !["My Files", "Claude", "IVY Loops"].includes(g))];
  if (S.frames.length) order.push("Frames");
  shelf = order.includes(shelf) ? shelf : (entry(F().item) || {}).group || "IVY Loops";
  $("#shelves").replaceChildren(...order.map(g => el("button", { role: "tab", "aria-selected": g === shelf, onclick: () => { shelf = g; drawShelves(); drawItems(); $("#items").scrollTop = 0; } }, g)));
}
function drawItems() {
  const f = F(), box = $("#items"), kids = [];
  if (shelf === "Frames") {
    kids.push(el("p", { className: "empty", style: "padding:0 0 4px" }, "TRCC's frames with their own numbers. They lie over whatever is playing."));
    const none = el("button", { className: "pick", onclick: () => { O().frame = ""; O().items = structuredClone(S.presets[0].items); O().preset = S.presets[0].id; frostSave(); drawItems(); drawKnobs(); } }, el("span", { className: "sq", style: "display:grid;place-items:center" }, el("span", { style: "position:static;width:auto;height:auto;color:var(--soft)" }, "None")), el("span", { className: "name" }, "No frame"));
    kids.push(el("div", { className: "pic1" + (O().frame ? "" : " sel") }, none));
    for (const id of S.frames) kids.push(el("div", { className: "pic1" + (O().frame === id ? " sel" : "") }, el("button", { className: "pick", onclick: () => { knob = "over"; picked = -1; send("frost_frame", { id }); } }, el("span", { className: "sq" }, el("img", { src: url("thumb", "frame:" + id), loading: "lazy", alt: "" })), el("span", { className: "name" }, "Frame " + id.replace(/^0+(?=\d)/, "")))));
    return box.replaceChildren(...kids);
  }
  const list = shelf === "Favorites" ? f.favs.map(entry).filter(Boolean) : S.library.filter(e => e.group === shelf);
  if (shelf === "My Files") {
    const b = (S.cool || {}).busy;
    const a = el("button", { className: "adder", id: "adder", onclick: () => send("frost_add") }, el("b", {}, b ? "Adding " + b[0] : "Add pictures, GIFs or videos"), b ? "This can take a moment for long videos." : "Click to choose, or drop files anywhere in this window. PNG, JPG, GIF, WebP, BMP, MP4, MOV, MKV, AVI and more.");
    if (b) a.append(el("div", { className: "progress" }, el("i", { style: `width:${Math.max(4, b[1] * 100)}%` })));
    kids.push(a);
    for (const w of (S.cool || {}).wrong || []) kids.push(el("p", { className: "wrong" }, w));
  }
  for (const e of list) {
    const img = el("img", { src: url("thumb", e.id), loading: "lazy", alt: "" }), sq = el("span", { className: "sq" }, img), fav = f.favs.includes(e.id);
    const star = el("button", { className: "star", "aria-pressed": fav, title: fav ? "Remove from favorites" : "Add to favorites", "aria-label": "Favorite: " + e.name });
    star.innerHTML = starIcon; star.onclick = () => { f.favs = fav ? f.favs.filter(i => i !== e.id) : [...f.favs, e.id]; frostSave(); drawItems(); };
    const card = el("div", { className: "pic1" + (e.id === f.item ? " sel" : "") }, el("button", { className: "pick", title: e.name, onclick: () => { f.item = e.id; f.on = true; frostSave(); drawItems(); drawKnobs(); drawHead(); drawDots(); } }, sq, el("span", { className: "name" }, e.name)), star);
    if (!e.still) {
      // Moves while the pointer is on it.
      card.onpointerenter = () => { if (e.id.startsWith("screen:")) return; const v = el("video", { src: url("play", e.id), muted: true, loop: true, autoplay: true, playsInline: true }); sq.append(v); };
      card.onpointerleave = () => sq.querySelector("video")?.remove();
    }
    if (e.group === "My Files") card.append(el("button", { className: "del", title: "Remove from the library. Your original file stays.", "aria-label": "Remove " + e.name, onclick: () => send("frost_remove", { id: e.id }) }, "×"));
    kids.push(card);
  }
  if (!list.length && shelf === "Favorites") kids.push(el("p", { className: "empty" }, "Nothing here yet. Point at any picture and press its star."));
  box.replaceChildren(...kids);
}
function drawKnobs() {
  drawCoolKnobs(); drawCool();
  const f = F(), l = look(), o = O(), e = entry(f.item) || {}, kids = [], pc = v => v + "%";
  kids.push(el("div", { className: "two", role: "tablist" }, ...[["pic", "Picture"], ["over", "Overlay"]].map(([k, n]) => el("button", { role: "tab", "aria-selected": knob === k, onclick: () => { knob = k; drawKnobs(); } }, n))));
  const chips = (list, now, on) => el("div", { className: "chips" }, ...list.map(([k, n, t]) => el("button", { "aria-pressed": k === now, title: t || "", onclick: () => on(k) }, n)));
  const color = (label, key) => { const i = el("input", { type: "color", value: o[key], "aria-label": label }); i.oninput = () => { o[key] = i.value; frostSave(); }; return el("label", {}, el("div", { className: "sw" }, i), label); };
  if (knob === "pic") {
    if (f.item === "screen:ambience") kids.push(field("Look", [["", "Same as IVY Glow"], ...SCREEN_LOOKS], f.screen_look, v => { f.screen_look = v; frostSave(); }),
      el("p", { className: "hint" }, "Softness, color boost and calm are the ones of IVY Glow's screen ambience."));
    if (f.item === "screen:glow") kids.push(el("p", { className: "hint" }, "Linked with IVY Glow: the cooler shows the same colors as the lights in your PC and moves with them."));
    if (f.item === "screen:disco") kids.push(el("p", { className: "hint" }, "Fog with laser beams behind it, in the colors of the lights in your PC. It listens to the sound your PC plays: the bass moves the wide beams and the fog, the treble the thin beams."));
    if (f.item === "screen:glow") kids.push(slider("Smoothing", 0, 100, Math.round(f.calm ?? 50), pc, v => { f.calm = v; frostSave(); }), el("p", { className: "hint" }, CALM));
    if (f.item === "screen:spin") kids.push(el("p", { className: "hint" }, "One light turning in step with your fans. Its color, speed and tail are the ones of Spin."));
    const save = () => { frostSave(); };
    if (!e.still && !f.item.startsWith("screen:")) kids.push(el("h3", { style: "margin-top:4px" }, "Where the loop starts over"), chips([["auto", "Automatic", "Blends only if there would be a jump"], ["blend", "Blend", "The end melts into the beginning"], ["back", "There and back", "Forwards, then backwards"], ["plain", "Hard cut", "Exactly as in the file"]], l.ends, k => { l.ends = k; save(); drawKnobs(); }),
      slider("Speed", 25, 300, Math.round(l.speed * 100), pc, v => { l.speed = v / 100; save(); }));
    kids.push(slider("Zoom", 50, 400, Math.round(l.zoom * 100), pc, v => { l.zoom = v / 100; save(); }),
      el("div", { className: "pair", style: "margin:14px 0" }, button("↻ Turn", () => { l.turn = (l.turn + 1) % 4; save(); }), button("Center", () => { l.x = l.y = 0; l.zoom = 1; save(); drawKnobs(); })),
      flip("Mirror left and right", l.mirror, v => { l.mirror = v; save(); }), flip("Mirror top and bottom", l.flip, v => { l.flip = v; save(); }),
      el("p", { className: "hint" }, "Drag the picture on the left to move it, turn the mouse wheel to zoom."),
      el("h3", {}, "Colors, for everything"), slider("Color shift", -180, 180, Math.round(f.hue), v => v + "°", v => { f.hue = v; save(); }), slider("Saturation", 0, 200, Math.round(f.sat), pc, v => { f.sat = v; save(); }),
      el("h3", {}, "Change by itself"), slider("Next one after", 0, 60, Math.round(f.shuffle), v => v ? v + " min" : "never", v => { f.shuffle = v; save(); }), el("p", { className: "hint", style: "margin-top:0" }, f.favs.length > 1 ? "Goes through your favorites." : "Goes through this category. With two or more favorites it uses those."));
  } else if (f.item === "screen:heat") {
    kids.push(el("p", { className: "hint" }, "PC Load & Heat 2 is plain color, green to red, following the same reading as the lights inside your PC."));
  } else if (f.item === "screen:load") {
    kids.push(el("p", { className: "hint" }, "PC Load & Heat draws its own numbers. What each side shows is chosen in IVY Light, under PC Load & Heat."));
  } else {
    kids.push(flip("Show the overlay", o.on, v => { o.on = v; frostSave(); drawKnobs(); }));
    const all = el("div", { className: o.on ? "" : "off3" }), add = (...x) => all.append(...x);
    if (!(S.cool || {}).heat && o.items.some(i => i.what === "cpu_temp")) add(el("div", { className: "allow" }, el("p", {}, "Only administrators may read the CPU temperature. Allow it once, and a small helper reads it."), button("Allow", () => send("heat", { v: true }), "btn main")));
    add(el("h3", { style: "margin-top:8px" }, "Layout"), chips(S.presets.map(p => [p.id, p.name]), o.frame ? "" : o.preset, k => { o.items = structuredClone(S.presets.find(p => p.id === k).items); o.preset = k; o.frame = ""; picked = -1; frostSave(); drawKnobs(); }),
      el("p", { className: "hint", style: "margin-top:4px" }, "Or pick one of TRCC's 120 frames under Frames."),
      el("div", { className: "sides", style: "margin-top:14px" }, color("CPU", "cpu"), color("GPU", "gpu"), color("Text", "text")),
      slider("Darken the picture", 0, 100, Math.round(o.dim), pc, v => { o.dim = v; frostSave(); }),
      el("h3", {}, "Font"), chips(S.fonts, o.font, k => { o.font = k; frostSave(); drawKnobs(); }),
      flip("Shadow behind the text", o.shadow, v => { o.shadow = v; frostSave(); }), flip("Turn red when hot", o.heat, v => { o.heat = v; frostSave(); }, "Temperatures from about 75 °C up."),
      el("h3", {}, "Parts"), el("p", { className: "hint", style: "margin:2px 0 6px" }, "Click a part here or on the cooler, then drag it where you want it."));
    const name = i => i.what === "text" ? "“" + (i.text || "…") + "”" : WHAT.find(w => w[0] === i.what)?.[1] || i.what;
    add(chips(o.items.map((i, k) => [k, name(i) + (i.style === "text" ? "" : i.style === "ring" ? " ring" : " bar")]), picked, k => { picked = picked === k ? -1 : k; drawKnobs(); }));
    add(button("+ Add a part", () => { o.items.push({ what: "cpu", style: "text", x: 160, y: 160, size: 40, color: "text", unit: true, text: "", bold: true, thick: 10, form: 3 }); picked = o.items.length - 1; frostSave(); drawKnobs(); }));
    const i = o.items[picked];
    if (i) {
      const save = () => { o.preset = ""; frostSave(); };
      const sel = el("select", {}, ...WHAT.map(([k, n]) => el("option", { value: k, selected: k === i.what }, n))); sel.onchange = () => { i.what = sel.value; save(); drawKnobs(); };
      add(el("h3", {}, "Selected part"), el("label", { className: "field" }, "Shows", sel));
      if (i.what === "text") { const t = el("input", { type: "text", value: i.text, maxLength: 24, className: "text", style: "margin:2px 0 10px", "aria-label": "Text" }); t.oninput = () => { i.text = t.value; save(); }; add(t); }
      const num = !["text", "time", "time12", "date", "weekday"].includes(i.what);
      if (num) add(chips([["text", "Number"], ["ring", "Ring"], ["bar", "Bar"]], i.style, k => { if (k !== i.style) { i.style = k; i.size = k === "text" ? 40 : k === "ring" ? 60 : 140; } save(); drawKnobs(); }));
      if (i.what === "date") add(chips([[0, "2026/12/31"], [1, "31/12/2026"], [2, "12/31"], [3, "31/12"]], i.form, k => { i.form = k; save(); drawKnobs(); }));
      add(slider(i.style === "bar" ? "Length" : "Size", i.style === "text" ? 10 : 16, i.style === "text" ? 200 : i.style === "ring" ? 150 : 310, Math.round(i.size), String, v => { i.size = v; save(); }));
      if (i.style !== "text") add(slider("Thickness", 2, 40, Math.round(i.thick), String, v => { i.thick = v; save(); }));
      const own = el("input", { type: "color", value: /^#/.test(i.color) ? i.color : o[i.color] || "#ffffff", "aria-label": "Color of this part" }); own.oninput = () => { i.color = own.value; save(); };
      add(el("div", { className: "sides" }, el("label", {}, el("div", { className: "sw" }, own), "Color")));
      if (num && i.style === "text") add(flip("Show the unit", i.unit, v => { i.unit = v; save(); }));
      add(button("Remove this part", () => { o.items.splice(picked, 1); picked = -1; save(); drawKnobs(); }));
    }
    kids.push(all);
  }
  const box = $("#knobs"), y = box.scrollTop; box.replaceChildren(...kids); box.scrollTop = y;
}
{ // Dragging on the cooler: a part of the overlay if one is there, otherwise the picture.
  const pic = $("#coolpic"); let hold = null;
  const spot = e => { const r = pic.getBoundingClientRect(); return [(e.clientX - r.left) / r.width * 320, (e.clientY - r.top) / r.height * 320]; };
  const hit = ([x, y]) => { if (!S || !O().on || knob !== "over" || F().item === "screen:load" || F().item === "screen:heat") return -1; let best = -1, bd = 1e9;
    O().items.forEach((i, k) => { let d; if (i.style === "ring") d = Math.abs(Math.hypot(x - i.x, y - i.y) - i.size) - i.thick; else if (i.style === "bar") d = Math.max(Math.abs(x - i.x) - i.size / 2, Math.abs(y - i.y) - i.thick / 2 - 4); else { const len = i.what === "text" ? i.text.length : 3.2; d = Math.max(Math.abs(x - i.x) - i.size * .3 * len, Math.abs(y - i.y) - i.size * .5); } d = Math.max(d, 0) + (k === picked ? -1 : 0); if (d < 9 && d < bd) { bd = d; best = k; } }); return best; };
  pic.onpointerdown = e => { const p = spot(e), k = hit(p); pic.setPointerCapture(e.pointerId); if (k >= 0) { const i = O().items[k]; hold = { k, dx: i.x - p[0], dy: i.y - p[1] }; if (picked !== k) { picked = k; drawKnobs(); } } else { const l = look(); hold = { k: -1, x: l.x, y: l.y, p }; } };
  pic.onpointermove = e => { const p = spot(e); if (!hold) { pic.classList.toggle("over", hit(p) >= 0); return; }
    if (hold.k >= 0) { const i = O().items[hold.k]; let x = p[0] + hold.dx, y = p[1] + hold.dy; if (Math.abs(x - 160) < 5) x = 160; if (Math.abs(y - 160) < 5) y = 160; i.x = Math.round(x); i.y = Math.round(y); O().preset = ""; frostSave(); }
    else { const l = look(), s = 1.6 / Math.max(l.zoom, .5); const d = (a, b) => Math.max(-1, Math.min(1, a - b / 160 * s)); l.x = d(hold.x, p[0] - hold.p[0]); l.y = d(hold.y, p[1] - hold.p[1]); frostSave(); } };
  pic.onpointerup = pic.onpointercancel = () => { hold = null; };
  pic.onwheel = e => { e.preventDefault(); const p = spot(e), k = hit(p), up = e.deltaY < 0 ? 1.06 : 1 / 1.06; if (k >= 0) { const i = O().items[k]; i.size = Math.max(10, Math.min(300, i.size * up)); O().preset = ""; } else { const l = look(); l.zoom = Math.max(.5, Math.min(4, l.zoom * up)); } frostSave(); clearTimeout(push); push = setTimeout(drawKnobs, 250); };
}

/* ---- IVY Glow */
const G = () => S.cfg.glow;
const PC = () => (S.strip && S.strip.pc) || {};
const OUTPUTS = [["header1", "Fan header 1", 60], ["header2", "Fan header 2", 60], ["board", "Motherboard lights", 8], ["ram1", "RAM stick 1", 16], ["ram2", "RAM stick 2", 16]];
const KINDS = [["fan", "Fan"], ["pump", "Cooler pump"], ["strip", "Light strip"], ["gpu", "Graphics card"], ["board", "Motherboard"], ["ram", "RAM stick"]];
const SHOWS = [["", "The effect"], ["cpu_temp", "CPU temperature"], ["cpu", "CPU usage"], ["gpu_temp", "GPU temperature"], ["gpu", "GPU usage"], ["mem", "Memory in use"], ["vram", "Video memory in use"], ["vram_temp", "Video memory temperature"]];
let chosen = null, pcf = null, pcDrag = null;
const saveGlow = push => send("glow", { v: G(), push: !!push });
// The screen is the exception: the PC shows its ambience, never the strip's edge colors.
const followsStrip = () => !PC().ambience && G().together && mode(S.cfg.mode).group !== "Original" && S.cfg.mode !== "sync";
const everyMode = () => PC().ambience ? mode("sync") : G().together && mode(S.cfg.mode).group !== "Original" ? mode(S.cfg.mode) : mode(G().mode);
const pcName = m => m.id === "sync" ? "Screen Ambience" : m.name;
// The settings an effect has on the PC.
const pcSettings = id => (!followsStrip() && G().modes[id]) || S.cfg.modes[id] || { vals: {}, colors: [] };
// How many parts before this one share an LED with it.
const sharedWith = p => G().parts.filter(o => o !== p && o.channel === p.channel && o.first < p.first + p.count && p.first < o.first + o.count);

function pcWords() {
  const p = PC(), c = G();
  if (!c.on) return [null, "Off"];
  if (p.signalrgb) return [false, "SignalRGB has the lights"];
  if (p.ambience) return [true, "Ambience on"];
  if (!p.board) return [false, "Lighting controller not found"];
  return [true, followsStrip() ? "Same as the light strip" : pcName(everyMode())];
}
function colorEditor(list, min, max, onChange) {
  const wrap = el("div");
  const draw = () => {
    const row = el("div", { className: "colors" }, ...list.map((c, i) => {
      const inp = el("input", { type: "color", value: c, "aria-label": "Color " + (i + 1) });
      inp.oninput = () => { list[i] = inp.value; onChange(list); };
      const sw = el("div", { className: "sw" }, inp);
      if (list.length > min) sw.append(el("button", { title: "Remove", "aria-label": "Remove color " + (i + 1), onclick: () => { list.splice(i, 1); onChange(list); draw(); } }, "×"));
      return sw;
    }));
    if (list.length < max) row.append(el("button", { className: "add", title: "Add a color", "aria-label": "Add a color", onclick: () => { list.push(list[list.length - 1]); onChange(list); draw(); } }, "+"));
    wrap.replaceChildren(row);
    if (max > 2) wrap.append(el("div", { className: "sets" }, ...SETS.map(s => el("button", { title: "Use these colors", "aria-label": "Use colors " + s.join(", "), style: `background:linear-gradient(90deg,${s.join(",")})`, onclick: () => { list.splice(0, 99, ...s); onChange(list); draw(); } }))));
  };
  draw();
  return wrap;
}
const field = (label, list, now, on) => { const s = el("select", {}, ...list.map(([k, t]) => el("option", { value: k, selected: k === now }, t))); s.onchange = () => on(s.value); return el("label", { className: "field" }, label, s); };
function effectList(first) {
  const groups = [...new Set(S.modes.map(m => m.group))].filter(g => g !== "Original");
  return (now, on) => {
    const s = el("select", {}, ...(first ? [el("option", { value: "", selected: !now }, first)] : []), ...groups.map(g => el("optgroup", { label: g }, ...S.modes.filter(m => m.group === g && m.id !== "paint").map(m => el("option", { value: m.id, selected: m.id === now }, pcName(m))))));
    s.onchange = () => on(s.value);
    return el("label", { className: "field" }, "Effect", s);
  };
}

function drawPcSide() {
  const box = $("#pcside"), y = box.scrollTop, p = G().parts[chosen];
  box.replaceChildren(...(p ? partKnobs(p) : allKnobs()));
  box.scrollTop = y;
}
// How the PC shows the screen. The sliders start where the side monitors have theirs.
// Also the cooler's choices, while it shows the screen.
const SCREEN_LOOKS = [["picture", "Soft picture of the screen"], ["one", "One color of the whole screen"], ["left", "Carries on from the left side"], ["right", "Carries on from the right side"]];
function screenKnobs() {
  const a = G().ambience, pc = v => Math.round(v) + "%";
  const own = (key, label) => slider(label, 0, 100, Math.round(a[key] ?? S.cfg.side[key]), pc, v => { a[key] = v; saveGlow(); });

  return [field("Look", SCREEN_LOOKS, a.look, v => { a.look = v; saveGlow(); drawPcSide(); }), ...(a.look === "one" ? [] : [own("spread", "Softness")]), own("vivid", "Color boost"), own("smooth", "Calm")];
}
// Puts one setting in the page's copy, named by where it sits in the settings ("/glow/bright").
function putCfg(key, value) {
  const path = key.slice(1).split("/"); let o = S.cfg;
  for (const k of path.slice(0, -1)) o = (o[k] ||= {});
  o[path.at(-1)] = value;
}
// PC Load & Heat on the PC lights: the same controls in IVY Glow and in the sync preset.
const READINGS = [["cpu_temp", "CPU temperature"], ["cpu", "CPU usage"], ["gpu_temp", "Graphics card temperature"], ["gpu", "Graphics card usage"], ["mem", "Memory in use"], ["vram", "Video memory in use"], ["vram_temp", "Video memory temperature"]];
const suits = p => p.kind === "gpu" || p.kind === "pump" ? "gpu_temp" : p.kind === "board" ? "cpu" : p.kind === "ram" ? "mem" : "cpu_temp";
// The preset has the reading, the colors and the limits at its top, so it leaves them out here.
function loadKnobs(put, redraw, inPreset) {
  const g = S.cfg.glow, load = g.load;
  const kids = [field("Show it on the PC as", [["parts", "One color per part"], ["strip", "Gauges, like the strip"]], load.look, v => { put("/glow/load/look", v); redraw(); })];
  if (load.look === "strip") return kids;
  if (!inPreset) kids.push(field("Every part shows", [...READINGS, ["", "Each part its own"]], load.all, v => { put("/glow/load/all", v); redraw(); }),
    el("p", { className: "hint" }, "The first color means cool or idle, the last hot or busy."));
  // Parts on the same wires can only show the same, so they share one choice.
  const groups = [], pcState = (S.strip || {}).pc || {};
  for (const p of g.parts.filter(p => p.on && !p.shows && (pcState.pawnio || !p.channel.startsWith("ram")))) {
    const with_ = groups.find(l => l.some(o => o.channel === p.channel && o.first < p.first + p.count && p.first < o.first + o.count));
    with_ ? with_.push(p) : groups.push([p]);
  }
  if (!load.all) for (const list of groups) {
    const p = list[0];
    kids.push(field(list.map(x => x.name).join(" + "), READINGS, load.shows[p.id] || suits(p), v => { put("/glow/load/shows", { ...load.shows, [p.id]: v }); redraw(); }));
  }
  if (inPreset) return kids;
  const scale = [...S.gauge.colors];
  kids.push(el("div", { className: "sides" }, ...["Cool / idle", "Warm", "Hot / busy"].map((n, i) => {
    const inp = el("input", { type: "color", value: scale[i], "aria-label": n });
    inp.oninput = () => { scale[i] = inp.value; S.gauge.colors = [...scale]; put("/glow/gauge/colors", [...scale]); };
    return el("label", {}, el("div", { className: "sw" }, inp), n);
  })));
  const uses = what => load.all ? load.all === what : groups.some(l => (load.shows[l[0].id] || suits(l[0])) === what);
  const point = (key, label, lo, hi) => slider(label, lo, hi, S.gauge.vals[key], v => v + " °C", v => { S.gauge.vals[key] = v; put("/glow/gauge/vals", { ...g.gauge.vals, [key]: v }); });
  if (uses("cpu_temp")) kids.push(point("cgreen", "CPU counts as cool at", 20, 95), point("cred", "CPU counts as hot at", 25, 100));
  if (uses("gpu_temp")) kids.push(point("ggreen", "Graphics card cool at", 20, 95), point("gred", "Graphics card hot at", 25, 110));
  if (uses("vram_temp")) kids.push(point("mgreen", "Video memory cool at", 20, 100), point("mred", "Video memory hot at", 30, 115));
  return kids;
}
// "Spin" goes once round every fan, so it has to know how many lights one fan has.
function ringKnobs(only) {
  const done = [], kids = [], same = (a, b) => a.channel === b.channel && a.first < b.first + b.count && b.first < a.first + a.count;
  G().parts.forEach((p, k) => {
    // Of parts on the same wires, the first one decides.
    if (!p.on || !p.channel.startsWith("header") || S.rings[k] == null || done.some(o => same(o, p))) return;
    done.push(p);
    if (only && !same(p, only)) return;
    kids.push(slider(G().parts.filter(o => o.on && same(o, p)).map(o => o.name).join(" + ") + ": lights in one turn", 3, 40, S.rings[k], v => String(v), v => { p.ring = S.rings[k] = v; saveGlow(); }));
  });
  if (kids.length) kids.push(el("p", { className: "hint", style: "margin-top:0" }, "Look at your PC and slide until one light turns in every fan without a break. Dark for a moment: lower. Two lights at once: higher."));
  return kids;
}
function allKnobs() {
  const c = G(), st = PC(), follow = followsStrip(), m = everyMode(), kids = [];
  kids.push(el("div", { className: "head" }, el("h2", {}, "Everything")));
  kids.push(flip("Strip and PC as one", c.together, v => { c.together = v; saveGlow(true); }, "The PC shows the same effect as your light strip. For the screen, it shows the ambience and not the strip's edge colors."));
  if (st.ambience) kids.push(el("p", { className: "hint" }, "The ambience shortcut is on, so the PC shows the screen's ambience. Press it again to get your own settings back."));
  else kids.push(effectList()(m.id, id => {
    if (c.together) { S.cfg.mode = id; send("mode", { id }); } else { c.mode = id; saveGlow(); }
    drawPcSide();
  }));
  // The effect's own settings: shared with the strip, or kept for the PC.
  const cfg = () => follow ? mcfg(m.id) : (c.modes[m.id] ||= structuredClone(S.cfg.modes[m.id] || { vals: {}, colors: [] }));
  const put = (key, v) => { cfg().vals[key] = v; if (follow) send("val", { id: m.id, key, v }); else saveGlow(); };
  if (m.id === "sync") kids.push(...screenKnobs());
  else if (m.id === "load") kids.push(...loadKnobs((k, v) => { putCfg(k, v); saveGlow(); }, drawPcSide));
  else {
    for (const q of m.params) {
      const v = pcSettings(m.id).vals[q.key] ?? q.def;
      if (q.kind === "choice") kids.push(field(q.label, q.list.map((t, i) => [String(i), t]), String(v), x => put(q.key, +x)));
      else if (q.kind === "toggle") kids.push(flip(q.label, v > .5, on => { put(q.key, on ? 1 : 0); if (q.key === "screen") drawPcSide(); }));
      else kids.push(slider(q.label, q.min, q.max, v, x => q.kind === "range" ? x + (UNIT[m.id + "." + q.key] || "") : x + "%", x => put(q.key, x)));
    }
    if (m.id === "spin") kids.push(...ringKnobs());
    if (mixed(m, pcSettings(m.id))) kids.push(el("p", { className: "hint" }, MIXED));
    else if (m.colors.length && m.id !== "load") {
      const own = pcSettings(m.id).colors, list = [...(own.length ? own : m.colors)];
      const [min, max] = HOW_MANY[m.id] || [1, 8];
      kids.push(el("h3", {}, "Colors"), colorEditor(list, min, max, l => { cfg().colors = [...l]; if (follow) send("colors", { id: m.id, list: l }); else saveGlow(); }));
    }
  }
  kids.push(flip("Reverse direction", c.flip, v => { c.flip = v; saveGlow(); }));

  kids.push(el("h3", {}, "All the ambience at once"));
  const nice = k => k.split("+").join(" + ");
  kids.push(keyRow(c.key, "glow_key", k => c.key = k, st.key_ok === false ? "Another program already uses this one. Click to pick another." : "Side monitors, Screen Sync on the strip, screen ambience on the PC. Press again: back as before."));
  kids.push(button(st.ambience ? "Back to how it was" : "Try it: " + nice(c.key), () => send("glow_ambience"), st.ambience ? "btn main" : "btn"));

  if (m.id !== "load") {
  kids.push(el("h3", {}, "Temperature and load colors"), el("p", { className: "hint", style: "margin-top:0" }, "For parts that show a temperature or load. Click a part to choose what it shows."));
  const scale = [...S.gauge.colors];
  const sw = (i, label) => { const inp = el("input", { type: "color", value: scale[i], "aria-label": label }); inp.oninput = () => { scale[i] = inp.value; S.gauge.colors = [...scale]; c.gauge.colors = [...scale]; saveGlow(); }; return el("label", {}, el("div", { className: "sw" }, inp), label); };
  kids.push(el("div", { className: "sides" }, sw(0, "Green"), sw(1, "Middle"), sw(2, "Red")));
  const point = (key, label, lo, hi) => slider(label, lo, hi, S.gauge.vals[key], v => v + " °C", v => { S.gauge.vals[key] = v; c.gauge.vals[key] = v; saveGlow(); });
  kids.push(point("cgreen", "CPU green up to", 20, 95), point("cred", "CPU red from", 25, 100), point("ggreen", "GPU green up to", 20, 95), point("gred", "GPU red from", 25, 110));
  }

  kids.push(el("h3", {}, "RAM lights"));
  const r = st.ram;
  if (!st.pawnio) kids.push(el("p", { className: "hint", style: "margin-top:0" }, "The RAM sticks need the free PawnIO driver from pawnio.eu."));
  else if (!st.ram_helper) kids.push(el("div", { className: "allow" }, el("p", {}, "Only administrators may reach the RAM lights. Allow it once, and a small helper sets their colors while IVY Glow is on. It does nothing else."), button("Allow", () => send("ram", { v: true }), "btn main")));
  else {
    const n = r ? r.leds.filter(x => x > 0).length : 0;
    kids.push(el("p", { className: "hint", style: "margin-top:0" }, !r ? "The helper starts when the lights are on." : n ? `${n} stick${n > 1 ? "s" : ""} connected.` : "No stick answered as expected, so they are left alone."),
      button("Stop controlling the RAM", () => send("ram", { v: false }), "quiet"));
  }
  if (S.rgb_auto || c.their_start) kids.push(el("h3", {}, "SignalRGB"), flip("Keep SignalRGB from starting with Windows", !S.rgb_auto, v => send("rgb_start", { v: !v }), "Two programs cannot share the lights."));
  kids.push(el("h3", {}, "If colors look wrong"));
  const orders = ["RGB", "RBG", "GRB", "GBR", "BRG", "BGR"].map(x => [x, x]);
  kids.push(field("Color order, fan header 1", orders, c.order[0], v => { c.order[0] = v; saveGlow(); }), field("Color order, fan header 2", orders, c.order[1], v => { c.order[1] = v; saveGlow(); }));
  kids.push(button("Put the parts back as they came", () => { chosen = null; send("glow_defaults"); }, "quiet"));
  return kids;
}
function partKnobs(p) {
  const kids = [], pc = v => Math.round(v) + "%";
  const name = el("input", { className: "text", value: p.name, maxLength: 32, "aria-label": "Name" });
  name.oninput = () => { p.name = name.value; saveGlow(); drawPcChips(); drawPc(); };
  kids.push(el("div", { className: "head" }, el("h2", {}, "This part"), button("Done", () => { chosen = null; drawGlowPage(); }, "quiet")), name);
  kids.push(flip("Lit", p.on, v => { p.on = v; saveGlow(); drawPcChips(); }));
  kids.push(slider("Brightness", 0, 100, Math.round(p.bright), pc, v => { p.bright = v; saveGlow(); }));
  kids.push(field("Shows", SHOWS, p.shows, v => { p.shows = v; saveGlow(); drawPcSide(); }));
  if (!p.shows) {
    kids.push(effectList("Same as everything")(p.mode, id => { p.mode = id; saveGlow(); drawPcSide(); }));
    const m = p.mode ? mode(p.mode) : everyMode();
    if (m.id !== "sync") {
    kids.push(flip("Own colors", p.colors.length > 0, on => { p.colors = on ? [...(pcSettings(m.id).colors.length ? pcSettings(m.id).colors : m.colors.length ? m.colors : ["#7a3cff"])] : []; saveGlow(); drawPcSide(); }));
    if (p.colors.length) kids.push(colorEditor(p.colors, 1, 8, () => saveGlow()));
    if (m.params.some(q => q.key === "speed")) {
      kids.push(flip("Own speed", p.speed != null, on => { p.speed = on ? 50 : null; saveGlow(); drawPcSide(); }));
      if (p.speed != null) kids.push(slider("Speed", 0, 100, Math.round(p.speed), pc, v => { p.speed = v; saveGlow(); }));
    }
    if (m.id === "spin") kids.push(...ringKnobs(p)); else
    kids.push(flip("Shows the whole effect by itself", p.alone, v => { p.alone = v; saveGlow(); }, "Instead of its place in the whole picture."));
    }
  }
  kids.push(flip("Reverse direction", p.flip, v => { p.flip = v; saveGlow(); }));
  kids.push(button("Find it: blink this part", () => send("glow_find", { id: p.id }), "btn"));

  kids.push(el("h3", {}, "Where it is plugged in"));
  kids.push(field("Output", OUTPUTS.map(o => [o[0], o[1]]), p.channel, v => { p.channel = v; saveGlow(true); }));
  const cap = OUTPUTS.find(o => o[0] === p.channel)[2];
  const num = (label, v, lo, hi, on) => { const i = el("input", { type: "number", min: lo, max: hi, value: v, className: "text" }); i.onchange = () => { on(Math.max(lo, Math.min(hi, i.value | 0))); saveGlow(true); }; return el("label", { className: "field" }, label, i); };
  kids.push(el("div", { className: "pair" }, num("First LED", p.first + 1, 1, cap, v => p.first = v - 1), num("How many LEDs", p.count, 1, cap, v => p.count = v)));
  const twins = sharedWith(p);
  if (twins.length) kids.push(el("p", { className: "hint" }, "Shares its wires with " + twins.map(t => t.name).join(" and ") + ", so they show the same. Whichever comes first under the picture decides."));

  kids.push(el("h3", {}, "In the picture"));
  kids.push(field("Shape", KINDS, p.kind, v => { p.kind = v; saveGlow(true); }));
  kids.push(slider("Size", 2, 100, Math.round(p.size * 100), pc, v => { p.size = v / 100; saveGlow(true); }));
  kids.push(slider("Turn", 0, 345, Math.round(p.turn), v => v + "°", v => { p.turn = v; saveGlow(true); }));
  kids.push(button("Remove this part", () => { G().parts.splice(chosen, 1); chosen = null; saveGlow(true); }, "quiet"));
  return kids;
}
function keyRow(now, cmd, set, note, name = "Shortcut") {
  const nice = k => k.split("+").join(" + ");
  const key = el("button", { className: "btn" }, nice(now));
  key.onclick = () => {
    key.textContent = "Press the keys…"; send(cmd, { v: "" }); keyRow.on = true;
    const done = k => { keyRow.on = false; removeEventListener("keydown", press, true); key.onblur = null; if (k) { now = k; set(k); } key.textContent = nice(now); send(cmd, { v: now }); };
    const press = e => {
      e.preventDefault(); e.stopPropagation();
      if (e.code === "Escape") return done();
      const name = e.code.replace(/^(Key|Digit|Arrow)/, "");
      if (!/^([A-Z0-9]|F\d+|Space|PageUp|PageDown|End|Home|Left|Up|Right|Down|Insert|Delete)$/.test(name)) return;
      if (!(e.ctrlKey || e.altKey || e.metaKey) && !/^F\d+$/.test(name)) { key.textContent = "Add Ctrl or Alt…"; return; }
      done([e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Win", name].filter(Boolean).join("+"));
    };
    addEventListener("keydown", press, true); key.onblur = () => done();
  };
  return el("div", { className: "flip", style: "cursor:default" }, el("span", {}, name, el("small", {}, note)), key);
}

function pcColors() { // one list of colors per part, out of the bytes that came
  let at = 0;
  return G().parts.map(p => Array.from({ length: p.count }, () => { const c = pcf && pcf.length >= at + 3 ? `rgb(${pcf[at]},${pcf[at + 1]},${pcf[at + 2]})` : "#000"; at += 3; return c; }));
}
function drawPcChips() {
  const chip = (label, pressed, on, cls, dot) => { const b = el("button", { role: "tab", "aria-pressed": pressed, className: cls || "", onclick: on }); if (dot != null) b.append(el("i", { id: "pcdot" + dot })); b.append(label); return b; };
  $("#pcchips").replaceChildren(chip("Everything", chosen == null, () => { chosen = null; drawGlowPage(); }),
    ...G().parts.map((p, k) => chip(p.name, chosen === k, () => { chosen = k; drawGlowPage(); }, p.on ? "" : "off", k)),
    chip("+ Add a part", false, () => { G().parts.push({ id: "part" + Date.now(), name: "New part", kind: "fan", channel: "header1", first: 0, count: 12, x: .5, y: .5, size: .14, turn: 0, on: true, bright: 100, flip: false, mode: "", colors: [], speed: null, shows: "", alone: false }); chosen = G().parts.length - 1; saveGlow(true); }));
}
const pcBox = () => { const s = $("#pcstage"), W = s.clientWidth, H = s.clientHeight, w = Math.min(W - 40, (H - 40) * 1.6), h = w / 1.6; return { W, H, x: (W - w) / 2, y: (H - h) / 2, w, h }; };
function sizePc() {
  const b = pcBox(), d = window.devicePixelRatio || 1;
  for (const [id, k] of [["#pcdraw", d]]) { const c = $(id); c.width = b.W * k; c.height = b.H * k; c.style.width = b.W + "px"; c.style.height = b.H + "px"; c.getContext("2d").setTransform(k, 0, 0, k, 0, 0); }
}
// The case, the parts and their names only change when you change them, so they are
// drawn once and copied; every picture after that is just the LEDs.
// The dark room of the theme, for what is painted here.
const roomColors = () => { const q = palette(THEME(UI.theme), false); return { screen: mix(q.bg1, "#000000", .5), line: q.line, panel: mix(q.panel, "#000000", .35), text: q.text, soft: q.soft, accent: q.accent }; };
let pcBack = document.createElement("canvas"), pcBackKey = "", pcTinted = 0;
const ledsOf = (b, k) => (S.spots[k] || []).map(([x, y]) => [b.x + x * b.w, b.y + y * b.h]);
const ledSize = at => Math.max(2.2, Math.min(6, (at.length > 1 ? Math.hypot(at[1][0] - at[0][0], at[1][1] - at[0][1]) : 14) * .42));
function drawPcBack(b, d) {
  pcBack.width = b.W * d; pcBack.height = b.H * d;
  const c = pcBack.getContext("2d"), R = roomColors(); c.setTransform(d, 0, 0, d, 0, 0);
  const round = (x, y, w, h, r) => { c.beginPath(); c.roundRect(x, y, w, h, r); };
  round(b.x, b.y, b.w, b.h, 18); c.fillStyle = R.screen; c.fill(); c.strokeStyle = R.line; c.lineWidth = 1.5; c.stroke();
  G().parts.forEach((p, k) => {
    const at = ledsOf(b, k); if (at.length !== p.count) return;
    const mx = b.x + p.x * b.w, my = b.y + p.y * b.h, len = p.size * b.w, sel = chosen === k;
    c.save(); c.translate(mx, my); c.rotate(p.turn * Math.PI / 180);
    c.fillStyle = R.panel; c.strokeStyle = sel ? R.accent : R.line; c.lineWidth = sel ? 2.5 : 1;
    if (p.kind === "fan" || p.kind === "pump") {
      c.beginPath(); c.arc(0, 0, len / 2 + 9, 0, 7); c.fill(); c.stroke();
      c.beginPath(); c.arc(0, 0, len * (p.kind === "pump" ? .3 : .16), 0, 7); c.fillStyle = R.line; c.fill();
    } else {
      const t = { gpu: 46, board: len * .42, ram: 13, strip: 12 }[p.kind] || 12;
      round(-len / 2 - 8, -t / 2 - (p.kind === "gpu" ? 4 : 0), len + 16, t + (p.kind === "gpu" ? 8 : 0), 7); c.fill(); c.stroke();
    }
    c.restore();
    c.fillStyle = sel ? R.text : R.soft; c.font = "12px Segoe UI"; c.textAlign = "center";
    const low = Math.max(...at.map(q => q[1]));
    c.fillText(p.name, mx, Math.min(b.y + b.h - 6, low + (p.kind === "gpu" ? 40 : 24)));
  });
}
function drawPc() {
  if (view !== "glow" || !S || !S.spots) return;
  const b = pcBox(), cv = $("#pcdraw"), d = window.devicePixelRatio || 1;
  if (cv.style.width !== b.W + "px" || cv.style.height !== b.H + "px") sizePc();
  const key = JSON.stringify([b.W, b.H, d, chosen, G().parts.map(p => [p.x, p.y, p.size, p.turn, p.kind, p.name, p.count])]);
  if (key !== pcBackKey) { pcBackKey = key; drawPcBack(b, d); }
  const c = cv.getContext("2d"), cols = pcColors(), now = performance.now(), tint = now - pcTinted > 200;
  if (tint) pcTinted = now;
  c.clearRect(0, 0, b.W, b.H); c.drawImage(pcBack, 0, 0, b.W, b.H);
  G().parts.forEach((p, k) => {
    const at = ledsOf(b, k); if (at.length !== p.count) return;
    const r = ledSize(at);
    at.forEach(([x, y], i) => {
      c.fillStyle = cols[k][i];
      c.globalAlpha = .16; c.beginPath(); c.arc(x, y, r * 2.4, 0, 7); c.fill();
      c.globalAlpha = 1; c.beginPath(); c.arc(x, y, r, 0, 7); c.fill();
    });
    // The dots on the buttons need not keep up with the LEDs.
    const dot = tint && $("#pcdot" + k); if (dot) dot.style.background = cols[k][at.length >> 1];
  });
}
function drawMonitor() {
  const cv = $("#pcmon canvas"), W = cv.parentElement.clientWidth, H = cv.parentElement.clientHeight; if (!W) return;
  if (cv.width !== W) { cv.width = W; cv.height = H; }
  const g = cv.getContext("2d"), c = S.cfg, R = roomColors(), w = W - 24, h = H - 34, x0 = 12, y0 = 12;
  g.clearRect(0, 0, W, H); g.fillStyle = R.screen; g.fillRect(x0, y0, w, h); g.strokeStyle = R.line; g.strokeRect(x0 + .5, y0 + .5, w - 1, h - 1);
  g.fillStyle = R.soft; g.font = "12px Segoe UI"; g.textAlign = "center"; g.fillText("Monitor strip", W / 2, H - 6);
  if (!frame || frame.length < (c.left + c.top + c.right) * 3) return;
  let i = 0; const dab = (x, y) => { g.fillStyle = `rgb(${frame[i * 3]},${frame[i * 3 + 1]},${frame[i * 3 + 2]})`; g.beginPath(); g.arc(x, y, 2.6, 0, 7); g.fill(); i++; };
  for (let k = 0; k < c.left; k++) dab(x0 - 5, y0 + h * (1 - (k + .5) / c.left));
  for (let k = 0; k < c.top; k++) dab(x0 + w * (k + .5) / c.top, y0 - 5);
  for (let k = 0; k < c.right; k++) dab(x0 + w + 5, y0 + h * (k + .5) / c.right);
}
function drawHomePc() {
  const cv = $("#homepc"); if (!cv) return; const R = roomColors(), W = cv.clientWidth, H = cv.clientHeight; if (!W || !S || !S.spots) return;
  if (cv.width !== W) { cv.width = W; cv.height = H; }
  const g = cv.getContext("2d"), w = Math.min(W * .9, H * 1.42), h = w / 1.6, x0 = (W - w) / 2, y0 = (H - h) / 2, cols = pcColors();
  g.clearRect(0, 0, W, H); g.fillStyle = R.screen; g.beginPath(); g.roundRect(x0, y0, w, h, 9); g.fill(); g.strokeStyle = R.line; g.stroke();
  S.spots.forEach((s, k) => s.forEach(([x, y], i) => { if (!cols[k] || !cols[k][i]) return; g.fillStyle = cols[k][i]; g.beginPath(); g.arc(x0 + x * w, y0 + y * h, 1.8, 0, 7); g.fill(); }));
}
function pcNote() {
  const st = PC();
  if (view === "glow") notice(st.signalrgb ? ["SignalRGB is open and controls your PC's lights.", "Close SignalRGB", () => send("close_signalrgb")]
    : G().on && !st.board ? ["The motherboard's lighting controller has not answered yet."] : null);
}
function drawGlowPage() {
  if (!S) return;
  if (chosen != null && !G().parts[chosen]) chosen = null;
  pcTinted = 0; drawPcChips(); drawPcSide(); pcNote(); sizePc(); drawPc(); drawMonitor();
}
{ // Click a part to choose it, drag to move it.
  const cv = $("#pcdraw");
  const where = e => { const r = cv.getBoundingClientRect(), b = pcBox(); return [(e.clientX - r.left - b.x) / b.w, (e.clientY - r.top - b.y) / b.h]; };
  const hit = ([x, y]) => { const b = pcBox(); let best = null, bd = 22; (S.spots || []).forEach((s, k) => s.forEach(([u, v]) => { const d = Math.hypot((u - x) * b.w, (v - y) * b.h); if (d < bd) { bd = d; best = k; } }));
    if (best == null) G().parts.forEach((p, k) => { if (Math.hypot((p.x - x) * b.w, (p.y - y) * b.h) < Math.max(18, p.size * b.w / 2)) best = k; }); return best; };
  cv.onpointerdown = e => { const at = where(e), k = hit(at); cv.setPointerCapture(e.pointerId); if (k !== chosen) { chosen = k; drawPcChips(); drawPcSide(); drawPc(); } if (k != null) { const p = G().parts[k]; pcDrag = { k, dx: p.x - at[0], dy: p.y - at[1], from: at, moved: false }; } };
  cv.onpointermove = e => { if (!pcDrag) return; const at = where(e); if (!pcDrag.moved && Math.hypot(at[0] - pcDrag.from[0], at[1] - pcDrag.from[1]) < .008) return; pcDrag.moved = true;
    const p = G().parts[pcDrag.k], x = Math.max(0, Math.min(1, at[0] + pcDrag.dx)), y = Math.max(0, Math.min(1, at[1] + pcDrag.dy));
    S.spots[pcDrag.k] = S.spots[pcDrag.k].map(([u, v]) => [u + x - p.x, v + y - p.y]); p.x = x; p.y = y; drawPc(); };
  cv.onpointerup = cv.onpointercancel = () => { if (pcDrag && pcDrag.moved) saveGlow(true); pcDrag = null; };
  $("#pcmon").onclick = () => go("light");
}

/* ---- sync presets */
// Running means: chosen last, and the lights still doing what it set.
const presetOn = p => { const c = S.cfg; return c.sync.preset === p.id && c.mode === p.mode && c.on && c.glow.together && !c.glow.before; };
// PC Load & Heat: what everything shows, one click from its card.
const QUICK = [["cpu_temp", "CPU °C"], ["cpu", "CPU %"], ["gpu_temp", "GPU °C"], ["gpu", "GPU %"], ["vram_temp", "VRAM °C"], ["vram", "VRAM %"], ["mem", "RAM %"]];
function quickPick(p) {
  const now = ((S.cfg.sync.tweaks || {})[p.id] || {})["/glow/load/all"] ?? S.cfg.glow.load.all;
  const pick = v => {
    ((S.cfg.sync.tweaks ||= {})[p.id] ||= {})["/glow/load/all"] = v; S.cfg.glow.load.all = v;
    send("preset_set", { id: p.id, key: "/glow/load/all", value: v });
    if (!presetOn(p)) send("preset", { id: p.id });
    drawSync();
  };
  return el("div", { className: "chips quick", role: "group", "aria-label": "What everything shows" }, ...QUICK.map(([v, n]) => el("button", { "aria-pressed": now === v, onclick: () => pick(v) }, n)));
}
// And what the cooler screen makes of it: the numbers, or one color like the lights in the PC.
// What a preset offers for the cooler besides its usual picture: short for its card, long for its settings.
// Sound Mountains and its twin for the microphone are set in the same way, and the twin starts as a copy.
const isSound = p => p.id === "sound" || p.id === "mic";
const tweaksOf = p => { const t = S.cfg.sync.tweaks || {}; return t[p.id] || (p.id === "mic" && t.sound) || {}; };
/* The microphone: which one, how quiet a sound still counts, and what it hears right now. */
function micBox() {
  const c = S.cfg.sound, list = S.mics || [], usual = list.find(m => m.usual);
  const offers = [["", "The one Windows uses" + (usual ? `: ${usual.name}` : "")], ...list.map(m => [m.id, m.name])];
  if (c.device && !list.some(m => m.id === c.device)) offers.push([c.device, S.mics ? "The one you chose (not plugged in)" : "The one you chose"]);
  return [field("Microphone", offers, c.device, v => { c.device = v; send("mic", { device: v }); }),
    el("div", { className: "micbar", title: "What the lights hear right now" }, el("i", { id: "miclevel" })), el("p", { className: "hint", id: "micnote", role: "status" }, micWords()),
    slider("Microphone sensitivity", 0, 100, Math.round(c.boost), v => Math.round(v) + "%", v => { c.boost = v; send("mic", { boost: v }); }),
    el("p", { className: "hint" }, "The bar should rest when it is quiet and jump with your voice or music. Lights move in a silent room: further left. They hardly answer: further right.")];
}
const micWords = () => { const m = S.mic || {};
  return m.error === "denied" ? "Windows does not let programs use the microphone. Open Windows' settings, Privacy & security, Microphone, and switch on “Let desktop apps access your microphone”."
    : m.error === "none" ? "No microphone was found. Plug one in, then choose it here." : m.error ? "The microphone does not answer: " + m.error
    : m.gone ? "The microphone you chose is not plugged in, so the one Windows uses is heard." : "It listens only while this preset is on. Nothing is recorded or sent anywhere."; };
const CALM = "How softly the cooler follows the music. If it still flickers: further right. Too slow for the beat: further left.";
const COOLERS = {
  load: [["screen:load", "Numbers", "Numbers and bars"], ["screen:heat", "Color", "Color, like the PC"]],
  sound: [["ivy:ridges", "Mountains", "Mountains"], ["screen:glow", "Color", "Color, like the PC"], ["screen:disco", "Disco", "Disco"]],
};
COOLERS.mic = COOLERS.sound;
function coolerPick(p) {
  const now = tweaksOf(p)["/frost/item"] ?? p.cooler;
  const pick = v => {
    ((S.cfg.sync.tweaks ||= {})[p.id] ||= structuredClone(tweaksOf(p)))["/frost/item"] = v;
    send("preset_set", { id: p.id, key: "/frost/item", value: v });
    if (presetOn(p)) S.cfg.frost.item = v; else send("preset", { id: p.id });
    drawSync();
  };
  return el("div", { className: "chips quick", role: "group", "aria-label": "Cooler screen" }, el("span", {}, "Cooler:"), ...COOLERS[p.id].map(([v, n]) => el("button", { "aria-pressed": now === v, onclick: () => pick(v) }, n)));
}
// How Sound Mountains move, from calm to wild: one click under the card.
function stylePick(p) {
  const key = "/modes/" + p.mode, q = mode(p.mode).params.find(x => x.key === "feel"), kept = tweaksOf(p)[key] ?? S.cfg.modes[p.mode] ?? {}, now = (kept.vals || {}).feel ?? q.def;
  const pick = i => {
    const v = { colors: [...(kept.colors || [])], vals: { ...kept.vals, feel: i } };
    ((S.cfg.sync.tweaks ||= {})[p.id] ||= structuredClone(tweaksOf(p)))[key] = v;
    send("preset_set", { id: p.id, key, value: v });
    if (presetOn(p)) S.cfg.modes[p.mode] = structuredClone(v); else send("preset", { id: p.id });
    drawSync();
  };
  return el("div", { className: "chips quick", role: "group", "aria-label": "How it moves" }, el("span", {}, "Moves:"), ...q.list.map((n, i) => el("button", { "aria-pressed": now === i, onclick: () => pick(i) }, n)));
}
const FEEL_WORDS = ["Slow and soft, for calm evenings.", "As loud as the music is, bass below and treble above.", "Every sound that stands out, and the bass reaches all lights.", "Every kick lights up everything, the rest steps back.", "Nearly dark between the kicks, full light on every one."];
const FLASHES = "This style flashes with the beat. “Soften flashes” in the settings makes it calmer.";
/* ---- personal presets: fifteen places of one's own */
const presetColors = p => {
  const kept = (tweaksOf(p)["/modes/" + p.mode] || {}).colors || [], on = S.presets_sync.find(presetOn);
  // Another preset with the same effect may be on with its own palette.
  const own = on && on !== p && on.mode === p.mode ? [] : (S.cfg.modes[p.mode] || {}).colors || [];
  if (mixed(mode(p.mode), tweaksOf(p)["/modes/" + p.mode])) return [];
  return kept.length ? kept : p.colors.length ? p.colors : own.length ? own : mode(p.mode).colors;
};
let syncTab = "ready", renaming = -1, asking = "";
const mineName = i => S.mine.places[i].name || "My preset " + (i + 1);
const mine = (what, i, more) => send("mine", { do: what, i, ...more });
// The presets stand in one narrow column, so the picture of the theme is seen beside it. Where, the user chooses.
const SIDES = [["left", "On the left", 2], ["mid", "In the middle", 8.5], ["right", "On the right", 15]];
const columnAt = () => SIDES.some(x => x[0] === more().column) ? more().column : "left";
function syncHead(...tools) {
  const side = SIDES.map(([k, name, x]) => { const b = el("button", { title: name, "aria-label": name, "aria-pressed": columnAt() === k, onclick: () => { more().column = k; saveUi(); drawSync(); } }); b.innerHTML = `<svg viewBox="0 0 24 18" aria-hidden="true"><rect x="1" y="1" width="22" height="16" rx="4"/><rect class="col" x="${x + 1.5}" y="4" width="4.5" height="10" rx="1.6"/></svg>`; return b; });
  return el("div", { className: "head" }, el("div", { className: "two switch", role: "tablist" }, ...[["ready", "Ready-made"], ["mine", "My presets"]].map(([k, name]) =>
    el("button", { role: "tab", "aria-selected": syncTab === k, onclick: () => { syncTab = k; renaming = -1; asking = ""; drawSync(); } }, name))),
    el("div", { className: "two sides", role: "group", "aria-label": "Where the list stands" }, ...side), ...(tools.length ? [el("div", { className: "tools" }, ...tools)] : []));
}
// What is seldom needed is folded away under the list.
const syncMore = (...kids) => { const d = el("details", { className: "box syncmore", open: !!syncMore.open }, el("summary", {}, "Options"), ...kids); d.ontoggle = () => syncMore.open = d.open; return d; };
const drawColumn = (wide, ...kids) => { const page = $("#sync"); page.dataset.at = columnAt(); page.classList.toggle("wide", wide); page.replaceChildren(...kids); };
function renameBox(i) {
  const box = el("input", { className: "text", value: mineName(i), maxLength: 40, "aria-label": "Name" });
  let over = false;
  const end = keep => { if (over) return; over = true; renaming = -1; if (keep) { S.mine.places[i].name = box.value.trim(); mine("rename", i, { name: box.value }); } else drawSync(); };
  box.onkeydown = e => { if (e.key === "Enter") end(true); if (e.key === "Escape") end(false); };
  box.onblur = () => end(true);
  setTimeout(() => { box.focus(); box.select(); });
  return box;
}
// One preset is one slim line with its name; what else can be done with it stands at its end.
const presetLine = (name, on, hint, act, tools, more) => el("div", { className: "prow" + (on ? " on" : "") },
  typeof name === "string" ? el("button", { className: "name", "aria-pressed": on, title: hint, onclick: act }, name) : name, el("span", { className: "do" }, ...tools), ...(more ? [el("div", { className: "more" }, ...more)] : []));
const editButton = (name, act) => el("button", { title: "Change its settings", "aria-label": "Edit " + name, onclick: act }, "Edit");
function placeLine(p, i) {
  const on = S.mine.at === i, name = mineName(i);
  // What cannot be taken back is asked once more, on the button itself.
  const twice = (what, text, sure, hint) => el("button", { title: hint, className: asking === what + i ? "sure" : "", onclick: () => { const go = asking === what + i; asking = go ? "" : what + i; go ? mine(what, i) : drawSync(); } }, asking === what + i ? sure : text);
  return presetLine(renaming === i ? renameBox(i) : name, on, p.effect || "", () => mine("load", i), renaming === i ? [] : [
    el("button", { onclick: () => { renaming = i; asking = ""; drawSync(); } }, "Rename"),
    ...(on ? [] : [twice("save", "Save", "Replace it?", "Puts what is on now into this preset")]), twice("delete", "Delete", "Really delete?", ""), editButton(name, () => openPlace(i))]);
}
// It is put on first, like a ready-made one, so every change can be seen.
function openPlace(i) { editing = "mine:" + i; syncTab = "mine"; lookOpen = ""; renaming = -1; asking = ""; if (S.mine.at !== i) mine("load", i); $("#sync").scrollTop = 0; drawSync(); }
function drawMine() {
  const at = S.mine.at, free = S.mine.places.findIndex(p => !p.used);
  const apps = [["light", "IVY Light"], ["side", "Side Monitors"], ["frost", "IVY Frost"], ["glow", "IVY Glow"]];
  drawColumn(false, syncHead(...(at === null ? [] : [button("Done", () => mine("done"))]), ...(S.mine.back ? [button("Back to how it was", () => mine("back"))] : [])),
    el("section", { className: "box plist" }, ...S.mine.places.map((p, i) => p.used ? placeLine(p, i) : null).filter(Boolean),
      ...(free < 0 ? [] : [presetLine("+  New preset", false, "Starts from what is on now", () => mine("load", free), [])])),
    syncMore(el("p", { className: "hint" }, "Fifteen places of your own. While one is on, everything you change in the apps is saved into it: the lights, the theme, the taskbar and its Start menu."),
      ...(at === null ? [] : [el("div", { className: "chips changing" }, el("span", {}, "Change " + mineName(at) + " in:"), ...apps.map(([v, name]) => button(name, () => go(v), "")))]),
      flip("Keep the brightness of the monitors, too", S.mine.level, v => { S.mine.level = v; send("mine", { do: "level", v }); }, "Each preset then brings its own IVY Bright."), lookSwitch()));
}
/* the label at the top while a place takes every change */
function drawSaving() {
  const b = $("#saving"), at = S.mine ? S.mine.at : null;
  b.style.display = at === null || at === undefined ? "none" : "";
  if (at !== null && at !== undefined) b.textContent = "Saving to " + mineName(at);
}
let editing = null; // the preset whose settings are open
function drawSync() {
  const p = S.presets_sync.find(x => x.id === editing);
  if (p) return drawPreset(p);
  // A place as if it were a preset: the same page for both.
  const nr = (editing || "").startsWith("mine:") ? +editing.slice(5) : -1;
  if (nr >= 0) { if (S.mine.places[nr].used) return drawPreset({ id: editing, place: nr, name: mineName(nr), mode: S.cfg.mode, cooler: S.cfg.frost.item, side: false, colors: [] }); editing = null; }
  if (syncTab === "mine") return drawMine();
  const on = S.presets_sync.find(presetOn);
  // The quick choices unfold under the one that is on. All of them are on its Edit page, too.
  const row = p => presetLine(p.name, on === p, p.about, () => send("preset", { id: p.id }), [editButton(p.name, () => openPreset(p))], on === p && COOLERS[p.id] ? [p.id === "load" ? quickPick(p) : stylePick(p), coolerPick(p)] : null);
  drawColumn(false, syncHead(...(S.cfg.sync.before ? [button("Back to how it was", () => send("preset_off"))] : [])),
    el("section", { className: "box plist" }, ...S.presets_sync.map(row)), syncMore(lookSwitch()));
}
// Settings are changed while the preset runs, so every change can be seen.
function openPreset(p) { editing = p.id; if (p.id === "mic") send("mics"); if (!presetOn(p)) send("preset", { id: p.id }); $("#sync").scrollTop = 0; drawSync(); }
let moreOpen = false; // the per-app settings are folded away until asked for
function drawPreset(p) {
  const c = S.cfg, m = mode(p.mode), pc = v => Math.round(v) + "%";
  const sd = c.side, f = c.frost, g = c.glow, a = g.ambience;
  // One of the fifteen places: it is on while it is edited, and takes every change as it is.
  const at = p.place ?? -1, isMine = at >= 0;
  const own = isMine ? {} : ((c.sync.tweaks ||= {})[p.id] ||= structuredClone(tweaksOf(p)));
  // Changes one setting here and in the program, named by where it sits in the settings.
  const set = (key, value) => {
    if (isMine) { putCfg(key, value); return send("mine_set", { i: at, key, value }); }
    own[key] = value;
    putCfg(key, value);
    send("preset_set", { id: p.id, key, value });
  };
  const s = (label, key, now, min = 0, max = 100) => slider(label, min, max, Math.round(now), pc, v => set(key, v));
  const pick = (label, key, list, now) => field(label, list, now, v => { set(key, v); drawSync(); });
  const sw = (label, key, now, small) => flip(label, now, v => { set(key, v); drawSync(); }, small);
  const part = (title, ...kids) => el("section", { className: "app" }, el("h3", {}, title), ...kids);
  const hint = text => el("p", { className: "hint" }, text);
  const fx = () => (c.modes[m.id] ||= { vals: {}, colors: [] });
  const saveFx = () => set("/modes/" + m.id, fx());
  const put = (key, x) => { fx().vals[key] = x; saveFx(); };
  // PC Load & Heat keeps five colors: left, right, cool, warm, hot.
  const loadColors = () => { const now = colors(m); return now.length === 5 ? [...now] : [...now.slice(0, 2), ...m.colors.slice(2)]; };
  const swatch = (list, i, name) => {
    const inp = el("input", { type: "color", value: list[i], "aria-label": name });
    inp.oninput = () => { list[i] = inp.value; fx().colors = [...list]; saveFx(); };
    return el("label", {}, el("div", { className: "sw" }, inp), name);
  };
  const oneReading = p.id === "load" && g.load.all !== "";
  // Sound Mountains in the colors of the screen: the looks of Screen Ambience count then.
  const mix = mixed(m), canMix = m.params.some(q => q.key === "screen");

  // ---- Side Monitors: on or off right now, wanted at the top as well. Only Screen Ambience keeps that.
  const sideSwitch = () => { if (p.id === "screen") return flip("Side monitors come on with this preset", own["/side_auto"] ?? true, v => { own["/side_auto"] = v; send("preset_set", { id: p.id, key: "/side_auto", value: v }); drawSync(); }, `${sd.key || "The shortcut"} switches them on and off in between.`); const f = flip("Side monitors on right now", !!(S.strip || {}).side, v => send("side_now", { v }), `Same as ${sd.key || "the shortcut"}. Only Screen Ambience switches them on by itself; with every other preset they start switched off.`); f.querySelector("input").classList.add("sidenow"); return f; };


  // ---- everything at once
  const all = [], groups = [...new Set(S.library.map(e => e.group))];
  const shows = on => { const s = el("select", {}, ...groups.map(n => el("optgroup", { label: n }, ...S.library.filter(e => e.group === n).map(e => el("option", { value: e.id, selected: e.id === f.item }, e.name))))); s.onchange = () => on(s.value); return s; };
  if (isMine) all.push(el("label", { className: "field" }, "IVY Light", effectList()(m.id, id => { set("/mode", id); drawSync(); }).querySelector("select")),
    flip("The PC shows the same effect as the strip", g.together, v => { set("/glow/together", v); drawSync(); }), ...(g.together ? [] : [el("label", { className: "field" }, "IVY Glow", effectList()(g.mode, id => { set("/glow/mode", id); drawSync(); }).querySelector("select"))]),
    el("label", { className: "field" }, "IVY Frost", shows(v => { set("/frost/item", v); if (!f.on) set("/frost/on", true); drawSync(); })));
  if (p.id === "load") all.push(field("Everything shows", [...READINGS, ["", "Each part its own"]], g.load.all, v => { set("/glow/load/all", v); g.load.all = v; drawSync(); }));
  if (p.id === "mic") all.push(...micBox());
  // The program changes more along with it and sends the page everything anew.
  if (canMix) all.push(flip("Colors of your screen", mix, v => { put("screen", v ? 1 : 0); drawSync(); }, "Mixes it with Screen Ambience: the music still sets how bright everything is, but the colors come from your main screen. For the strip, the PC, the cooler and the side monitors."));
  const style = m.params.find(q => q.key === "feel");
  if (style) { const at = val(m, style); all.push(field("How it moves", style.list.map((t, i) => [i, t]), at, v => { put("feel", +v); drawSync(); }), hint(FEEL_WORDS[at] + (at > 2 ? " " + FLASHES : "")), (q => slider(q.label, q.min, q.max, val(m, q), pc, v => put("sense", v)))(m.params.find(q => q.key === "sense"))); }
  // Disco is a switch of its own here: the same picture in another shape.
  const disco = f.item === "screen:disco", cool = disco ? "screen:glow" : f.item;
  const offers = (COOLERS[p.id] || []).filter(([v]) => v !== "screen:disco").map(([v, , n]) => [v, n]);
  // Something else may have been picked further down, under IVY Frost.
  if (offers.length && !offers.some(([v]) => v === cool)) offers.unshift([cool, (S.library.find(e => e.id === cool) || {}).name || "Something else"]);
  if (offers.length) all.push(field("Cooler screen", offers, cool, v => { set("/frost/item", v); drawSync(); }));
  if (isSound(p)) all.push(flip("Disco", disco, v => { set("/frost/item", v ? "screen:disco" : "screen:glow"); drawSync(); }, "Fog with laser beams behind it. The wide beams and the fog follow the bass, the thin beams the treble. Off: one soft light."));
  if (COOLERS[p.id] && /^screen:(glow|disco)$/.test(f.item)) all.push(hint(disco ? "Its colors are those of the lights in your PC. “How it moves” sets how hard the beams flicker, too." : "The cooler is linked with IVY Glow: the same colors as the lights in your PC, swelling with bass and treble."));
  if (p.mode === "sync") all.push(field("Look on the PC and cooler", SCREEN_LOOKS, a.look, v => { set("/glow/ambience/look", v); set("/frost/screen_look", ""); drawSync(); }));
  all.push(slider("Brightness", 1, 100, Math.round(c.brightness), pc, v => ["/brightness", "/glow/bright", "/frost/brightness"].forEach(k => set(k, v))));
  if (p.id === "load") {
    const list = loadColors();
    all.push(el("div", { className: "sides" }, swatch(list, 2, "Cool / idle"), swatch(list, 3, "Warm"), swatch(list, 4, "Hot / busy")));
    const limits = { cpu_temp: ["cgreen", "cred"], gpu_temp: ["ggreen", "gred"], vram_temp: ["mgreen", "mred"] }[g.load.all];
    if (limits) limits.forEach((key, i) => { const q = m.params.find(x => x.key === key); all.push(slider(i ? "Counts as hot at" : "Counts as cool at", q.min, q.max, val(m, q), v => v + " °C", v => put(key, v))); });
  } else if (p.mode === "sync") {
    all.push(slider("Color boost", 0, 100, Math.round(a.vivid ?? sd.vivid), pc, v => { set("/glow/ambience/vivid", v); set("/side/vivid", v); put("vivid", v); }),
      slider("Calm", 0, 100, Math.round(a.smooth ?? sd.smooth), pc, v => { set("/glow/ambience/smooth", v); set("/side/smooth", v); put("smooth", v); }));
  } else {
    const speed = m.params.find(q => q.key === "speed");
    if (speed) all.push(slider("Speed", 0, 100, val(m, speed), pc, v => put("speed", v)));
    if (m.colors.length && !mix) { const [min, max] = HOW_MANY[m.id] || [1, 8]; all.push(colorEditor([...colors(m)], min, max, list => { fx().colors = [...list]; saveFx(); })); }
  }
  all.push(sideSwitch());


  // ---- IVY Light
  const light = [s("Brightness", "/brightness", c.brightness, 1)];
  if (m.id === "load") {
    if (oneReading) light.push(hint("What it shows and its colors are set at the top."));
    else { const list = loadColors(); light.push(el("div", { className: "sides" }, ...["Left color", "Right color", "Cool", "Warm", "Hot"].map((n, i) => swatch(list, i, n)))); }
  } else if (mix) light.push(hint("Its colors come from your screen, as they are set in Screen Ambience."));
  else if (m.colors.length) {
    const [min, max] = HOW_MANY[m.id] || [1, 8];
    light.push(colorEditor([...colors(m)], min, max, list => { fx().colors = [...list]; saveFx(); }));
  }
  for (const q of m.params) {
    if (!shown(m, q) || /^(screen|feel|sense)$/.test(q.key) && canMix || oneReading && /^(left|right|heat|[cgm](green|red))$/.test(q.key)) continue;
    const v = val(m, q);
    if (q.kind === "choice") light.push(field(q.label, q.list.map((t, i) => [i, t]), v, x => { put(q.key, +x); drawSync(); }));
    else if (q.kind === "toggle") light.push(flip(q.label, v > .5, x => { put(q.key, x ? 1 : 0); drawSync(); }));
    else light.push(slider(q.label, q.min, q.max, v, x => q.kind === "range" ? x + (UNIT[m.id + "." + q.key] || "") : x + "%", x => put(q.key, x)));
  }

  // ---- Side Monitors
  const side = [];
  {
    // Beside a light effect the monitors do what the strip does, unless told otherwise.
    const style = isMine ? sd.style : own["/side/style"] ?? (mix ? sd.style : p.mode === "sync" ? "flow" : "strip");
    side.push(pick("Colors", "/side/style", [["flow", "Flow out of the screen"], ["strip", "Same as the light strip"], ["picture", "Blurred picture"], ["one", "One color"]], style), sideLevel());
    if (style !== "strip") side.push(s("Vividness", "/side/vivid", sd.vivid));
    side.push(s("Smoothness", "/side/smooth", sd.smooth));
    if (sd.style !== "one") side.push(s(sd.style === "picture" ? "Blur" : "How far it spreads", "/side/spread", sd.spread));
    if (S.displays.length < 2) side.push(hint("There is only one monitor right now."));
  }

  // ---- IVY Frost: what the cooler screen shows
  const frost = [sw("Show on the cooler", "/frost/on", f.on)];
  if (f.on) {
    frost.push(el("img", { className: "shot", src: url("thumb", f.item), alt: "" }), el("label", { className: "field" }, "Shows", shows(v => { set("/frost/item", v); drawSync(); })), s("Brightness", "/frost/brightness", f.brightness, 5));
    if (f.item === "screen:glow") frost.push(s("Smoothing", "/frost/calm", f.calm ?? 50), hint(CALM));
    if (f.item === "screen:ambience") frost.push(pick("Look", "/frost/screen_look", [["", "Same as IVY Glow"], ...SCREEN_LOOKS], f.screen_look));
  }

  // ---- IVY Glow: the lights in the PC
  const glow = [sw("PC lights on", "/glow/on", g.on)];
  if (g.on) {
    glow.push(s("Brightness", "/glow/bright", g.bright, 1), sw("Swap left and right", "/glow/flip", g.flip));
    if (p.mode === "sync" || mix) {
      glow.push(pick("Look", "/glow/ambience/look", SCREEN_LOOKS, a.look));
      if (a.look !== "one") glow.push(s("Softness", "/glow/ambience/spread", a.spread ?? sd.spread));
      glow.push(s("Color boost", "/glow/ambience/vivid", a.vivid ?? sd.vivid), s("Calm", "/glow/ambience/smooth", a.smooth ?? sd.smooth));
    } else if (p.id === "load") glow.push(...loadKnobs(set, () => drawSync(), true));
    else if (!isMine || g.together) glow.push(hint("Your PC shows the same effect as the strip. Its colors and speed are under IVY Light."));
    else {
      const gm = mode(g.mode), has = () => (g.modes[gm.id] ||= structuredClone(c.modes[gm.id] || { vals: {}, colors: [] })), put9 = () => set("/glow/modes/" + gm.id, has()), sp = gm.params.find(q => q.key === "speed"), [lo, hi] = HOW_MANY[gm.id] || [1, 8];
      if (gm.colors.length) glow.push(colorEditor([...(has().colors.length ? has().colors : gm.colors)], lo, hi, l => { has().colors = [...l]; put9(); }));
      if (sp) glow.push(slider("Speed", 0, 100, has().vals.speed ?? sp.def, pc, v => { has().vals.speed = v; put9(); }));
    }
    if (isMine) glow.push(button("Every part of the PC in IVY Glow", () => go("glow")));
  }


  // ---- IVY Bright: left alone unless asked for
  const level = isMine ? (S.mine.level ? c.screen.level : null) : own["/screen/level"];
  const bright = [isMine ? flip("Keep the brightness of the monitors, too", S.mine.level, v => { S.mine.level = v; send("mine", { do: "level", v }); }, "For all of your presets: each then brings its own.") : flip("Set the monitors, too", level != null, v => { const x = v ? S.cfg.screen.level : null; if (v) own["/screen/level"] = x; else delete own["/screen/level"]; send("preset_set", { id: p.id, key: "/screen/level", value: x }); drawSync(); }, "Off: the brightness stays as it is.")];
  if (level != null) bright.push(s("Brightness of all monitors", "/screen/level", level));

  // ---- IVY Mouse: its light, left alone unless asked for
  const ml = isMine ? (c.gear.mouse_light.follow === "own" ? c.gear.mouse_light : null) : own["/gear/mouse_light"], mice = [flip("Its own light for this preset", ml != null, v => {
    if (isMine) { set("/gear/mouse_light", { ...c.gear.mouse_light, follow: v ? "own" : "light", ...(v ? { effect: "steady" } : {}) }); return drawSync(); }
    const x = v ? { ...structuredClone(c.gear.mouse_light), follow: "own", effect: "steady" } : null; if (v) own["/gear/mouse_light"] = x; else delete own["/gear/mouse_light"];
    send("preset_set", { id: p.id, key: "/gear/mouse_light", value: x }); drawSync(); }, "Off: the mouse keeps doing what it is set to in IVY Gear.")];
  if (ml != null) {
    const put = () => { set("/gear/mouse_light", ml); }, e = S.gear.effects.find(x => x.id === ml.effect);
    mice.push(field("Effect", S.gear.effects.map(x => [x.id, x.name]), ml.effect, v => { ml.effect = v; put(); drawSync(); }));
    if (e.colors) mice.push(colorEditor([...ml.colors].slice(0, e.colors), 1, e.colors, l => { ml.colors = [...l]; put(); }));
  }

  // ---- IVY Keyboard: follows the strip by itself, unless it gets a light of its own
  const kl = isMine ? (c.keyboard.light.show === "effect" ? c.keyboard.light : null) : own["/keyboard/light"], board = [flip("Its own light for this preset", kl != null, v => {
    if (isMine) { set("/keyboard/light", { ...c.keyboard.light, show: v ? "effect" : "light" }); return drawSync(); }
    const x = v ? { ...structuredClone(c.keyboard.light), show: "effect" } : null; if (v) own["/keyboard/light"] = x; else delete own["/keyboard/light"];
    send("preset_set", { id: p.id, key: "/keyboard/light", value: x }); drawSync(); }, "Off: the keyboard keeps doing what it is set to, such as following the strip.")];
  if (kl != null) {
    const put = () => set("/keyboard/light", kl);
    board.push(field("Light", LIGHTS.filter(l => l[0] !== "own").map(l => [l[0], l[1]]), kl.show, v => { kl.show = v; put(); drawSync(); }));
    if (kl.show === "effect") board.push(effectList()(kl.effect, v => { kl.effect = v; put(); }));
    board.push(slider("Brightness", 1, 100, Math.round(kl.bright), pc, v => { kl.bright = v; put(); }));
  }

  const more = el("details", { className: "more", open: moreOpen }, el("summary", {}, "Settings for each app"),
    el("div", { className: "editor" }, part("IVY Light", ...light), part("Side Monitors", ...side), part("IVY Frost", ...frost), part("IVY Glow", ...glow), part("IVY Bright", ...bright), ...(c.gear.mouse ? [part("IVY Mouse", ...mice)] : []), ...(c.keyboard.active && c.keyboard.on ? [part("IVY Keyboard", ...board)] : [])));
  more.ontoggle = () => moreOpen = more.open;
  drawColumn(true,
    isMine ? el("div", { className: "head" }, el("div", {}, el("button", { className: "back", onclick: () => { editing = null; drawSync(); } }, "← My presets"), renaming === at ? renameBox(at) : el("h2", {}, p.name),
        el("p", {}, "Everything here is saved into this preset at once, and comes back together when you start it.")),
      el("div", { className: "tools" }, button("Rename", () => { renaming = at; drawSync(); }))) :
    el("div", { className: "head" }, el("div", {}, el("button", { className: "back", onclick: () => { editing = null; drawSync(); } }, "← All presets"), el("h2", {}, p.name),
        el("p", {}, "These settings belong to this preset and show at once.")),
      el("div", { className: "tools" }, ...(presetOn(p) ? [] : [button("Run it", () => send("preset", { id: p.id }))]),
        button("Reset to default", () => { delete c.sync.tweaks[p.id]; send("preset_reset", { id: p.id }); }),
        ...(c.sync.before ? [button("Back to how it was", () => { editing = null; send("preset_off"); })] : []))),
    el("section", { className: "app all" }, el("h3", {}, "Everything at once"), ...all), lookBox(p.id, p.name), more);
}

/* ---- IVY Halo: the strip on the walls */
const H = () => S.cfg.halo;
const HEFFECTS = [["still", "One color"], ["drift", "Colors flowing"], ["cycle", "Rainbow"], ["breathe", "Breathing"], ["jump", "Jumping colors"], ["sound", "Moves with the PC's sound"], ["screen", "Color of the screen"], ["sleep", "Sleep: fades out, then off"]];
const HQUICK = ["#ff0000", "#ff4a00", "#ff9000", "#ffff00", "#80ff00", "#00ff00", "#00ff80", "#00ffff", "#0080ff", "#0000ff", "#6000ff", "#b000ff", "#ff00ff", "#ff0060", "#ffa850", "#ffffff"];
const HTEST = { red: "#ff0000", green: "#00ff00", blue: "#0000ff", white: "#ffffff", yellow: "#ffff00", cyan: "#00ffff", magenta: "#ff00ff" };
const cap1 = t => t[0].toUpperCase() + t.slice(1);
let hRename = -1, hDelete = -1, hTesting = "", hDamageOpen = false;
const saveHalo = more => send("halo", { v: H(), ...more });
function ownLook(change, more) { const h = H(); change(h.look); h.preset = ""; if (!h.on) { h.on = true; setTimeout(drawHead); } saveHalo(more); }
// What repair mode makes of a color (the same as `Repair` in halo.rs).
function cleanOf(color) {
  const v = rgbOf(color), top = Math.max(...v), p = H().damage.parts, none = p.every(x => x === "out");
  const mix = [0, 1, 2].filter(k => p[k] === "mix"), can = [...(mix.length ? [mix] : []), ...[0, 1, 2].filter(k => none || p[k] === "alone").map(k => [k])];
  const sum = g => g.reduce((a, k) => a + v[k], 0), best = can.reduce((a, g) => sum(a) >= sum(g) ? a : g);
  let out = v.map((x, k) => best.includes(k) ? x : 0); const most = Math.max(...out);
  if (most > top * .08) out = out.map(x => x * top / most);
  else { const n = [[0, 1, 2], [1, 0, 2], [2, 1, 0]][v.indexOf(top)].find(k => best.includes(k)); out = v.map((x, k) => k === n ? top : 0); }
  return hexOf(out);
}
const shownOf = list => H().damage.fix ? [...new Set(list.map(cleanOf))] : list;
function haloWords() {
  const r = S.room || {}, h = H();
  return { on: [true, !h.on ? "Connected, light is off" : "Connected" + (h.name ? ", " + h.name : "")], search: [null, "Looking for your strip…"], wait: [null, "Looking for your strip…"],
    missing: [false, "Strip not found"], busy: [false, "Found, but it does not answer"], nobt: [false, "No Bluetooth on this PC"], off: [false, "Bluetooth is off"], released: [null, "Left to your phone"] }[r.link] || [null, "…"];
}
function haloLamp(e) { if (!e) return; const r = S.room || {}, lit = !!(r.lit && r.now); e.classList.toggle("lit", lit); if (lit) e.style.setProperty("--halo", r.now); }
function drawHaloState() {
  const r = S.room || {};
  if (view !== "halo") return;
  haloLamp($("#hlamp"));
  const w = $("#hwas"); if (w) w.style.background = r.lit && r.now ? r.now : "transparent";
  const again = ["Try again now", () => { S.room.link = "search"; drawHaloState(); send("halo_find"); }];
  notice({ missing: ["Check that the strip has power. Close HappyLighting on your phone; if that does not help, switch the phone's Bluetooth off for a moment. It is looked for by itself, too.", ...again],
    busy: ["The strip lets in one device at a time. Close HappyLighting on your phone, or unplug the strip for ten seconds.", ...again],
    off: ["Switch Bluetooth on in Windows: Settings, then Bluetooth & devices.", ...again], nobt: ["The strip needs a PC with Bluetooth 4.0 or newer. A small USB Bluetooth adapter does it, too."],
    released: ["IVY Halo keeps its hands off the strip, so your phone can use it.", "Take it over", () => { H().link = true; saveHalo(); drawHalo(); }] }[r.link]);
}
function drawPicker() {
  const color = H().look.colors[0], wheel = el("div", { id: "hwheel", role: "img", "aria-label": "Color wheel" }), dot = el("i");
  wheel.append(dot);
  const boxes = ["Red", "Green", "Blue"].map(n => el("input", { type: "number", min: 0, max: 255, className: "text", "aria-label": n }));
  const hex = el("input", { className: "text", maxLength: 7, spellcheck: false, "aria-label": "Color code" });
  const mark = (c, skip) => {
    const v = rgbOf(c), hi = Math.max(...v), lo = Math.min(...v), d = hi - lo, [r, g, b] = v;
    const h = d ? (hi === r ? ((g - b) / d + 6) % 6 : hi === g ? (b - r) / d + 2 : (r - g) / d + 4) / 6 : 0, s = hi ? d / hi : 0, a = h * 2 * Math.PI;
    dot.style.left = 50 + Math.sin(a) * s * 47 + "%"; dot.style.top = 50 - Math.cos(a) * s * 47 + "%"; dot.style.background = c;
    boxes.forEach((e, i) => { if (e !== skip) e.value = v[i]; }); if (hex !== skip) hex.value = c;
  };
  const use = (c, skip) => { ownLook(l => { l.colors[0] = c; if (["cycle", "screen"].includes(l.effect)) l.effect = "still"; }); mark(c, skip); drawHaloSide(); markLooks(); };
  const at = e => {
    const r = wheel.getBoundingClientRect(), x = (e.clientX - r.left) / r.width * 2 - 1, y = (e.clientY - r.top) / r.height * 2 - 1, s = Math.min(1, Math.hypot(x, y) / .94), h = (Math.atan2(x, -y) / (2 * Math.PI) + 1) % 1 * 6;
    use(hexOf([5, 3, 1].map(n => { const k = (n + h) % 6; return 255 * (1 - s * Math.max(0, Math.min(1, k, 4 - k))); })));
  };
  wheel.onpointerdown = e => { wheel.setPointerCapture(e.pointerId); at(e); wheel.onpointermove = at; };
  wheel.onpointerup = wheel.onpointercancel = () => wheel.onpointermove = null;
  boxes.forEach(b => { b.oninput = () => use(hexOf(boxes.map(x => +x.value)), b); b.onblur = () => mark(H().look.colors[0]); });
  hex.oninput = () => { const v = hex.value.trim().replace(/^#?/, "#").toLowerCase(); if (/^#[0-9a-f]{6}$/.test(v)) use(v, hex); };
  hex.onblur = () => mark(H().look.colors[0]);
  mark(color);
  $("#hpick").replaceChildren(wheel, el("div", { id: "hnums" },
    el("div", { className: "four" }, ...boxes.map((b, i) => el("label", {}, ["Red", "Green", "Blue"][i], b)), el("label", {}, "Color code", hex)),
    el("div", { className: "quickcolors" }, ...shownOf(HQUICK).map(c => el("button", { title: c, "aria-label": "Color " + c, style: "background:" + c, onclick: () => use(c) }))),
    ...(H().damage.fix ? [el("p", { className: "hint", style: "display:flex;align-items:center;gap:9px" }, el("i", { id: "hwas", style: "width:22px;height:22px;border-radius:6px;flex:none" }), "What your strip shows. Repair mode picks the nearest clean color.")] : [])));
}
const sameLook = (a, b) => JSON.stringify([a.effect, a.colors, a.bright, a.speed, a.minutes]) === JSON.stringify([b.effect, b.colors, b.bright, b.speed, b.minutes]);
function lookBar(l) {
  const list = shownOf(l.effect === "cycle" ? ["#ff0000", "#ffff00", "#00ff00", "#00ffff", "#0000ff", "#ff00ff", "#ff0000"] : l.effect === "screen" ? ["#ff2d9b", "#7a3cff", "#00ff80"] : l.colors);
  // Next to each other, because the strip does not mix them all either.
  const n = list.length, stops = H().damage.fix ? list.map((c, i) => `${c} ${i * 100 / n}% ${(i + 1) * 100 / n}%`) : list;
  return n > 1 ? `background:linear-gradient(90deg,${stops.join(",")})` : `background:${list[0]}`;
}
function useLook(l, id) {
  const h = H();
  h.look = structuredClone(l); h.preset = id || ""; h.on = true; saveHalo({ again: true }); drawHalo(); drawHead(); drawDots();
}
function markLooks() {
  const h = H(), off = !h.on; let found = false;
  for (const b of document.querySelectorAll("#hbody [data-look]")) { const i = b.dataset.look, on = !off && !found && (i.startsWith("own") ? !h.preset && sameLook(h.mine[+i.slice(3)].look, h.look) : h.preset === i); found ||= on; b.setAttribute("aria-pressed", on); }
}
function drawLooks() {
  const h = H(), chip = (t, run) => button(t, run, "");
  const card = (id, name, about, l, run) => el("button", { className: "preset", "data-look": id, onclick: run }, el("span", { className: "bar", style: lookBar(l) }), el("span", { className: "words" }, el("b", {}, name), about ? el("small", {}, about) : ""));
  $("#hready").replaceChildren(...S.halo.ready.map(r => { const l = { effect: r.effect, colors: [...r.colors], bright: r.bright, speed: r.speed, minutes: 20 }; return el("div", { className: "pbox" }, card(r.id, r.name, r.about, l, () => useLook(l, r.id))); }));
  const box = i => {
    const e = el("input", { className: "text", value: h.mine[i].name, maxLength: 40, "aria-label": "Name" }); let over = false;
    const end = keep => { if (over) return; over = true; hRename = -1; if (keep && e.value.trim()) { h.mine[i].name = e.value.trim(); saveHalo(); } drawLooks(); };
    e.onkeydown = k => { if (k.key === "Enter") end(true); if (k.key === "Escape") end(false); }; e.onblur = () => end(true);
    setTimeout(() => { e.focus(); e.select(); }); return e;
  };
  $("#hmine").replaceChildren(...h.mine.map((m, i) => el("div", { className: "pbox" }, card("own" + i, m.name, (HEFFECTS.find(x => x[0] === m.look.effect) || ["", ""])[1], m.look, () => useLook(m.look)),
      hRename === i ? box(i) : el("div", { className: "chips quick" }, chip("Rename", () => { hRename = i; hDelete = -1; drawLooks(); }), chip("Save over", () => { m.look = structuredClone(h.look); saveHalo(); drawLooks(); }),
        chip(hDelete === i ? "Really delete?" : "Delete", () => { if (hDelete !== i) { hDelete = i; return drawLooks(); } hDelete = -1; h.mine.splice(i, 1); saveHalo(); drawLooks(); })))),
    ...(h.mine.length < S.halo.most ? [el("button", { className: "preset blank", onclick: () => { h.mine.push({ name: "My look " + (h.mine.length + 1), look: structuredClone(h.look) }); hRename = h.mine.length - 1; hDelete = -1; saveHalo(); drawLooks(); } }, el("b", {}, "+ Save this look"), el("small", {}, "Then give it a name."))] : []));
  markLooks();
}
function drawDamage() {
  const d = H().damage, stop = () => { hTesting = ""; send("halo_test", { v: "" }); };
  const row = (t, i) => {
    const pick = (name, v) => el("button", { "aria-pressed": d.parts[i] === v, onclick: () => { d.parts[i] = v; saveHalo(); drawHalo(); } }, name);
    return el("div", { className: hTesting === t ? "now" : "" }, el("i", { style: "background:" + HTEST[t] }), el("b", {}, cap1(t)),
      button(hTesting === t ? "Showing" : "Show it", () => { if (hTesting === t) stop(); else { hTesting = t; send("halo_test", { v: HTEST[t] }); } drawDamage(); }), ...(i < 3 ? [el("div", { className: "chips" }, pick("Mixes", "mix"), pick("Alone", "alone"), pick("Never", "out"))] : []));
  };
  const box = $("#hdamage"); box.open = hDamageOpen;
  box.replaceChildren(el("summary", {}, "Repair the strip"),
    el("p", { className: "hint" }, "The strip gets one color for all of its LEDs, so single LEDs cannot be switched off. But a damaged LED only shows a wrong color when its dead part is mixed with another one. Shown alone, it is right or dark."),
    el("p", { className: "hint" }, "Show each color and look along the whole strip. Red, green or blue with dark spots: set it to Alone. The last four are mixes, to see what is wrong without repair mode."),
    el("div", { className: "mark" }, ...Object.keys(HTEST).map(row)),
    ...(hTesting ? [button("Stop the test", () => { stop(); drawDamage(); }, "btn main")] : []),
    ...(d.parts.every(p => p === "out") ? [el("p", { className: "hint" }, "All three are on Never, so each is shown alone.")] : []));
}
function drawHaloSide() {
  const h = H(), l = h.look, box = $("#hside"), y = box.scrollTop, pc = v => Math.round(v) + "%", kids = [], st = S.room || {}, set = (k, v) => { ownLook(l => l[k] = v); markLooks(); };
  kids.push(flip("Repair mode", h.damage.fix, v => { h.damage.fix = v; saveHalo(); drawHalo(); }, "Keeps to colors your damaged LEDs can show. More under “Repair the strip”."),
    field("Effect", HEFFECTS, l.effect, v => { ownLook(l => l.effect = v, { again: true }); drawHalo(); }));
  if (["drift", "cycle", "breathe", "jump", "sound"].includes(l.effect)) kids.push(slider("Speed", 0, 100, Math.round(l.speed), pc, v => set("speed", v)));
  if (l.effect === "sleep") kids.push(slider("Fades out in", 1, 120, Math.round(l.minutes), v => v + " min", v => set("minutes", v)), button("Start again", () => saveHalo({ again: true })));
  if (["drift", "breathe", "jump", "sound"].includes(l.effect)) kids.push(el("h3", {}, "Colors"), colorEditor([...l.colors], 1, 8, list => { ownLook(l => l.colors = [...list]); drawPicker(); markLooks(); }));
  if (l.effect === "sound") kids.push(el("p", { className: "hint" }, "Listens to the sound your PC plays, not to your microphone."));
  kids.push(el("h3", {}, "Shortcut and start"),
    keyRow(h.key, "halo_key", k => h.key = k, st.key_ok === false ? "Another program already uses this one. Click to pick another." : "Room lights on or off, from anywhere."),
    field("When IVY Toolbox starts", [["last", "As it was last time"], ["on", "Always on, with the last look"], ["off", "Always off"]], h.start, v => { h.start = v; saveHalo(); }),
    field("When the PC shuts down", [["off", "Turn the room lights off"], ["stay", "Leave them on"]], h.stop, v => { h.stop = v; saveHalo(); }),
    el("p", { className: "hint", style: "margin-top:2px" }, "Also when you quit IVY Toolbox. For locking the PC, see “Lights off when the PC is locked” in the settings."),
    el("h3", {}, "Your phone"), flip("Control the strip from this PC", h.link, v => { h.link = v; saveHalo(); drawHalo(); }, "The strip listens to one device at a time. The IVY Halo app on your phone switches this by itself; for HappyLighting, do it here."));
  box.replaceChildren(...kids); box.scrollTop = y;
}
function drawHalo() { if (!S) return; drawPicker(); drawLooks(); drawDamage(); drawHaloSide(); drawHaloState(); }
$("#hdamage").addEventListener("toggle", () => { hDamageOpen = $("#hdamage").open; if (!hDamageOpen && hTesting) { hTesting = ""; send("halo_test", { v: "" }); drawDamage(); } });

/* ---- the other monitors */
// How bright they glow: one choice that no preset or shortcut changes.
const sideLevel = () => el("div", {}, slider("Brightness", 0, 100, Math.round(S.cfg.side.brightness), v => Math.round(v) + "%", v => { S.cfg.side.brightness = v; send("side_level", { v }); }),
  el("p", { className: "hint", style: "margin-top:2px" }, "Stays like this with every sync preset, Alt+C and " + S.cfg.side.key + "."));
const side = o => { Object.assign(S.cfg.side, o); send("set", { key: "side", v: S.cfg.side }); };
let maps = {};
function mainMonitor() { return S.displays.find(d => d.name === S.cfg.display) || S.displays.find(d => d.primary) || S.displays[0]; }
function drawDesk() {
  const main = mainMonitor(), ds = S.displays, box = $("#grid"), c = S.cfg.side; maps = {};
  const l = Math.min(...ds.map(d => d.x)), t = Math.min(...ds.map(d => d.y)), r = Math.max(...ds.map(d => d.x + d.w)), b = Math.max(...ds.map(d => d.y + d.h));
  const k = Math.min((box.clientWidth - 70) / (r - l), Math.max(200, box.clientHeight - 230) / (b - t));
  const map = el("div", { className: "map" });
  map.style.width = (r - l) * k + "px"; map.style.height = (b - t) * k + "px";
  for (const d of ds) {
    const own = d === main, on = !c.skip.includes(d.name);
    const cv = el("canvas", { width: 1, height: 1 }); maps[d.name] = cv;
    const text = el("span", {}, own ? "Main" : "Monitor " + (ds.indexOf(d) + 1)); if (!own) text.append(el("small", {}, on ? "Glows" : "Left alone"));
    const e = el(own ? "div" : "button", { className: "scr" + (own || on ? "" : " off") }, cv, text);
    if (!own) { e.setAttribute("aria-pressed", on); e.onclick = () => { side({ skip: on ? [...c.skip, d.name] : c.skip.filter(n => n !== d.name) }); drawDesk(); }; }
    Object.assign(e.style, { left: (d.x - l) * k + 2 + "px", top: (d.y - t) * k + 2 + "px", width: d.w * k - 4 + "px", height: d.h * k - 4 + "px" });
    map.append(e);
  }
  const st = S.strip || {};
  const now = ds.length < 2 ? "There is only one monitor right now. Plug in another one and it shows up here."
    : st.side ? "On right now." : c.when === "off" ? "Off. Your other monitors stay as they are." : st.away ? "Cleared. Comes back with the next game or the shortcut."
    : c.when === "auto" ? "Waiting for a full-screen game or video on the main monitor." : "On.";
  box.replaceChildren(el("div", { id: "desk", className: "room" }, el("p", {}, "Your other monitors carry on the colors of the main one, so a game is not framed by black screens. Click a monitor to leave it alone."), map, el("p", { style: "text-align:center;margin:auto" }, now)));
  send("thumbs", { ids: [] });
}
function drawDeskSide() {
  const c = S.cfg.side, pc = v => Math.round(v) + "%";
  const one = (key, list, on) => el("div", { className: "pickone", role: "radiogroup" }, ...list.map(([k, name, about]) => {
    const b = el("button", { role: "radio", "aria-checked": c[key] === k, onclick: () => { c[key] = k; on(k); drawSide(); drawDesk(); } }, name); b.append(el("small", {}, about)); return b; }));
  const s = (label, key) => slider(label, 0, 100, Math.round(c[key]), pc, v => side({ [key]: v }));
  const kids = [el("div", { className: "head" }, el("h2", {}, "When"), button("Reset", () => { side({ style: "flow", skip: [], vivid: 40, smooth: 45, spread: 60 }); drawSide(); drawDesk(); }, "quiet")),
    one("when", [["off", "Off", "Nothing happens."], ["auto", "With full-screen games", "Comes and goes by itself. Videos count too."], ["on", "Always", "Covers the other monitors until you turn it off."]], v => send("side_when", { v })),
    el("h2", {}, "Colors"),
    one("style", [["flow", "Flow out of the game", "Each side continues what is next to it."], ["strip", "Same as the light strip", "Follows any light mode, even Aurora or Fire."], ["picture", "Blurred picture", "A soft copy of the whole main screen."], ["one", "One color", "The average of the main screen."]], v => side({ style: v })),
    el("p", { className: "hint", style: "margin-top:-8px" }, "The brightness at the top stays with every sync preset and shortcut.")];
  if (c.style !== "strip") kids.push(s("Vividness", "vivid"));
  kids.push(s("Smoothness", "smooth"));
  if (c.style !== "one") kids.push(s(c.style === "picture" ? "Blur" : "How far it spreads", "spread"));
  const nice = k => k.split("+").join(" + ");
  const key = el("button", { className: "btn", id: "sidekey" }, nice(c.key));
  key.onclick = () => {
    key.textContent = "Press the keys…"; send("side_key", { v: "" });
    const done = k => { removeEventListener("keydown", press, true); key.onblur = null; if (k) c.key = k; key.textContent = nice(c.key); send("side_key", { v: c.key }); };
    const press = e => {
      e.preventDefault(); e.stopPropagation();
      if (e.code === "Escape") return done();
      const name = e.code.replace(/^(Key|Digit|Arrow)/, "");
      if (!/^([A-Z0-9]|F\d+|Space|PageUp|PageDown|End|Home|Left|Up|Right|Down|Insert|Delete)$/.test(name)) return;
      if (!(e.ctrlKey || e.altKey || e.metaKey) && !/^F\d+$/.test(name)) { key.textContent = "Add Ctrl or Alt…"; return; }
      done([e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Win", name].filter(Boolean).join("+"));
    };
    addEventListener("keydown", press, true); key.onblur = () => done();
  };
  kids.push(el("div", { className: "flip", style: "cursor:default" }, el("span", {}, "Shortcut", el("small", { id: "keynote" }, "Turns the glow on and off at any time.")), key));
  kids.push(el("p", { className: "hint" }, "Double-click a glowing monitor to clear it."));
  kids.push(el("p", { className: "hint" }, (S.strip || {}).main_key_ok === false ? "Another program already uses " + nice(S.cfg.main_key) + ", so it cannot lay the glow over your main monitor." : nice(S.cfg.main_key) + " lays the same glow over your main monitor, and takes it away again."));
  kids.push(el("p", { className: "hint" }, "While a sync preset with an effect of its own runs, the glow is in that effect's colors."));
  $("#side").replaceChildren(...kids);
  keyNote();
}
function keyNote() { const n = $("#keynote"); if (n) n.textContent = S.strip && S.strip.key_ok === false ? "Another program already uses this one. Click to pick another." : "Turns the glow on and off at any time."; }
function drawGrid() {
  if (tab === SIDE) return drawDesk();
  const list = tab === "Favorites" ? S.cfg.favs.map(mode).filter(Boolean) : S.modes.filter(m => m.group === tab);
  thumbs = {};
  $("#grid").replaceChildren(...list.map(m => {
    const cv = el("canvas", { width: 158, height: 82 });
    thumbs[m.id] = cv;
    const fav = S.cfg.favs.includes(m.id);
    const star = el("button", { className: "star", title: fav ? "Remove from favorites" : "Add to favorites", "aria-pressed": fav, "aria-label": "Favorite: " + m.name });
    star.innerHTML = '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"><path d="M12 3.5l2.6 5.4 5.9.8-4.3 4.1 1 5.9L12 16.9l-5.2 2.8 1-5.9L3.500 9.700l5.900-.8z"/></svg>';
    star.onclick = () => { S.cfg.favs = fav ? S.cfg.favs.filter(f => f !== m.id) : [...S.cfg.favs, m.id]; send("favs", { list: S.cfg.favs }); drawGrid(); };
    return el("div", { className: "card" + (m.id === S.cfg.mode ? " sel" : "") },
      el("button", { className: "pick", title: m.about, "aria-pressed": m.id === S.cfg.mode, onclick: () => choose(m.id) },
        el("span", { className: "pic room", style: "display:block" }, cv), el("span", { className: "name" }, m.name)), star);
  }));
  if (!list.length) $("#grid").append(el("p", { className: "empty" }, "Nothing here yet. Point at any mode and press its star to keep it here. The tray icon lists your favorites too."));
  for (const m of list) if (m.group === "Original") plain(thumbs[m.id]);
  send("thumbs", { ids: list.map(m => m.id) });
}
function plain(cv) { // the controller does not tell us what it shows
  const px = []; for (let i = 0; i < 36; i++) px.push(70, 74, 84);
  drawThumb(cv, px);
}
function choose(id) {
  const same = id === S.cfg.mode;
  S.cfg.mode = id; S.cfg.on = true;
  send("mode", { id });
  if (!same) { drawGrid(); drawSide(); }
  drawTop(); drawDots();
}

/* ---- settings of the current mode */
function drawSide() {
  if (tab === SIDE) return drawDeskSide();
  const m = mode(S.cfg.mode), panel = $("#side"), kids = [];
  const put = (key, v) => { mcfg(m.id).vals[key] = v; send("val", { id: m.id, key, v }); };
  const head = el("div", { className: "head" }, el("h2", {}, m.name));
  if (m.params.length || m.colors.length) head.append(button("Reset", () => { S.cfg.modes[m.id] = { vals: {}, colors: [] }; send("reset", { id: m.id }); drawSide(); }, "quiet"));
  kids.push(head);
  if (m.id === "load") {
    // Two colors alone are the two sides, three or four an older cool-to-hot list, five are both.
    const set = colors(m), list = set.length > 4 ? [...set] : set.length > 2 ? [...m.colors.slice(0, 2), ...set, ...m.colors.slice(2 + set.length)] : [...set, ...m.colors.slice(set.length)];
    const dot = (i, label) => {
      const inp = el("input", { type: "color", value: list[i], "aria-label": label });
      inp.oninput = () => { list[i] = inp.value; mcfg(m.id).colors = [...list]; send("colors", { id: m.id, list }); };
      return el("div", { className: "sw" }, inp);
    };
    const by = k => val(m, m.params.find(p => p.key === "heat")) > .5 || [2, 5].includes(gauge(k));
    const row = el("div", { className: "sides" });
    if (!by("left")) row.append(el("label", {}, dot(0, "Color of the left side"), "Left color"));
    if (!by("right")) row.append(el("label", {}, dot(1, "Color of the right side"), "Right color"));
    if (row.children.length) kids.push(row);
    if (by("left") || by("right")) kids.push(el("div", { className: "sides" }, el("label", {}, dot(2, "Cool"), dot(3, "Warm"), dot(4, "Hot"), "Cool to hot")));
  } else if (mixed(m)) kids.push(el("p", { className: "hint" }, MIXED));
  else if (m.colors.length) {
    const wrap = el("div"), [min, max] = HOW_MANY[m.id] || [1, 8];
    const draw = () => {
      const list = [...colors(m)];
      const save = redraw => { mcfg(m.id).colors = [...list]; send("colors", { id: m.id, list }); if (redraw) draw(); };
      const row = el("div", { className: "colors" }, ...list.map((c, i) => {
        const inp = el("input", { type: "color", value: c, "aria-label": "Color " + (i + 1) });
        inp.oninput = () => { list[i] = inp.value; save(); };
        const sw = el("div", { className: "sw" }, inp);
        if (list.length > min) sw.append(el("button", { title: "Remove", "aria-label": "Remove color " + (i + 1), onclick: () => { list.splice(i, 1); save(true); } }, "×"));
        return sw;
      }));
      if (list.length < max) row.append(el("button", { className: "add", title: "Add a color", "aria-label": "Add a color", onclick: () => { list.push(list[list.length - 1]); save(true); } }, "+"));
      wrap.replaceChildren(row);
      if (max > 1) wrap.append(el("div", { className: "sets" }, ...SETS.map(s => el("button", { title: "Use these colors", "aria-label": "Use colors " + s.join(", "), style: `background:linear-gradient(90deg,${s.join(",")})`, onclick: () => { list.splice(0, 99, ...(max === 2 ? [s[0], s[s.length - 1]] : s)); save(true); } }))));
    };
    draw();
    kids.push(wrap);
  }
  if (m.id === "paint") {
    const inp = el("input", { type: "color", value: brush, "aria-label": "Brush color" });
    inp.oninput = () => brush = inp.value;
    const all = c => { S.cfg.paint = pts.map(() => c); send("paint", { list: S.cfg.paint.map((c, i) => [i, c]) }); };
    kids.push(el("div", { className: "colors" }, el("div", { className: "sw" }, inp), button("Fill all", () => all(brush)), button("Clear", () => all("#000000"))),
      el("p", { className: "hint" }, "Pick a color, then drag along the edge of the monitor above. Black turns a lamp off."));
  }
  for (const p of m.params) {
    const v = val(m, p);
    if (!shown(m, p)) continue;
    if (p.kind === "choice") {
      const s = el("select", {}, ...p.list.map((t, i) => el("option", { value: i, selected: i === v }, t)));
      s.onchange = () => { put(p.key, +s.value); drawSide(); };
      kids.push(el("label", { className: "field" }, p.label, s));
      if (p.key === "feel") kids.push(el("p", { className: "hint" }, FEEL_WORDS[v] + (v > 2 ? " " + FLASHES : "")));
      continue;
    }
    if (p.kind === "toggle") kids.push(flip(p.label, v > .5, on => { put(p.key, on ? 1 : 0); if (p.key === "heat" || p.key === "screen") drawSide(); }));
    else kids.push(slider(p.label, p.min, p.max, v, x => p.kind === "range" ? x + (UNIT[m.id + "." + p.key] || "") : x + "%", x => {
      put(p.key, x);
      // Red has to stay above green, so one pushes the other along.
      const pair = PAIRS[m.id + "." + p.key];
      if (pair) {
        const other = m.params.find(q => q.key === pair), o = val(m, other), w = p.key.endsWith("green") ? Math.max(o, x + 5) : Math.min(o, x - 5);
        if (w !== o) { put(other.key, Math.max(other.min, Math.min(other.max, w))); clearTimeout(push); push = setTimeout(drawSide, 400); }
      }
    }));
  }
  if (m.id === "load") kids.splice(1, 0, el("p", { id: "deg" }));
  if (m.id === "load") setTimeout(drawDeg);
  if (m.id === "temp" || m.id === "load" && [1, 2].some(x => gauge("left") === x || gauge("right") === x)) {
    const st = S.strip || {};
    if (st.heat) {
      if (m.id === "temp") kids.splice(1, 0, el("p", { id: "deg" }));
      kids.push(button("Stop reading the temperature", () => send("heat", { v: false }), "quiet"));
    } else kids.splice(1, 0, el("div", { className: "allow" }, el("p", {}, "Only administrators may read the temperature. Allow it once, and a small helper reads it whenever this mode is on. It does nothing else."), button("Allow", () => send("heat", { v: true }), "btn main")));
    setTimeout(drawDeg);
  }
  if (m.id === "timer") kids.push(button("Start again", () => send("again"), "btn main"));
  if (m.needs & 2) kids.push(el("p", { className: "hint" }, S.cfg.sound.mic && S.presets_sync.some(p => p.id === "mic" && presetOn(p)) ? "Listens to your microphone, because Sound Mountains Mic is on." : "Listens to the sound your PC plays, not to your microphone."));
  if (m.id === "police" || m.id === "storm" || m.id === "dance") kids.push(el("p", { className: "hint" }, "This mode flashes. “Soften flashes” in the settings makes it calmer."));
  if (m.group === "Original") kids.push(el("p", { className: "hint" }, "The light plays this by itself, so the picture above cannot show it."));
  if (m.id === "solid" || m.group === "Screen" && !m.colors.length || kids.length > 1) { /* always something to set */ }
  kids.push(el("div", { className: "tools", style: "margin-top:20px" }, button("Set up the strip", () => { setTab = "strip"; go("settings"); }, "btn")));
  panel.replaceChildren(...kids);
}

/* ---- settings of the program */
let setTab = "general";
const SETTABS = [["general", "General"], ["strip", "Light strip"], ["keys", "Shortcuts"], ["about", "About"]];
// What the search finds: where it is, its name, other words for it
const SETTINGS = [["general", "Use IVY Keyboard", "keyboard ciy x79 light keys layers game mode"], ["general", "Start with Windows", "autostart boot"], ["general", "Keep SyncLight from starting", "synclight"], ["general", "Lights off when the PC is locked", "lock"], ["general", "Soften flashes", "flicker calm"], ["strip", "Contrast and smoothness", "picture flicker"], ["strip", "White balance", "color yellow red green blue"], ["strip", "Your strip: lamps and corners", "led count first lamp color order monitor"], ["strip", "Save USB power", "dim flicker"], ["keys", "Keyboard shortcuts", "hotkeys keys"], ["about", "Version", "about help"]];
const setBox = (title, ...kids) => el("section", { className: "box" }, el("h2", {}, title), ...kids);
function drawSettings() {
  const c = S.cfg, box = $("#psettings"), y = box.scrollTop, set = (key, v) => { c[key] = v; send("set", { key, v }); };
  const num = (key, label) => { const i = el("input", { type: "number", min: 0, max: 120, value: c[key] }); i.onchange = () => { i.value = Math.max(0, Math.min(120, i.value | 0)); set(key, +i.value); }; return el("label", {}, label, i); };
  const pc = v => Math.round(v) + "%", cal = (i, label) => slider(label, 0, 100, Math.round(c.cal[i] * 100), pc, v => { c.cal[i] = v / 100; send("set", { key: "cal", v: c.cal }); });
  const fits = c.left + c.top + c.right + c.bottom, lamps = S.strip && S.strip.lamps, nice = k => k.split("+").join(" + "), key = (k, t) => el("div", {}, el("span", {}, t), el("kbd", {}, k));
  const pages = {
    general: () => [setBox("Start",
        flip("Start with Windows", S.auto, v => { S.auto = v; send("auto", { v }); }, "Opens quietly in the tray."),
        flip("Keep SyncLight from starting", !S.theirs, v => { S.theirs = !v; send("theirs", { v }); }, "Two programs cannot share the light.")),
      setBox("Lights", flip("Lights off when the PC is locked", c.lock_off, v => set("lock_off", v)), flip("Soften flashes", c.gentle, v => set("gentle", v), "For lightning, police lights and strong beats.")),
      setBox("IVY Keyboard", flip("Use IVY Keyboard", K().active, v => { K().active = v; saveKeys(true); if (v) toast("IVY Keyboard is in the menu now"); }, "For the CIY X79 on its cable: light, changed keys, layers and game mode. Off: it is not in the menu, and nothing listens to your keys.")),
      setBox("This window", el("p", { className: "hint", style: "margin-top:0" }, "Colors, sizes and movement are under Themes."), el("div", { className: "tools" }, button("Open themes", () => go("themes")), button("All parts back to their usual size", () => { delete more().sizes; applySizes(); sizeDeco(); wake(); saveUi(); toast("Usual sizes"); })))],
    strip: () => [setBox("Picture", slider("Contrast", 0, 100, Math.round(c.depth), pc, v => set("depth", v)), slider("Smoothness", 0, 100, Math.round(c.calm), pc, v => set("calm", v)), el("p", { className: "hint", style: "margin-top:2px" }, "Takes the flicker out of every light effect."),
        flip("Save USB power", c.limit, v => set("limit", v), "Dims bright whites. Turn on if the light flickers or drops out.")),
      setBox("White balance", el("p", { className: "hint", style: "margin-top:0" }, "If white looks yellow, lower red and green a little."), cal(0, "Red"), cal(1, "Green"), cal(2, "Blue")),
      setBox("Your strip", el("p", { className: "hint", style: "margin-top:0" }, lamps ? `The light reports ${lamps} lamps. Set here: ${fits}.` : "Lamps on each side, seen from the front."),
        el("div", { className: "nums" }, num("left", "Left"), num("top", "Top"), num("right", "Right"), num("bottom", "Bottom")),
        field("First lamp", [["right", "Bottom right"], ["left", "Bottom left"]], c.reverse ? "right" : "left", v => set("reverse", v === "right")),
        field("Monitor", S.displays.map(d => [d.name, d.label]), S.displays.some(d => d.name === c.display) ? c.display : (S.displays.find(d => d.primary) || {}).name, v => set("display", v)),
        field("Color order", ["RGB", "RBG", "GRB", "GBR", "BRG", "BGR"].map(x => [x, x]), c.wire, v => set("wire", v)),
        slider("Detail", 8, Math.max(9, fits), Math.min(c.max_segs, fits), v => v + " zones", v => set("max_segs", v)), button("Show test colors", () => send("test")), el("p", { className: "hint" }, "Left turns red, the top green, right blue."))],
    keys: () => [setBox("Everywhere", keyRow(c.side.key, "side_key", k => c.side.key = k, "The glow on and off.", "Side monitors"), keyRow(c.glow.key, "glow_key", k => c.glow.key = k, "Side monitors, strip and PC at once.", "All the ambience"), keyRow(c.halo.key, "halo_key", k => c.halo.key = k, "On and off.", "Room lights"), keyRow(c.touch.key || "Alt+T", "touch_key", k => c.touch.key = k, "Its window opens and closes.", "Phone"), ...(S.bar && S.bar.there ? [keyRow(S.bar.cfg.stay_key, "bar_key", k => S.bar.cfg.stay_key = k, "It stays on the screen, or hides by itself again.", "Floating taskbar")] : []),
        el("div", { className: "keys" }, key(nice(c.main_key), "Glow over the main monitor")),
        flip("More shortcuts for the light strip", c.hotkeys, v => { set("hotkeys", v); drawSettings(); }, "Ctrl + Alt + Shift with one more key:"), el("div", { className: "keys" + (c.hotkeys ? "" : " off3") }, key("L", "Light strip on or off"), key("N", "Next favorite"), key("↑ ↓", "Brighter, darker"))),
      setBox("In this window", el("div", { className: "keys" }, key("Ctrl + K", "Search"), key("Ctrl + and Ctrl −", "Everything bigger or smaller"), key("Ctrl + mouse wheel", "The same with the wheel"), key("Ctrl + 0", "Back to 100%"), key("Ctrl + B", "Small or wide menu"), key("Ctrl + ,", "Settings"), key("Alt + ←", "Back to the page before"))),
      setBox("With the mouse", el("div", { className: "keys" }, key("Wheel over the tray icon", "Brightness of all monitors"), key("Wheel on the taskbar", "Volume"), key("Double-click", "Clear a glowing monitor")))],
    about: () => [setBox("IVY Toolbox " + (UI.version || ""), ...((window.LOGO || [])[1] ? [el("img", { src: LOGO[1], alt: "", className: "biglogo", draggable: false })] : []), el("p", { className: "hint", style: "margin-top:0" }, "One program for the lights around your monitor, in your PC and in your room, for the cooler's screen, your monitors, the volume, your mouse and your phone."),
        el("p", { className: "hint" }, "Everything stays on this PC. Nothing is sent anywhere. IVY Touch gets scrcpy from GitHub once and otherwise talks to your phone only.")),
      setBox("How everything is doing", el("div", { className: "keys" }, ...Object.keys(APPS).filter(v => APPS[v].words && there(v)).map(v => { const w = APPS[v].words(), d = key("", APPS[v].name); d.lastElementChild.replaceWith(el("span", { className: "state" }, el("i", { className: "dot " + (w[0] === null ? "" : w[0] ? "ok" : "bad") }), el("span", {}, w[1]))); return d; })))],
  };
  box.replaceChildren(el("div", { className: "tabs", role: "tablist" }, ...SETTABS.map(([k, n]) => el("button", { role: "tab", "aria-selected": k === setTab, onclick: () => { setTab = k; drawSettings(); box.scrollTop = 0; } }, n))), el("div", { className: "boxes" }, ...pages[setTab]()));
  box.scrollTop = y;
}

/* ---- themes: colors, and how big and lively everything is */
function drawThemes() {
  const m = more(), box = $("#pthemes"), y = box.scrollTop, put = (k, v) => { v === undefined ? delete m[k] : m[k] = v; applySizes(); saveUi(); };
  const size = slider("Size of everything", 50, 250, Math.round((UI.zoom || 1) * 100), v => v + "%", () => {}), zs = size.querySelector("input"), out = size.querySelector("output");
  // The page itself grows with it, so the size changes once the slider is let go.
  zs.id = "zoomslider"; zs.step = 5; zs.oninput = () => { zs.style.setProperty("--v", (zs.value - 50) / 2 + "%"); out.textContent = zs.value + "%"; }; zs.oninput.show = zs.oninput; zs.onchange = () => { zs.blur(); setZoom(zs.value / 100, true); };
  const own = { ...OWN, ...(m.own || {}) }, ownColor = (k, label) => { const i = el("input", { type: "color", value: own[k], "aria-label": label }); i.oninput = () => { own[k] = i.value; m.own = { ...own }; if (UI.theme === "own") applyTheme(), wake(); saveUi(); drawThemePictures("own"); }; return el("label", {}, el("div", { className: "sw" }, i), label); };
  const face = t => { const p = picEl(t, true), b = el("button", { className: "face" + (p ? "" : " none"), title: p ? "Another picture for " + t.name : "Add a picture of " + t.name, "aria-label": "Picture for " + t.name, onclick: () => choosePic(t.id) }); b.append(p || icon("plus")); return b; };
  const card = t => { const half = (day, name) => { const b = el("button", { className: "half", "aria-label": t.name + ", " + name, "aria-pressed": UI.theme === t.id && !!UI.day === day, onclick: () => setTheme(t.id, day) }), s = el("span"); s.append(icon(day ? "sun" : "moon"), name); s.firstChild.style.width = "14px"; b.append(s); return b; };
    return el("article", { className: "theme" + (UI.theme === t.id ? " on" : "") }, el("canvas", { "data-theme": t.id }), half(true, "Day"), half(false, "Night"), face(t), el("div", { className: "words" }, el("b", {}, t.name), el("small", {}, t.about))); };
  const kids = [...(choosing ? [chooser()] : []), el("div", { className: "boxes" },
    glassBox(), el("div", { className: "stack" }, pictureBox(), setBox("Day or night", el("div", { className: "two", role: "tablist", style: "margin:4px 0 6px" }, ...[[true, "Day"], [false, "Night"]].map(([d, n]) => el("button", { role: "tab", "aria-selected": !!UI.day === d, onclick: () => setTheme(UI.theme, d) }, n))), el("p", { className: "hint" }, "Every theme has both. Click the left half of a picture for its day, the right half for its night."))),
    setBox("Sizes", size, slider("Size of cards and pictures", 70, 160, Math.round((m.card || 1) * 100), v => v + "%", v => put("card", v / 100)), slider("Round corners", 0, 180, Math.round((m.round ?? 1) * 100), v => v + "%", v => put("round", v / 100)),
      el("p", { className: "hint" }, "Ctrl + mouse wheel works everywhere. Pull the edges between the parts of the window to give each one more room."), el("div", { className: "tools" }, button("Usual sizes", () => { delete m.card; delete m.round; delete m.sizes; applySizes(); setZoom(1); sizeDeco(); wake(); saveUi(); drawThemes(); }))),
    setBox("Claude", syncSwitch()),
    setBox("Movement", flip("Drawings in the background", !m.plain, v => { put("plain", v ? undefined : true); sizeDeco(); wake(); }, "Stars, petals, bubbles: whatever belongs to the theme."), flip("Landscapes and pictures", !m.noart, v => { put("noart", v ? undefined : true); sizeDeco(); wake(); drawThemes(); }, "On the home page and at the top of every page."), flip("Let everything move", !m.still, v => { put("still", v ? undefined : true); fresh = 1; wake(); }, "It rests by itself while you use another program.")))];
  for (const t of THEMES) if (Array.isArray(t)) kids.push(el("h2", { className: "group" }, t[1]), el("div", { className: "themes" })); else kids[kids.length - 1].append(card(t));
  kids.push(el("h2", { className: "group" }, "My own"), el("div", { className: "themes" }, card(ownTheme()), el("section", { className: "box" }, el("div", { className: "sides", style: "margin-top:0" }, ownColor("base", "Mood"), ownColor("first", "Buttons"), ownColor("second", "Sparkle")),
    field("Drawings", MOTIF_NAMES, own.motif, v => { own.motif = v; m.own = { ...own }; if (UI.theme === "own") applyTheme(), wake(); saveUi(); drawThemePictures("own"); }))));
  box.replaceChildren(...kids); box.scrollTop = y; drawThemePictures();
}
// Liquid glass: on or off, ready-made looks, and its four sliders. The whole window shows every change while you pull.
function glassBox() {
  const own = (k, label, hint) => { const s = slider(label, 0, 100, Math.round(glaze[k]), v => v + "%", v => { setGlass({ [k]: v }, true); mark(); }); s.title = hint; s.querySelector("input").dataset.glass = k; return s; };
  const same = v => Object.keys(v).every(k => Math.round(glaze[k]) === v[k]), chips = GLASS_LOOKS.map(([n, v]) => el("button", { "aria-pressed": same(v), onclick: () => { setGlass(v); mark(); } }, n)), mark = () => chips.forEach((c, i) => c.setAttribute("aria-pressed", same(GLASS_LOOKS[i][1])));
  return el("section", { className: "box glassbox" }, el("h2", {}, "Liquid glass"), flip("Everything out of glass", glaze.on, v => setGlass({ on: v }), "Over every theme: moving water behind, and panels that bend the light."),
    ...(glaze.on ? [el("div", { className: "chips" }, ...chips), own("clear", "Transparency", "How much you see through the panels. What is written on them always stays readable."), own("thick", "Glassiness", "How thick the glass is: how much it bends and shines at the edges."), own("frost", "Frost", "How milky the glass is."), own("flow", "Liquid", "How lively the water is. At 0 it lies still.")] : []));
}
/* The picture of the theme in use, and where to get another one */
const setPic = (id, v) => { const m = more(), p = { ...(m.pics || {}) }, was = picOf(THEME(id)); v === undefined ? delete p[id] : p[id] = v; m.pics = p; if (!Object.keys(p).length) delete m.pics; if (picOf(THEME(id)) !== was) setFit(id, null); saveUi(); drawArt(); if (view === "themes") drawThemes(); };
function choosePic(id) { choosing = id; drawThemes(); $("#pthemes").scrollTop = 0; }
// The round frame, big: drag the picture, turn the wheel or use the slider, and every other place follows at once.
function fitter(t) {
  const pic = picEl(t, false); pic.classList.add("fitter"); pic.tabIndex = 0; pic.setAttribute("role", "img"); pic.setAttribute("aria-label", "Picture for " + t.name + ". Arrow keys move it, plus and minus change its size.");
  const shape = () => { const m = pic.querySelector("img, video"), w = m.naturalWidth || m.videoWidth || 1, h = m.naturalHeight || m.videoHeight || 1; return [Math.max(1, w / h), Math.max(1, h / w)]; };
  const size = slider("Size", 40, 400, Math.round(fitOf(t.id)[0] * 100), v => v + "%", v => grow(v / 100, true)), i = size.querySelector("input"), o = size.querySelector("output");
  const show = () => { const v = Math.round(fitOf(t.id)[0] * 100); i.value = v; i.style.setProperty("--v", (v - 40) / 3.6 + "%"); o.textContent = v + "%"; };
  // What is in the middle of the frame stays there while the size changes.
  const grow = (z, quiet) => { const [was, x, y] = fitOf(t.id); z = Math.max(.4, Math.min(4, z)); setFit(t.id, [z, x * z / was, y * z / was], shape()); if (!quiet) show(); };
  let hold = null;
  pic.onpointerdown = e => { if (e.button) return; e.preventDefault(); pic.focus({ preventScroll: true }); pic.setPointerCapture(e.pointerId); pic.classList.add("held"); hold = [e.clientX, e.clientY, fitOf(t.id)]; };
  pic.onpointermove = e => { if (!hold) return; const [X, Y, [z, x, y]] = hold, k = 100 / pic.clientWidth; setFit(t.id, [z, x + (e.clientX - X) * k, y + (e.clientY - Y) * k], shape()); };
  pic.onpointerup = pic.onpointercancel = pic.onlostpointercapture = () => { if (!hold) return; hold = null; pic.classList.remove("held"); if (late && !busyField()) { late = false; again(); } };
  pic.onwheel = e => { if (e.ctrlKey) return; e.preventDefault(); grow(fitOf(t.id)[0] * (e.deltaY < 0 ? 1.07 : 1 / 1.07)); };
  pic.onkeydown = e => { const go = { ArrowLeft: [-2, 0], ArrowRight: [2, 0], ArrowUp: [0, -2], ArrowDown: [0, 2] }[e.key], by = { "+": 1.07, "=": 1.07, "-": 1 / 1.07 }[e.key]; if (e.ctrlKey || e.altKey || !go && !by) return; e.preventDefault(); e.stopPropagation(); const [z, x, y] = fitOf(t.id); go ? setFit(t.id, [z, x + go[0], y + go[1]], shape()) : grow(z * by); };
  return el("div", { className: "fitrow" }, pic, el("div", {}, el("p", { className: "hint", style: "margin-top:0" }, "Drag the picture to move it. Turn the mouse wheel over it, or use the slider, to make it bigger or smaller."), size,
    el("div", { className: "tools" }, button("Done", () => { choosing = null; drawThemes(); }, "btn main"), button("Back to the middle", () => { setFit(t.id, null); show(); }))));
}
function pictureBox() {
  const t = THEME(UI.theme), p = picEl(t, false), pony = THEMES.findIndex(x => x.id === t.id) < THEMES.findIndex(x => x[0] === "special") && t.id !== "own";
  setTimeout(films);
  return setBox("Picture for " + t.name, el("div", { className: "picrow" }, p || el("span", { className: "tpic blank" }, icon("plus")), el("div", {}, el("p", { className: "hint", style: "margin-top:0" }, p ? "It shows on the home page and at the top of every page." : pony ? "No picture of " + t.name + " yet. Choose one from your PC, or drop it on this page." : "No picture yet. Choose one from your PC, or drop it on this page."),
    el("div", { className: "tools" }, button(p ? "Change or resize" : "Choose a picture", () => choosePic(t.id), p ? "btn" : "btn main"), ...(p ? [button("None", () => setPic(t.id, ""))] : [])))));
}
function chooser() {
  const t = THEME(choosing), now = picOf(t), done = v => { setPic(t.id, v); $("#pthemes").scrollTop = 0; }, one = e => el("button", { className: "pictile", title: e.name, "aria-label": e.name, "aria-pressed": now === e.id, onclick: () => done(e.id) }, el("img", { src: url("thumb", e.id), alt: "", loading: "lazy", draggable: false }), el("small", {}, e.name));
  const rows = [["My Files", "From your pictures in IVY Frost"], ["Claude", "Claude"], ["IVY Loops", "Loops"]].map(([g, name]) => [name, S.library.filter(e => e.group === g && !e.id.startsWith("screen:"))]).filter(r => r[1].length);
  setTimeout(films);
  return el("section", { className: "box chooser" }, el("h2", {}, "Picture for " + t.name), ...(now ? [fitter(t), el("h3", {}, "Another picture")] : []), el("p", { className: "hint", style: "margin-top:0" }, "Pictures and GIFs from your PC stay on this PC. Cut-out pictures with a see-through background look best."),
    el("div", { className: "tools" }, button("From my PC…", () => send("theme_pick", { id: t.id }), now ? "btn" : "btn main"), ...(PICS[t.id] && now !== "own" ? [button("My own one", () => done("own"))] : []), ...(PICS[t.id] ? [button("Remove my own one", () => send("theme_unpick", { id: t.id }))] : []), ...(t.pic && now !== t.pic ? [button("The usual one", () => done(t.pic))] : []), ...(now ? [button("None", () => done(""))] : []), button("Close", () => { choosing = null; drawThemes(); })),
    ...rows.flatMap(([name, list]) => [el("h3", {}, name), el("div", { className: "pictiles" }, ...list.map(one))]));
}
// Painted when they come into sight, a few at a time.
let watcher;
function drawThemePictures(only) {
  if (only) { const c = $(`#pthemes canvas[data-theme=${only}]`); if (c) themePicture(c, THEME(only)); return; }
  watcher?.disconnect(); watcher = new IntersectionObserver(l => { for (const e of l) if (e.isIntersecting) { watcher.unobserve(e.target); themePicture(e.target, THEME(e.target.dataset.theme)); } }, { root: $("#pthemes"), rootMargin: "300px" });
  for (const c of document.querySelectorAll("#pthemes canvas")) watcher.observe(c);
}

/* ---- the wall */
const glow = $("#glow"), gx = glow.getContext("2d"), far = $("#far"), near = $("#near");
function place() {
  const st = $("#stage"), W = st.clientWidth, H = st.clientHeight, d = window.devicePixelRatio || 1;
  glow.width = W * d; glow.height = H * d; gx.setTransform(d, 0, 0, d, 0, 0);
  // The light itself is blurred anyway, so a quarter of the pixels is enough.
  for (const c of [far, near]) { c.width = W / 2; c.height = H / 2; }
  if (!S) return;
  const a = S.aspect || 2.39, roomT = Math.min(56, H * .17), roomB = roomT;
  let h = H - roomT - roomB, w = h * a;
  if (w > W - 130) { w = W - 130; h = w / a; }
  const x = (W - w) / 2, y = roomT + (H - roomT - roomB - h) / 2, m = $("#monitor");
  Object.assign(m.style, { left: x + "px", top: y + "px", width: w + "px", height: h + "px" });
  const c = S.cfg; pts = [];
  stepX = w / Math.max(1, c.top, c.bottom); stepY = h / Math.max(1, c.left, c.right);
  const mid = (i, n) => (i + .5) / n;
  for (let i = 0; i < c.left; i++) pts.push([x, y + h * (1 - mid(i, c.left)), -1, 0]);
  for (let i = 0; i < c.top; i++) pts.push([x + w * mid(i, c.top), y, 0, -1]);
  for (let i = 0; i < c.right; i++) pts.push([x + w, y + h * mid(i, c.right), 1, 0]);
  for (let i = 0; i < c.bottom; i++) pts.push([x + w * (1 - mid(i, c.bottom)), y + h, 0, 1]);
  drawGlow();
}
function drawGlow() {
  if (!S) return;
  const chip = mode(S.cfg.mode).group === "Original", on = frame && !chip && frame.length >= pts.length * 3;
  for (const [cv, wide, out] of [[far, 74, 6], [near, 17, 5]]) {
    const c = cv.getContext("2d");
    c.setTransform(.5, 0, 0, .5, 0, 0); c.clearRect(0, 0, 9999, 9999);
    if (!on) continue;
    pts.forEach(([x, y, dx, dy], i) => {
      c.fillStyle = `rgb(${frame[i * 3]},${frame[i * 3 + 1]},${frame[i * 3 + 2]})`;
      // Each lamp is a small block, just long enough to touch the next one.
      const n = dx ? stepY : stepX, cx = x + dx * out, cy = y + dy * out;
      dx ? c.fillRect(cx - wide / 2, cy - n / 2 - .5, wide, n + 1) : c.fillRect(cx - n / 2 - .5, cy - wide / 2, n + 1, wide);
    });
  }
  gx.clearRect(0, 0, glow.clientWidth, glow.clientHeight);
  if (S.cfg.mode === "paint") pts.forEach(([x, y, dx, dy], i) => {
    gx.beginPath(); gx.arc(x + dx * 13, y + dy * 13, 4.2, 0, 7); gx.fillStyle = S.cfg.paint[i] || "#000"; gx.fill();
    gx.lineWidth = 1; gx.strokeStyle = "rgba(255,255,255,.55)"; gx.stroke();
  });
}
let painting = false;
function dab(e) {
  const r = glow.getBoundingClientRect(), X = e.clientX - r.left, Y = e.clientY - r.top;
  let best = -1, bd = 46 ** 2;
  pts.forEach(([x, y, dx, dy], i) => { const d = (x + dx * 13 - X) ** 2 + (y + dy * 13 - Y) ** 2; if (d < bd) { bd = d; best = i; } });
  if (best < 0 || S.cfg.paint[best] === brush) return;
  while (S.cfg.paint.length < pts.length) S.cfg.paint.push("#000000");
  S.cfg.paint[best] = brush; send("paint", { list: [[best, brush]] });
}
glow.onpointerdown = e => { if (S && S.cfg.mode === "paint") { painting = true; glow.setPointerCapture(e.pointerId); dab(e); } };
glow.onpointermove = e => { if (painting) (e.getCoalescedEvents?.() || [e]).forEach(dab); };
glow.onpointerup = glow.onpointercancel = () => painting = false;

function drawThumb(cv, px) {
  const c = cv.getContext("2d"), W = cv.width, H = cv.height;
  c.globalCompositeOperation = "source-over"; c.clearRect(0, 0, W, H); c.lineWidth = 15; c.lineCap = "butt";
  const x0 = W * .22, x1 = W * .78, y0 = H * .25, y1 = H * .82, side = y1 - y0, top = x1 - x0, all = side * 2 + top;
  const at = t => { let d = t * all; if (d < side) return [x0, y1 - d]; d -= side; if (d < top) return [x0 + d, y0]; return [x1, y0 + d - top]; };
  const n = px.length / 3;
  for (let i = 0; i < n; i++) {
    const a = at(i / n), b = at(Math.min(1, (i + 1.15) / n));
    c.strokeStyle = `rgb(${px[i * 3]},${px[i * 3 + 1]},${px[i * 3 + 2]})`;
    c.beginPath(); c.moveTo(...a); c.lineTo(...b); c.stroke();
  }
}


/* ---- what is on, in words over the picture */
function drawTop() {
  const c = S.cfg, m = mode(c.mode), st = S.strip || {};
  drawHead(); if (view !== "light") return;
  $("#title").textContent = c.on ? m.name : "Lights off";
  $("#about").textContent = c.on ? m.about : "Switch the light on or pick a mode.";
  $("#stage").classList.toggle("paint", c.mode === "paint");
  notice(st.other ? ["SyncLight is open and controls the light.", "Close SyncLight", () => send("close_other")] : st.button ? ["The button on the light was pressed.", "Take over again", () => send("take_back")]
    : st.error && (m.needs & 1 || mixed(m)) ? ["The screen cannot be read right now: " + st.error] : !st.connected && st.waited ? ["Check that the light's USB plug is in. It connects by itself."] : null);
}
$("#saving").onclick = () => { syncTab = "mine"; editing = null; go("sync"); };

/* ---- IVY Gear: the mouse. What a button does stays in the mouse if the mouse can do it. */
const GE = () => S.cfg.gear, MP = () => GE().profiles[GE().profile], MB = ["Left", "Right", "Wheel", "Forward", "Back", "DPI button"];
const MTABS = [["buttons", "Buttons"], ["dpi", "DPI"], ["light", "Light"], ["power", "Performance"], ["profiles", "Profiles"], ["macros", "Macros"]];
let mTab = "buttons", mAt = 3, mMacro = 0, mRec = null, mAsk = "", mPick = null;
const saveGear = push => send("gear", { v: GE(), push: !!push });
const saveMacros = () => send("gear_macros", { v: S.macros });
const act = id => S.gear.actions.find(a => a.id === id);
const keyName = c => (S.gear.keys.find(k => k[0] === c) || [0, c])[1];
const comboName = s => s.split("+").filter(Boolean).map(keyName).join(" + ");
const macroOf = id => S.macros.find(m => m.id === id);
const drawGear = () => view === "keyboard" ? drawKeyboard() : drawMouse();
const noAction = () => ({ id: "", arg: "", every: 50, times: 0 });
// The same rule as `in_mouse` in gear.rs.
function fitsMouse(m) {
  if (!m || !m.steps.length || m.steps.length > S.gear.most.steps || m.steps.some(s => s.wait > 4095)) return false;
  const down = new Set(); for (const s of m.steps) s.down ? down.add(s.what) : down.delete(s.what);
  return !down.size;
}
const needsUs = b => !!(b.double.id || b.hold.id || (b.press.id && (act(b.press.id).ours || b.press.id === "macro" && !fitsMouse(macroOf(b.press.arg)))));
function actionName(a) {
  const d = act(a.id); if (!d) return "Nothing";
  const last = p => p.split(/[\\/]/).filter(Boolean).pop() || p;
  switch (d.asks) {
    case "keys": return comboName(a.arg) || "No key yet";
    case "macro": return "Macro: " + ((macroOf(a.arg) || {}).name || "none yet");
    case "dpi": return (a.arg || 400) + " DPI while held";
    case "fire": return a.times ? "Rapid fire, " + a.times + " clicks" : "Rapid fire while held";
    case "open": return a.arg ? "Open " + last(a.arg) : "Open: nothing yet";
    case "preset": return "Preset: " + ((S.presets_sync.find(p => p.id === a.arg) || {}).name || "none yet");
    case "mine": return mineName(+a.arg || 0);
    case "level": return "Screens at " + (a.arg || 100) + "%";
    case "layer": return (a.id === "layer" ? "Layer while held: " : "To layer and back: ") + layerName(+a.arg);
    case "profile": return "Profile: " + ((GE().profiles[+a.arg || 0] || {}).name || "none yet");
  }
  return d.name;
}
function mouseWords() {
  const m = S.mouse || {};
  if (!GE().mouse) return [null, m.found ? "Connected, not set up yet" : "Not set up yet"];
  if (m.other) return [false, "Its original program is open"];
  if (!m.found) return [false, "Mouse not found"];
  const b = m.battery == null ? "" : m.battery + "%" + (m.full ? ", full" : m.charging ? ", charging" : "");
  if (m.asleep) return [m.waiting ? false : null, m.waiting ? "Move the mouse to save your changes" : "Asleep" + (b ? ", battery " + b : "")];
  return [true, m.waiting ? "Saving into the mouse…" : b ? "Battery " + b : "Connected"];
}
function drawMouseState() {
  const m = S.mouse || {};
  if (view !== "mouse") return;
  notice( !GE().mouse ? null : m.other ? ["The mouse's original program is open. Both would write over each other, so IVY Mouse waits.", "Close it", () => send("gear_close_other")]
    : m.taken ? ["Another program uses one of the media keys that your buttons need. Close other mouse or keyboard programs, or give the marked buttons another action."] : null);
  const used = $("#mused"); if (used) used.textContent = m.last ? "Last: " + MB[m.last[0]] + ", " + ({ press: "pressed once", double: "pressed twice", hold: "held" })[m.last[1]] : "Press a marked button to try it.";
}
const mousePic = sel => `<svg viewBox="0 0 200 340" ${sel === null ? 'class="mousepic" aria-hidden="true"' : 'aria-label="Your mouse"'}><path d="M58 24C76 12 124 12 142 24c12 9 17 60 18 104 1 34 12 60 12 104 0 56-30 90-72 90s-72-34-72-90c0-44 11-70 12-104 1-44 6-95 18-104z" class="body"/><path d="M40 190c-13 24-17 46-12 66" class="flank"/>` +
  [["M60 27C70 20 82 17 92 16v110H42c1-42 6-90 18-99z", 0], ["M140 27c-10-7-22-10-32-11v110h50c-1-42-6-90-18-99z", 1], ["M94 40h12a4 4 0 0 1 4 4v44a4 4 0 0 1-4 4H94a4 4 0 0 1-4-4V44a4 4 0 0 1 4-4z", 2], ["M31 138l11-3 1 40-13 4z", 3], ["M29 186l13-4-1 44-14 1z", 4], ["M92 104h16v16H92z", 5]]
    .map(([d, i]) => `<path data-b="${i}" class="${sel === i ? "sel" : ""}" d="${d}"><title>${MB[i]}</title></path>`).join("") + "</svg>";

/* ---- one action: what, and what goes with it */
function pressKeys(now, set) { // catches one key or shortcut by where the key sits
  const b = el("button", { className: "btn" }, comboName(now) || "Press a key…");
  b.onclick = () => {
    b.textContent = "Press the keys…"; let mods = []; send("capture", { v: true });
    const done = k => { removeEventListener("keydown", dn, true); removeEventListener("keyup", up, true); b.onblur = null; send("capture", { v: false }); if (k) { now = k; set(k); } b.textContent = comboName(now) || "Press a key…"; };
    const isMod = c => /^(Control|Shift|Alt|Meta)(Left|Right)$/.test(c), known = c => S.gear.keys.some(k => k[0] === c);
    const dn = e => { e.preventDefault(); e.stopPropagation(); if (e.repeat || !known(e.code)) return; if (isMod(e.code)) { mods = [...new Set([...mods, e.code])]; b.textContent = comboName(mods.join("+")) + " + …"; } else done([...mods, e.code].join("+")); };
    const up = e => { e.preventDefault(); e.stopPropagation(); if (isMod(e.code) && mods.length) done(mods.join("+")); };
    addEventListener("keydown", dn, true); addEventListener("keyup", up, true); b.onblur = () => done();
  };
  return b;
}
function actionEditor(title, a, first, save) {
  const kb = view === "keyboard", list = S.gear.actions.filter(x => kb ? x.keys : x.mouse && (!first || !x.ours) && (K().active || !["game", "board_light", "board_next"].includes(x.id))), groups = [...new Set(list.map(x => x.group))];
  const s = el("select", { "aria-label": title }, ...(first ? [] : [el("option", { value: "", selected: !a.id }, title !== "Press" ? "Not used" : !kb ? "Nothing" : kLayer ? "As on the normal layer" : "As printed on the key")]),
    ...groups.map(g => el("optgroup", { label: g }, ...list.filter(x => x.group === g).map(x => el("option", { value: x.id, selected: x.id === a.id }, x.name + (x.ours && !kb ? " *" : ""))))));
  s.onchange = () => { const d = act(s.value), def = { dpi: "400", level: "60", mine: "0", profile: "0", preset: S.presets_sync[0].id, macro: (S.macros[0] || {}).id || "", layer: String(Math.max(1, kLayer)) }; Object.assign(a, noAction(), { id: s.value, arg: d ? def[d.asks] || "" : "" }); save(true); };
  const kids = [el("label", { className: "field" }, title, s)], asks = (act(a.id) || {}).asks, set = v => { a.arg = String(v); save(true); };
  if (asks === "keys") kids.push(el("div", { className: "tools" }, pressKeys(a.arg, set)));
  if (asks === "macro") kids.push(S.macros.length ? field("Which macro", S.macros.map(m => [m.id, m.name]), a.arg, set) : button("Make a macro first", () => { mTab = kTab = "macros"; drawGear(); }));
  if (asks === "dpi") kids.push(slider("DPI while held", 2, 12, (+a.arg || 400) / 100, v => v * 100, v => { a.arg = String(v * 100); save(); }));
  if (asks === "fire") kids.push(slider("Pause between clicks", 5, 255, a.every, v => v + " ms", v => { a.every = v; save(); }), slider("Clicks", 0, 255, a.times, v => v || "While held", v => { a.times = v; save(); }));
  if (asks === "open") {
    const t = el("input", { className: "text", value: a.arg, placeholder: "website.com or a file", "aria-label": "What to open" }); t.onchange = () => set(t.value.trim());
    kids.push(t, el("div", { className: "tools" }, button("Choose a file", () => { mPick = p => set(p); send("gear_pick", { v: "open" }); })));
  }
  if (asks === "preset") kids.push(field("Which preset", S.presets_sync.map(p => [p.id, p.name]), a.arg, set));
  if (asks === "mine") kids.push(field("Which one", S.mine.places.map((p, i) => [String(i), mineName(i)]), a.arg, set));
  if (a.id === "mine_next") {
    const full = S.mine.places.flatMap((p, i) => p.used ? [mineName(i)] : []);
    kids.push(el("p", { className: "hint" }, full.length > 1 ? "Goes round: " + full.join(" → ") : full.length ? "Only “" + full[0] + "” is filled. Fill a second place in Sync Presets, My presets, to switch between them." : "Your 15 places are still empty. Fill them in Sync Presets, My presets."));
  }
  if (asks === "level") kids.push(slider("Brightness", 0, 100, +a.arg || 0, v => v + "%", v => { a.arg = String(v); save(); }));
  if (asks === "layer") kids.push(KP().layers.length > 1 ? field("Which layer", KP().layers.map((l, i) => [String(i), l.name]).slice(1), a.arg, set) : button("Make a layer first", () => { Object.assign(a, noAction()); KP().layers.push({ name: "Layer 1", keys: {} }); Object.assign(a, { id: "layer", arg: "1" }); set("1"); }));
  if (asks === "profile") kids.push(field("Which profile", GE().profiles.map((p, i) => [String(i), p.name]), a.arg, set));
  return el("div", {}, ...kids);
}
function drawMouseSide() {
  const box = $("#mside"), y = box.scrollTop, g = GE(), kids = [];
  if (mTab === "buttons") {
    const b = MP().buttons[mAt], first = mAt < 2;
    const save = redraw => { saveGear(redraw); if (redraw) drawMouse(); };
    kids.push(el("h3", {}, MB[mAt]), actionEditor("Press", b.press, first, save));
    if (first) kids.push(el("p", { className: "hint" }, "Left and right are always done by the mouse itself, without delay. One button always stays the left click."));
    else {
      kids.push(actionEditor("Press twice", b.double, false, save), actionEditor("Hold", b.hold, false, save));
      kids.push(el("p", { className: "hint" }, needsUs(b) ? "This button needs IVY Toolbox to be running. Without it, it opens the calculator, mail or a similar Windows app." : "This is kept in the mouse and works without IVY Toolbox, on any PC."));
      if (b.double.id) kids.push(el("p", { className: "hint" }, "A single press now waits a quarter of a second, to see if a second one comes."));
    }
    kids.push(el("h3", {}, "Games"), flip("Pause marked actions", g.paused, v => { g.paused = v; saveGear(); }, "Buttons marked “Toolbox” do nothing while this is on."),
      el("p", { className: "hint" }, "Marked actions press keys from the PC. Online games with anti-cheat may not like that, and macros and rapid fire can break a game's rules even when they sit in the mouse."), el("p", { className: "hint", id: "mused" }));
  } else if (mTab === "macros") {
    kids.push(el("h3", {}, "About macros"), el("p", { className: "hint" }, "A macro of up to " + S.gear.most.steps + " steps is kept in the mouse. Longer ones are played by IVY Toolbox."),
      el("p", { className: "hint" }, "Keys are recorded only after you press Record, and only inside this window. Macros stay on this PC. They are never uploaded with your settings, but do not record passwords all the same."),
      el("div", { className: "tools" }, button("Stop all running macros", () => send("gear_stop"))));
  } else {
    kids.push(el("h3", {}, "Profile"), field("In use", g.profiles.map((p, i) => [String(i), p.name]), String(g.profile), v => { g.profile = +v; saveGear(); drawMouse(); }),
      el("p", { className: "hint" }, mTab === "light" ? "The light is the same in every profile. Sync presets and personal presets can bring their own." : "Buttons, DPI and performance belong to this profile."),
      el("p", { className: "hint" }, "Changes go into the mouse one second after you stop. They stay there after a restart or when you unplug the receiver."));
    if (S.mouse.profile !== g.profile && g.by_app) kids.push(el("p", { className: "hint" }, "Right now “" + (g.profiles[S.mouse.profile] || {}).name + "” is in the mouse, because its program is in front."));
  }
  box.replaceChildren(...kids); box.scrollTop = y; drawMouseState();
}

/* The darker colors, shown as an LED with them would look: LEDs and screens count differently. */
function toneBar(t, list) {
  const one = c => "rgb(" + rgbOf(c).map(v => Math.round(255 * Math.pow(Math.pow(v / 255, t.curve) * t.level, 1 / 2.2))).join(",") + ")";
  return "background:linear-gradient(90deg," + (list.length > 1 ? list : [list[0], list[0]]).map(one).join(",") + ")";
}
function drawTones(box = $("#mtones")) {
  if (!box) return; const g = GE(), l = g.mouse_light;
  const shows = l.follow === "own" ? [] : (S.mouse || {}).shows || [], list = shows.length ? shows : l.follow === "own" ? l.colors : ["#888888"];
  const now = $("#mshows"); if (now) { now.style = shows.length ? toneBar(S.gear.tones.find(t => t.id === g.mouse_tone), shows) : ""; now.textContent = shows.length ? "" : "waiting for the light"; }
  box.replaceChildren(...S.gear.tones.map(t => el("button", { className: "preset", "aria-pressed": g.mouse_tone === t.id, onclick: () => { g.mouse_tone = t.id; saveGear(); drawTones(); } }, el("span", { className: "bar", style: toneBar(t, list) }), el("span", { className: "words" }, el("b", {}, t.name), el("small", {}, t.about)))));
}

/* ---- the pages */
const newId = () => "m" + Date.now().toString(36) + Math.floor(Math.random() * 1e6).toString(36);
const MPAGES = {
  buttons() {
    const pic = el("div"); pic.innerHTML = mousePic(mAt);
    pic.onclick = e => { const i = e.target.dataset && e.target.dataset.b; if (i !== undefined) { mAt = +i; drawMouse(); } };
    return [el("div", { className: "mkeys" }, pic, el("div", { className: "mlist" }, ...MP().buttons.map((b, i) => el("button", { "aria-pressed": i === mAt, onclick: () => { mAt = i; drawMouse(); } }, el("b", {}, MB[i]),
      el("span", {}, [actionName(b.press), b.double.id && "twice: " + actionName(b.double), b.hold.id && "hold: " + actionName(b.hold)].filter(Boolean).join(" · ")), needsUs(b) ? el("i", { className: "tag", title: "Needs IVY Toolbox to be running" }, "Toolbox") : el("i")))))];
  },
  dpi() {
    const p = MP(), D = S.gear.dpi;
    const row = (s, i) => {
      const [r, out] = range(0, D.length - 1, D.indexOf(s.dpi), v => D[v] + " DPI", v => { s.dpi = D[v]; saveGear(); }); r.setAttribute("aria-label", "DPI of stage " + (i + 1));
      const c = el("input", { type: "color", value: s.color, "aria-label": "Color of stage " + (i + 1) }); c.oninput = () => { s.color = c.value; saveGear(); };
      return el("div", { className: i === p.stage ? "on" : "" }, button(i === p.stage ? "In use" : "Use", () => { p.stage = i; saveGear(); drawMouse(); }), el("div", { className: "sw" }, c), r, out,
        p.stages.length > 1 ? button("×", () => { p.stages.splice(i, 1); if (p.stage >= i && p.stage) p.stage--; saveGear(); drawMouse(); }, "mini") : el("i"));
    };
    return [el("p", { className: "hint", style: "margin:0 0 12px" }, "Higher is faster. The DPI button steps through these, and the mouse shows the color of the stage."), el("div", { className: "stages" }, ...p.stages.map(row)),
      ...(p.stages.length < 6 ? [el("div", { className: "tools" }, button("+ Add a stage", () => { p.stages.push({ dpi: 1600, color: "#ffffff" }); saveGear(); drawMouse(); }))] : [])];
  },
  light() {
    const l = GE().mouse_light, e = S.gear.effects.find(x => x.id === l.effect), save = () => saveGear(), kids = [];
    kids.push(field("Colors from", [["own", "The mouse's own"], ["light", "IVY Light and the sync presets"], ["glow", "IVY Glow"], ["halo", "IVY Halo"], ...(K().active ? [["keys", "IVY Keyboard"]] : [])], l.follow, v => { l.follow = v; save(); drawMouse(); }));
    if (l.follow !== "own") kids.push(el("p", { className: "hint" }, "The mouse shows the main color of these lights, in every preset. When they follow your screen or a temperature, it goes along in steps: every change is written into the mouse's memory, so not every flicker counts."));
    if (l.follow !== "own") kids.push(el("p", { className: "mshows" }, "Now: ", el("i", { id: "mshows" })));
    // Effects that bring their own colors cannot follow anything.
    const can = l.follow === "own" ? S.gear.effects : S.gear.effects.filter(x => x.colors);
    kids.push(field("Effect", can.map(x => [x.id, x.name]), can.some(x => x.id === l.effect) ? l.effect : "steady", v => { l.effect = v; save(); drawMouse(); }));
    if (e.colors && l.follow === "own") kids.push(colorEditor([...l.colors].slice(0, e.colors), e.id === "flicker" ? 2 : 1, e.colors, list => { l.colors = [...list]; save(); drawTones(); }));
    if (e.id !== "off" || l.follow !== "own") kids.push(slider("Brightness", 1, 4, l.bright + 1, v => v + " of 4", v => { l.bright = v - 1; save(); }));
    if (e.speed) kids.push(slider("Speed", 1, 3, l.speed + 1, v => v + " of 3", v => { l.speed = v - 1; save(); }));
    if (e.id === "stream") kids.push(flip("Run the other way", l.back, v => { l.back = v; save(); }));
    kids.push(flip("Light off while moving", MP().dark, v => { MP().dark = v; save(); }, "Saves battery. Belongs to the profile."));
    const box = el("div", { className: "looks", id: "mtones", style: "max-width:640px" }); drawTones(box);
    setTimeout(drawTones);
    return [el("h3", {}, "How dark the colors are"), box, el("p", { className: "hint", style: "margin-bottom:18px" }, "Counts for every color of the mouse, its own, the synced ones and those of the DPI stages. " + (e.colors || l.follow !== "own" ? "" : "This effect makes its own colors, so only Brightness changes it.")), el("div", { className: "narrow box" }, ...kids)];
  },
  power() {
    const p = MP(), save = () => saveGear(), m = S.mouse || {};
    return [el("div", { className: "narrow box" },
      field("Polling rate", S.gear.rates.map(r => [r, r + " Hz"]), p.rate, v => { p.rate = +v; save(); }), el("p", { className: "hint", style: "margin-top:-4px" }, "How often the mouse reports. 1000 Hz is the quickest; lower saves battery."),
      field("Lift-off distance", [[1, "1 mm"], [2, "2 mm"]], p.lift, v => { p.lift = +v; save(); }), el("p", { className: "hint", style: "margin-top:-4px" }, "How high you can lift the mouse before the pointer stops."),
      slider("Debounce", 0, 15, p.debounce / 2, v => v * 2 + " ms", v => { p.debounce = v * 2; save(); }), el("p", { className: "hint", style: "margin-top:-4px" }, "Lower is quicker. Raise it if one click counts as two."),
      slider("Sleeps after", 1, 10, p.sleep, v => v + " min", v => { p.sleep = v; save(); }), flip("Wake up by moving", p.wake, v => { p.wake = v; save(); }, "Off: only a click wakes it."),
      el("h3", {}, "Battery"), el("p", { className: "hint" }, m.battery == null ? "Not known yet. Move the mouse to wake it." : m.battery + "%" + (m.full ? ", full" : m.charging ? ", charging" : "")), button("Look again", () => send("gear_look")))];
  },
  profiles() {
    const g = GE(), kids = g.profiles.map((p, i) => {
      const n = el("input", { className: "text", value: p.name, maxLength: 40, "aria-label": "Name" }); n.onchange = () => { p.name = n.value.trim() || p.name; saveGear(); drawMouse(); };
      const a = el("input", { className: "text", value: p.app, placeholder: "game.exe", "aria-label": "Program for " + p.name }); a.onchange = () => { p.app = a.value.trim(); saveGear(true); };
      return el("section", { className: "app", style: "margin-bottom:12px;max-width:640px" }, el("div", { className: "tools", style: "margin-top:0" }, n, i === g.profile ? el("b", { style: "align-self:center" }, "In use") : button("Use", () => { g.profile = i; saveGear(); drawMouse(); }),
          ...(g.profiles.length > 1 ? [button(mAsk === "del" + i ? "Really delete?" : "Delete", () => { if (mAsk !== "del" + i) { mAsk = "del" + i; return drawMouse(); } mAsk = ""; g.profiles.splice(i, 1);
            for (const q of g.profiles) for (const b of q.buttons) for (const a of [b.press, b.double, b.hold]) if (a.id === "profile" && +a.arg >= i) a.arg = String(+a.arg > i ? a.arg - 1 : 0);
            if (g.profile >= i && g.profile) g.profile--; saveGear(); drawMouse(); })] : [])),
        ...(g.by_app ? [el("div", { className: "tools" }, el("span", { style: "align-self:center;color:var(--soft)" }, "With this program:"), a, button("Choose", () => { mPick = f => { p.app = f.split("\\").pop(); saveGear(); drawMouse(); }; send("gear_pick", { v: "app" }); }))] : []));
    });
    const full = g.profiles.length >= S.gear.most.profiles;
    return [flip("Change profiles by themselves", g.by_app, v => { g.by_app = v; saveGear(); drawMouse(); }, "When a certain program is in front, its profile goes into the mouse; afterwards the one in use comes back. That takes about two seconds."), ...kids,
      el("div", { className: "tools" }, ...(full ? [] : [button("+ Copy of the one in use", () => { g.profiles.push({ ...structuredClone(MP()), name: "Profile " + (g.profiles.length + 1), app: "" }); g.profile = g.profiles.length - 1; saveGear(); drawMouse(); }), button("Import", () => send("gear_import"))]), button("Export the one in use", () => send("gear_export", { what: "profile" }))),
      el("h3", {}, "Start over"), el("div", { className: "tools" }, button(mAsk === "reset" ? "Really restore?" : "Restore factory settings", () => { if (mAsk !== "reset") { mAsk = "reset"; return drawMouse(); } mAsk = ""; send("gear_reset"); }), button("Write everything into the mouse again", () => send("gear_again"))),
      el("p", { className: "hint" }, "Factory settings replace the profile in use and the light. Your other profiles and macros stay.")].map(k => k);
  },
  macros() {
    const list = S.macros, m = list[mMacro], kids = [];
    const save = redraw => { saveMacros(); if (redraw) drawGear(); };
    kids.push(el("div", { className: "tools", style: "margin-top:0" }, ...list.map((x, i) => el("button", { className: "btn" + (i === mMacro ? " main" : ""), onclick: () => { mMacro = i; mAsk = ""; drawGear(); } }, x.name)),
      ...(list.length < S.gear.most.macros ? [button("+ New macro", () => { list.push({ id: newId(), name: "Macro " + (list.length + 1), steps: [], run: "once", times: 2 }); mMacro = list.length - 1; save(true); })] : []), button("Import", () => send("gear_import"))));
    if (!m) return [...kids, el("p", { className: "hint" }, "A macro is a row of keys and clicks that one key or button plays for you.")];
    const n = el("input", { className: "text", value: m.name, maxLength: 40, "aria-label": "Name of the macro" }); n.onchange = () => { m.name = n.value.trim() || m.name; save(true); };
    kids.push(el("div", { className: "tools" }, n, button("Export", () => send("gear_export", { what: "macros", id: m.id })), button(mAsk === "mac" ? "Really delete?" : "Delete", () => { if (mAsk !== "mac") { mAsk = "mac"; return drawGear(); } mAsk = ""; list.splice(mMacro, 1); mMacro = Math.max(0, mMacro - 1); save(true); })),
      el("div", { className: "narrow" }, field("Plays", [["once", "Once"], ["times", "Several times"], ["held", "As long as the button is held"], ["again", "Until the button is pressed again"]], m.run, v => { m.run = v; save(true); }), ...(m.run === "times" ? [slider("How often", 1, 255, m.times, v => v + "×", v => { m.times = v; save(); })] : [])));
    const CL = { left: "Left click", right: "Right click", middle: "Middle click", back: "Back button", forward: "Forward button" }, nice = w => CL[w] || keyName(w);
    if (mRec) kids.push(el("div", { className: "recbox live", id: "recbox" }, el("b", {}, "Recording"), el("p", {}, "Type and click inside this box. Everything counts until you stop.")), el("div", { className: "tools" }, button("Stop recording", stopRecording, "btn main")));
    else {
      const swap = (i, j) => { [m.steps[i], m.steps[j]] = [m.steps[j], m.steps[i]]; save(true); };
      kids.push(el("div", { className: "tools" }, button(m.steps.length ? "Record again" : "Record", () => startRecording(m), "btn main"),
        (() => { const s = el("select", { "aria-label": "Add a step" }, el("option", { value: "" }, "+ Add a step"), el("optgroup", { label: "Mouse" }, ...Object.entries(CL).map(([k, t]) => el("option", { value: k }, t))), el("optgroup", { label: "Keys" }, ...S.gear.keys.map(k => el("option", { value: k[0] }, k[1])))); s.onchange = () => { if (s.value) { m.steps.push({ what: s.value, down: true, wait: 30 }, { what: s.value, down: false, wait: 30 }); save(true); } }; return s; })(),
        ...(m.steps.length ? [button("All pauses 30 ms", () => { m.steps.forEach(s => s.wait = 30); save(true); }), button("Clear", () => { m.steps = []; save(true); })] : [])));
      if (m.steps.length) kids.push(el("p", { className: "hint" }, view === "keyboard" ? m.steps.length + " steps." : fitsMouse(m) ? "Fits into the mouse." : "Too long for the mouse, a pause is over 4 seconds, or a key is never let go: IVY Toolbox plays it."),
        el("div", { className: "steps" }, ...m.steps.slice(0, 300).map((s, i) => {
          const w = el("input", { type: "number", min: 0, max: 60000, value: s.wait, "aria-label": "Pause after step " + (i + 1) }); w.onchange = () => { s.wait = Math.max(0, Math.min(60000, Math.round(+w.value) || 0)); save(true); };
          return el("div", {}, el("small", {}, i + 1), el("span", {}, nice(s.what)), button(s.down ? "Press" : "Let go", () => { s.down = !s.down; save(true); }, "mini"), el("label", {}, w, "ms"),
            el("span", {}, i ? button("↑", () => swap(i, i - 1), "mini") : "", i < m.steps.length - 1 ? button("↓", () => swap(i, i + 1), "mini") : "", button("×", () => { m.steps.splice(i, 1); save(true); }, "mini")));
        })), ...(m.steps.length > 300 ? [el("p", { className: "hint" }, "Only the first 300 steps are listed.")] : []));
    }
    return kids;
  },
};
/* Recording listens in this window only, and only between Record and Stop. */
function startRecording(m) {
  const NAMES = ["left", "middle", "right", "back", "forward"], steps = []; let last = 0; send("capture", { v: true });
  const add = (what, down) => { const t = performance.now(); if (steps.length) steps[steps.length - 1].wait = Math.min(60000, Math.round(t - last)); last = t; if (steps.length < 1000) steps.push({ what, down, wait: 0 }); const b = $("#recbox p"); if (b) b.textContent = steps.length + " steps"; };
  const key = e => { e.preventDefault(); e.stopPropagation(); if (!e.repeat && S.gear.keys.some(k => k[0] === e.code)) add(e.code, e.type === "keydown"); };
  const click = e => { if (!e.target.closest || !e.target.closest("#recbox")) return; e.preventDefault(); add(NAMES[e.button], e.type === "mousedown"); };
  const ev = [["keydown", key], ["keyup", key], ["mousedown", click], ["mouseup", click]];
  ev.forEach(([n, f]) => addEventListener(n, f, true));
  mRec = { m, steps, end: () => ev.forEach(([n, f]) => removeEventListener(n, f, true)) };
  drawGear();
}
function stopRecording() {
  if (!mRec) return; const { m, steps, end } = mRec; end(); mRec = null; send("capture", { v: false });
  // Whatever was still held when recording stopped is let go at the end.
  const down = new Set(); for (const s of steps) s.down ? down.add(s.what) : down.delete(s.what);
  const known = new Set(), clean = steps.filter(s => { if (s.down) known.add(s.what); return known.has(s.what); });
  for (const w of down) clean.push({ what: w, down: false, wait: 0 });
  if (clean.length) { m.steps = clean; saveMacros(); }
  if (view === "mouse" || view === "keyboard") drawGear();
}
addEventListener("blur", () => { if (mRec) stopRecording(); });
function drawMouse() {
  if (!S) return; const g = GE(), body = $("#mbody"), y = $("#mmain").scrollTop;
  $("#pmouse").classList.toggle("new", !g.mouse); $("#mtabs").style.display = g.mouse ? "" : "none";
  if (!g.mouse) {
    const go = imp => { send("gear_start", { import: imp }); }, m = S.mouse || {};
    body.replaceChildren(el("div", { className: "welcome box" }, el("h2", {}, "Let IVY Mouse look after your mouse"),
      el("p", {}, S.gear.original ? "Your buttons, DPI and light from the mouse's original program can come along. Nothing has been sent to the mouse yet." : "Nothing has been sent to the mouse yet."),
      el("p", {}, "From then on, leave the original program closed, or the two will write over each other."), ...(m.found ? [] : [el("p", { style: "color:var(--warn)" }, "The mouse is not found right now. Is its receiver plugged in?")]),
      el("div", { className: "tools" }, ...(S.gear.original ? [button("Start with my settings", () => go(true), "btn main")] : []), button("Start fresh", () => go(false), S.gear.original ? "btn" : "btn main"))));
    return drawMouseState();
  }
  $("#mtabs").replaceChildren(...MTABS.map(([k, t]) => el("button", { role: "tab", "aria-selected": k === mTab, onclick: () => { if (mRec) stopRecording(); mTab = k; mAsk = ""; drawMouse(); } }, t)));
  body.replaceChildren(...MPAGES[mTab]()); $("#mmain").scrollTop = y; drawMouseSide();
}

/* ---- news from the program */
const bytes = s => { const b = new Uint8Array(s.length / 2); for (let i = 0; i < b.length; i++) b[i] = parseInt(s.substr(i * 2, 2), 16); return b; };
// The menu's dots need not follow every little number.
let dotsT = 0; const dots = () => { if (!dotsT) dotsT = setTimeout(() => { dotsT = 0; drawDots(); drawHead(); if (view === "home") drawHome(); }, 150); };
// News is poured into what the page already has. A list or a color picker that is open right now keeps
// belonging to it; put in its place, the news would leave every choice made there without effect.
function pour(old, now) {
  if (!old || !now || typeof old !== "object" || typeof now !== "object" || Array.isArray(old) !== Array.isArray(now)) return now;
  if (Array.isArray(now)) { old.length = Math.min(old.length, now.length); now.forEach((x, i) => old[i] = i < old.length ? pour(old[i], x) : x); return old; }
  for (const k in old) if (!(k in now)) delete old[k];
  for (const k in now) old[k] = pour(old[k], now[k]);
  return old;
}
// Nobody gets a list closed or a field emptied under their hands: the page is drawn anew when they are done.
const OPENS = CSS.supports("selector(select:open)"); let late = false; const busyField = () => { const e = document.activeElement; return !!$(".fitter.held") || !!e && OPENS && !!e.closest("#pages select:open") || !!e && e.matches("#pages select, #pages input:not([type=range]):not([type=checkbox])"); };
addEventListener("focusout", () => setTimeout(() => { if (late && !busyField()) { late = false; again(); } }, 60));
window.ivy = {
  covered(v) { covered = v; films(); wake(); },
  // Not while a slider or a color is being pulled: the page under the hand stays as it is.
  dress(d) { if (!S) return; wearLook(d); const e = document.activeElement; if ((view === "sync" || view === "themes") && !glassWheel.held && !(e && e.matches("#sync input[type=range], #sync input[type=color], #pthemes input"))) again(); },
  state(s) { const first = !S; S = pour(S, s); wearLook(S.dress); drawSaving(); if (K().active !== !!$("#menu [data-go=keyboard]")) { drawMenu(); if ($("#h_light")) drawTiles(); } if (first) return go(s.view || "home"); if (busyField()) { late = true; return; } again(); },
  mouse(m) { if (!S) return; const was = S.mouse || {}; S.mouse = m; dots(); if (view === "mouse" && !mRec && (!GE().mouse && was.found !== m.found || mTab === "power" && was.battery !== m.battery)) drawMouse(); else { drawMouseState(); if (view === "mouse" && mTab === "light" && String(was.shows) !== String(m.shows)) drawTones(); } },
  keys(s) { kf = bytes(s); drawBoardGlow(); },
  touch(t) { if (S) touchNews(t); },
  claude(c) { if (S) claudeNews(c); },
  go(v) { if (S) go(v); },
  board(b) { if (!S) return; const was = S.board || {}; S.board = b; dots(); if (view !== "keyboard" || mRec) return; if (was.found !== b.found) drawKeyboard(); else drawKeyboardState(); },
  picked([what, path]) { if (what === "wrong") return alert("This is not a profile or a macro file of IVY Mouse or IVY Keyboard, nor a profile of the original program."); const f = mPick; mPick = null; if (f) f(path); },
  room(r) { if (!S) return; const was = S.room || {}; S.room = r; if (view === "home") haloLamp($("#homehalo")); if (was.link !== r.link || was.left !== r.left) dots(); drawHaloState(); if (view === "halo" && was.key_ok !== r.key_ok) drawHaloSide(); },
  bar(b) { if (!S) return; S.bar = b; dots(); if (view === "bar") { drawHead(); drawBar(); } },
  screen(o) { if (!S) return; S.cfg.screen.level = o.level; S.screens = o.screens; if (view === "screen") drawScreen(); dots(); },
  pc(s) { pcf = bytes(s); if (!S) return; if (view === "glow") drawPc(); else if (view === "home") drawHomePc(); },
  cool(b) { const e = view === "home" ? $("#homecool") : $("#coolpic"); if (e) e.src = "data:image/jpeg;base64," + b; },
  coolState(c) { if (!S) return; const was = S.cool || {}; S.cool = c; dots(); if (view === "frost") drawCool();
    if (view === "frost" && shelf === "My Files" && JSON.stringify([was.busy, was.wrong]) !== JSON.stringify([c.busy, c.wrong])) drawItems(); if (view === "frost" && was.heat !== c.heat) drawKnobs(); },
  coolItem(id) { if (!S) return; F().item = id; dots(); if (view === "frost") { drawItems(); drawKnobs(); } },
  strip(s) { if (!S) return; const was = S.strip || {}; S.strip = s; dots(); for (const i of document.querySelectorAll(".sidenow")) i.checked = !!s.side;
    if (view === "glow") { const a = was.pc || {}, b = s.pc || {}; pcNote(); if (a.ambience !== b.ambience || a.ram_helper !== b.ram_helper || a.pawnio !== b.pawnio || a.key_ok !== b.key_ok || JSON.stringify((a.ram || {}).leds) !== JSON.stringify((b.ram || {}).leds)) drawPcSide(); return; }
    if (view === "light") { drawTop(); drawDeg(); if (["temp", "load"].includes(S.cfg.mode) && was.heat !== s.heat) drawSide(); } if (view === "side") { keyNote(); if (was.side !== s.side || was.away !== s.away) drawDesk(); } },
  side(o) { for (const n in o) { const cv = maps[n]; if (!cv) continue; const [w, h, hx] = o[n], p = bytes(hx); if (cv.width !== w || cv.height !== h) { cv.width = w; cv.height = h; }
    const im = new ImageData(w, h); for (let i = 0; i < w * h; i++) { im.data.set(p.subarray(i * 3, i * 3 + 3), i * 4); im.data[i * 4 + 3] = 255; } cv.getContext("2d").putImageData(im, 0, 0); } },
  frame(s) { frame = bytes(s); if (view === "light") drawGlow(); else if (view === "home" && S) drawHomeGlow(); else if (view === "glow" && S) drawMonitor(); },
  mic(m) { if (!S) return; const was = S.mic || {}; S.mic = m; const bar = $("#miclevel"); if (bar) bar.style.width = m.level + "%"; if ((was.error !== m.error || was.gone !== m.gone) && $("#micnote")) $("#micnote").textContent = micWords(); },
  pics([list, id, wrong]) { PICS = list; if (wrong) { toast("That picture cannot be read"); return; } const m = more(); if (list[id] && m.fits) { delete m.fits[id]; saveUi(); } if (list[id] && view === "themes") { choosing = id; $("#pthemes").scrollTop = 0; } if (m.pics && (m.pics[id] === "own" || list[id])) { delete m.pics[id]; saveUi(); } drawArt(); if (view === "themes" && S) drawThemes(); },
  mics(l) { if (!S) return; S.mics = l; if (view === "sync" && editing === "mic" && !busyField()) drawSync(); },
  thumbs(o) { for (const id in o) if (thumbs[id]) drawThumb(thumbs[id], bytes(o[id])); },
};
for (const k of ["frame", "pc", "side", "cool", "keys"]) { const show = ivy[k]; ivy[k] = v => { if (tick.on && moving()) later.set(show, v); else show(v); }; }
addEventListener("contextmenu", e => e.preventDefault());
// A logo of one's own takes the place of the built-in one.
if ((window.LOGO || [])[0]) $("#brand .home svg").replaceWith(el("img", { src: LOGO[0], alt: "", className: "logo", draggable: false }));
drawMenu(); applySizes(); applyTheme(); wake();
for (const g of document.querySelectorAll(".grip")) pull(g);
send("ready");

