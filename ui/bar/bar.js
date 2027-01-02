// The page on the glass. It decides where everything is, and tells the program where the glass
// has to be (`pieces`), in every picture while something moves. Nothing runs while all is still.
const $ = s => document.querySelector(s);
const say = o => window.chrome.webview.postMessage(JSON.stringify(o));
const S = { cfg: null, presets: [], sense: null, apps: [], icons: {}, };
const STILL = matchMedia("(prefers-reduced-motion: reduce)");
const el = (tag, more = {}, ...kids) => { const e = document.createElement(tag); for (const [k, v] of Object.entries(more)) k in e ? e[k] = v : e.setAttribute(k, v); e.append(...kids); return e; };
const CROSS = '<svg viewBox="0 0 48 48"><path d="M10 10L38 38M38 10L10 38"/></svg>';

/* ---- springs: soft, with a small bounce. They can be turned round at any moment. */
class Spring {
  constructor(x = 0, stiff = 340, damp = 24) { this.x = this.to = x; this.v = 0; this.k = stiff; this.c = damp; }
  step(dt) {
    if (STILL.matches) { this.x = this.to; this.v = 0; return false; }
    for (let t = dt; t > 0; t -= .004) { const h = Math.min(t, .004); this.v += ((this.to - this.x) * this.k - this.v * this.c) * h; this.x += this.v * h; }
    if (Math.abs(this.to - this.x) < .0015 && Math.abs(this.v) < .02) { this.x = this.to; this.v = 0; return false; }
    return true;
  }
}

/* ---- programs */
// A look changes the roundness softly, and the three drops draw apart; `still` is when that is over.
const roundness = new Spring(-1, 190, 21); let still = 0;
const items = new Map();
let mouse = null, drag = null, over = null, last = 0, running = false, said = "";
function wake() { if (!running) { running = true; last = performance.now(); requestAnimationFrame(frame); } }

function newItem(a) {
  const pic = el("div", { className: "pic" }), e = el("button", { className: "app" }, pic, el("i", { className: "on" }));
  const it = { key: a.key, e, pic, size: new Spring(1, 420, 30), here: new Spring(0, 260, 22), hop: new Spring(0, 300, 11), slide: new Spring(0, 380, 30), starts: 0, gone: false };
  e.dataset.key = a.key; it.here.to = 1;
  e.onpointerdown = v => { if (v.button === 0) drag = { it, x: v.clientX, from: S.apps.findIndex(b => b.key === it.key), moved: false }; };
  e.onclick = () => { if (!drag || !drag.moved) press(it); };
  e.onauxclick = v => { if (v.button === 1) { start(it); say({ cmd: "new", key: it.key }); } };
  e.oncontextmenu = v => { v.preventDefault(); appMenu(it); };
  return it;
}
function dress(it, a) {
  const had = it.data; it.data = a; it.gone = false; it.here.to = 1;
  it.e.setAttribute("aria-label", a.name);
  const c = it.e.classList; c.toggle("open", a.wins.length > 0); c.toggle("many", a.wins.length > 1); c.toggle("active", a.active); c.toggle("calls", a.calls);
  if (a.calls && !(had && had.calls)) kick(it, 9);
  if (it.starts && a.wins.length > it.before) it.starts = 0;
  const src = S.icons[a.key];
  if (it.src !== src) { it.src = src; it.pic.replaceChildren(src ? el("img", { src, alt: "", draggable: false }) : el("i", {}, a.name.slice(0, 1).toUpperCase())); }
}
const kick = (it, v) => { it.hop.v = Math.max(it.hop.v, v * 22); wake(); };
function start(it) { it.starts = performance.now(); it.before = it.data.wins.length; kick(it, 17); }
function press(it) { hidePeek(); close_(pops.menu); if (!it.data.wins.length) start(it); say({ cmd: "click", key: it.key }); }

function drawApps() {
  const box = $("#apps"), now = S.apps.map(a => { let it = items.get(a.key); if (!it) items.set(a.key, it = newItem(a)); dress(it, a); return it; });
  for (const it of items.values()) if (!S.apps.some(a => a.key === it.key)) { it.gone = true; it.here.to = 0; }
  if (!drag || !drag.moved) { let before = null; for (const it of [...now].reverse()) { if (it.e.parentNode !== box || it.e.nextSibling !== before) box.insertBefore(it.e, before); before = it.e; } }
  if (peek.it) { const a = S.apps.find(a => a.key === peek.it.key); if (!a || !a.wins.length) hidePeek(); else if (peek.open) fillPeek(a); }
  wake();
}

/* ---- pieces above the bar: a name, a menu, previews, the gallery */
const pop = (id, fill, gap = 10, stiff = 330, damp = 23) => ({ e: $(id), grow: new Spring(0, stiff, damp), open: false, fill, gap, x: 0, w: 0, h: 0 });
// which of the panels (panels.js) is open
let panel = "";
const pops = { tip: pop("#tip", .55, 9, 520, 34), menu: pop("#menu", .80), peek: pop("#peek", .66), looks: pop("#looks", .84, 12, 250, 22) };
function open_(p, x) { p.at = x; p.open = true; p.grow.to = 1; p.e.classList.add("open"); p.w = p.e.offsetWidth; p.h = p.e.offsetHeight; wake(); }
function close_(p) { if (!p.open) return; p.open = false; p.grow.to = 0; p.e.classList.remove("open"); wake(); }

function tipFor(t, words, x) { if (pops.menu.open || pops.looks.open || pops.begin.open || panel || peek.open) return; $("#tip span").textContent = words; tip = t; open_(pops.tip, x); }
let tip = null;
const middle = e => { const r = e.getBoundingClientRect(); return r.left + r.width / 2; };

const line = (words, act, sure) => { const b = el("button", { role: "menuitem", className: sure ? "sure" : "", onclick: () => { close_(pops.menu); act(); } }, el("span", {}, words)); return b; };
function showMenu(x, ...kids) { shutStart(); shutPanel(); hidePeek(); close_(pops.tip); close_(pops.looks); $("#menu").replaceChildren(...kids); open_(pops.menu, x); }
function appMenu(it) {
  const a = it.data, k = [el("h4", {}, a.name)];
  for (const [win, title] of a.wins.slice(0, 8)) k.push(line(title, () => say({ cmd: "show", win })));
  if (a.wins.length) k.push(el("hr"));
  k.push(line(a.wins.length ? "Open another one" : "Open", () => { start(it); say({ cmd: "new", key: a.key }); }));
  if (!a.key.startsWith("process ")) k.push(line(a.pinned ? "Unpin from the bar" : "Pin to the bar", () => say({ cmd: "pin", key: a.key, name: a.name })));
  if (a.wins.length) k.push(line(a.wins.length > 1 ? "Close all " + a.wins.length + " windows" : "Close the window", () => say({ cmd: "close_all", key: a.key })));
  if (a.wins.length) { const e = line("End task", () => say({ cmd: "end", key: a.key })); e.classList.add("end"); e.title = "Ends it at once, also when it does not answer. What is not saved is lost."; k.push(el("hr"), e); }
  showMenu(middle(it.e), ...k);
}
// Windows keeps its hand over programs that run as administrator.
function cannotEnd(key) { const it = [...items.values()].find(i => i.data.key === key); if (!it) return; tipFor(it.e, "Windows does not let this one be ended from here. Task Manager can.", middle(it.e)); const t = tip; setTimeout(() => { if (tip === t) close_(pops.tip); }, 4500); }
const set = (at, v) => say({ cmd: "set", at, v });
function barMenu(x) {
  const c = S.cfg;
  showMenu(x, line("Customize…", () => openLooks("glass")), el("hr"), el("h4", {}, "Hide the bar"),
    ...(c.hide === "never" ? [] : [line("Keep it on the screen", () => say({ cmd: "stay" }), c.stay)]), line("By itself, always", () => set("/hide", "always"), c.hide === "always"), line("When a window covers it", () => set("/hide", "overlap"), c.hide === "overlap"), line("Never", () => set("/hide", "never"), c.hide === "never"),
    el("hr"), line("On every monitor", () => set("/everywhere", !c.everywhere), c.everywhere), ...(c.alone ? [line("Windows taskbar for a moment", () => say({ cmd: "tray" }))] : []), line("Close the bar", () => say({ cmd: "quit" })));
}

/* ---- previews: Windows paints the live pictures into the places kept free here */
const peek = { it: null, open: false, timer: 0 };
function fillPeek(a) {
  const sig = a.wins.map(w => w.join()).join("|"); if (peek.sig === sig) return; peek.sig = sig;
  $("#peek").replaceChildren(...a.wins.slice(0, Math.max(1, Math.floor((innerWidth - 60) / 218))).slice(0, 6).map(([win, title, small]) => {
    const b = el("button", { "aria-label": "Close", innerHTML: CROSS, onclick: v => { v.stopPropagation(); say({ cmd: "close", win }); } });
    const shot = el("div", { className: "shot" }, small ? "Minimized" : ""); if (!small) shot.dataset.win = win;
    return el("div", { className: "win", onclick: () => { hidePeek(); say({ cmd: "show", win }); } }, el("div", { className: "name" }, el("span", {}, title), b), shot);
  }));
  if (peek.open) open_(pops.peek, middle(peek.it.e));
}
function showPeek(it) { if (pops.menu.open || pops.looks.open || pops.begin.open || panel || !it.data.wins.length) return; peek.it = it; peek.sig = ""; fillPeek(it.data); close_(pops.tip); peek.open = true; open_(pops.peek, middle(it.e)); }
function hidePeek() { clearTimeout(peek.timer); if (!peek.open) return; peek.open = false; peek.it = null; close_(pops.peek); }
let thumbsSaid = "[]";
function thumbs() {
  const p = pops.peek, k = p.grow.x, list = [];
  if (p.open && k > .6) for (const s of document.querySelectorAll("#peek .shot[data-win]")) { const r = s.getBoundingClientRect(); list.push({ win: +s.dataset.win, x: r.left, y: r.top, w: r.width, h: r.height, a: Math.min(1, (k - .6) / .35) }); }
  const t = JSON.stringify(list); if (t !== thumbsSaid) { thumbsSaid = t; say({ cmd: "thumbs", list }); }
}

/* ---- the gallery */
function knob(name, at, lo, hi, words) {
  const turned = name === "See-through"; let v = at.slice(1).split("/").reduce((o, k) => o[k], S.cfg); if (turned) v = 100 - v;
  const out = el("output"), rail = el("div", { className: "rail" }, el("i")), show = () => { rail.style.setProperty("--v", (v - lo) / (hi - lo) * 100 + "%"); out.textContent = words ? words(v) : Math.round(v) + " %"; };
  const go = e => { const r = rail.getBoundingClientRect(); v = Math.round(lo + Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)) * (hi - lo)); show(); set(at, turned ? 100 - v : v); };
  rail.onpointerdown = e => { rail.setPointerCapture(e.pointerId); go(e); rail.onpointermove = go; }; rail.onpointerup = () => { rail.onpointermove = null; };
  show(); return el("div", { className: "knob" }, el("span", {}, name), out, rail);
}
let tab = "glass";
const LAYS = [["tiles", "Tiles", "width:96px;grid-template-columns:repeat(5,1fr)", 10], ["classic", "Classic", "width:118px;grid-template-columns:2.4fr repeat(4,1fr)", 15], ["spot", "Spotlight", "width:112px;bottom:26px;grid-template-columns:repeat(6,1fr)", 6], ["slim", "Slim", "width:54px;grid-template-columns:1fr", 5]];
function drawLooks() {
  const c = S.cfg, px = v => Math.round(v) + " px", st = c.start, chip = (w, sure, act) => el("button", { className: "chip" + (sure ? " sure" : ""), onclick: act }, w);
  const shut = el("button", { "aria-label": "Close", innerHTML: CROSS, onclick: () => close_(pops.looks) });
  const seg = el("div", { className: "seg" }, ...[["glass", "Looks"], ["color", "Color"], ["icons", "Icons"], ["start", "Start menu"], ["place", "Hide and place"]].map(([id, w]) => el("button", { className: id === tab ? "sure" : "", onclick: () => { tab = id; drawLooks(); } }, w)));
  const header = el("header", {}, el("h3", {}, "Customize"), seg, shut), row = (...k) => el("div", { className: "row" }, ...k), flag = (w, at, v) => chip(w, v, () => set(at, !v));
  if (tab === "color") $("#looks").replaceChildren(header, glassWheel({ colors: { ...c.glass }, solid: c.glass.solid, neon: c.glass.neon, set, keys: () => say({ cmd: "focus", v: true }), done: () => setTimeout(() => { if (pops.looks.open && !glassWheel.held) drawLooks(); }, 350) }));
  else if (tab === "icons") $("#looks").replaceChildren(header, el("div", { className: "knobs" }, knob("Icon size", "/shape/icon", 16, 80, px), knob("Distance between icons", "/shape/space", 0, 40, px), knob("Room at the ends", "/shape/ends", 0, 40, px), knob("Height of the bar", "/shape/tall", 40, 88, px), knob("Icons grow under the pointer", "/shape/grow", 0, 100), knob("Marks under open apps", "/shape/dots", 0, 8, v => v ? px(v) : "None"), knob("Size of the clock", "/shape/clock", 60, 160)),
    row(flag("Only the icons", "/shape/slim", c.shape.slim)));
  else if (tab === "start") $("#looks").replaceChildren(header, el("div", { className: "lays" }, ...LAYS.map(([id, name, css, n]) => { const p = el("p", {}, el("b")); p.style.cssText = css; for (let i = 0; i < n; i++) p.append(el("i")); return el("button", { className: "card" + (st.style === id ? " sure" : ""), onclick: () => set("/start/style", id) }, el("div", { className: "lay" }, p), name); })),
    el("div", { className: "knobs" }, knob("Icons in a row", "/start/cols", 3, 10, v => Math.round(v)), knob("Icon size", "/start/size", 28, 72, px), knob("Filled behind the writing", "/start/fill", 0, 100)),
    row(flag("Windows key opens it", "/start/key", st.key), flag("In the middle", "/start/middle", st.middle), flag("Names", "/start/names", st.names), flag("Most used", "/start/used", st.used), flag("Folders", "/start/places", st.places), flag("Power buttons", "/start/power", st.power), el("i", { className: "gap" }), chip("Open it", false, () => { close_(pops.looks); setTimeout(openStart, 120); }), chip("Use the one of Windows", !st.on, () => set("/start/on", !st.on))));
  else if (tab === "place") $("#looks").replaceChildren(header, row(el("span", {}, "Hide the bar"), chip("Keep it on the screen", c.stay, () => say({ cmd: "stay" })), chip("By itself, always", c.hide === "always", () => set("/hide", "always")), chip("When a window covers it", c.hide === "overlap", () => set("/hide", "overlap")), chip("Never", c.hide === "never", () => set("/hide", "never"))),
    el("div", { className: "knobs" }, knob("Opens this far from the bottom", "/reach", 2, 200, px), knob("Floats this high", "/gap", 0, 160, px), knob("Speed", "/pace", 0, 100), knob("Stays when the mouse leaves", "/linger", 0, 3000, v => (v / 1000).toFixed(1) + " s")),
    row(flag("Hide the Windows taskbar", "/alone", c.alone), flag("On every monitor", "/everywhere", c.everywhere), flag("Show in screenshots", "/shots", c.shots)));
  else {
  $("#looks").replaceChildren(header,
    el("div", { className: "cards" }, ...S.presets.map(p => el("button", { className: "card" + (p.id === c.preset ? " sure" : ""), title: "", onclick: () => say({ cmd: "look", id: p.id }) }, glassSample(p), p.name))),
    el("div", { className: "knobs" }, knob("See-through", "/glass/solid", 0, 100), knob("Blur", "/glass/blur", 0, 100), knob("Bent edge", "/glass/bend", 0, 100), knob("Light on the rim", "/glass/rim", 0, 100), knob("Rainbow in the edge", "/glass/prism", 0, 100), knob("Roundness", "/shape/round", 0, 100)),
    el("div", { className: "row" }, chip("Pick a color…", false, () => { tab = "color"; drawLooks(); }), el("i", { className: "gap" }), chip("Three drops", c.shape.split, () => set("/shape/split", !c.shape.split)), chip("Full width", c.shape.wide, () => set("/shape/wide", !c.shape.wide))));
  }
  if (c.worn) {
    // A sync preset has its look on. Changes land there, until it is said what they are for.
    const n = c.worn.name, keep = v => () => say({ cmd: "keep", for: v }); header.after(row(...(c.worn.changed ? [el("span", {}, `Changed while ${n} is on. What is it for?`), chip("For " + n, false, keep("preset")), chip("My own look", false, keep("own")), chip("Only this once", false, keep("once"))] : [el("span", {}, c.worn.takes ? `What you change here is saved into ${n}.` : `${n} has its look on. Yours comes back when it ends.`)])));
  }
  if (pops.looks.open) { pops.looks.w = $("#looks").offsetWidth; pops.looks.h = $("#looks").offsetHeight; }
}
function openLooks(which) { if (typeof which === "string") tab = which; shutStart(); shutPanel(); close_(pops.menu); hidePeek(); close_(pops.tip); drawLooks(); open_(pops.looks, innerWidth / 2); }

/* ---- clock, volume, network */
const time = new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit" }), date = new Intl.DateTimeFormat(undefined, { weekday: "short", day: "numeric", month: "short" });
function tick() { const n = new Date(), a = time.format(n), b = date.format(n), c = $("#clock"); if (c.firstChild.textContent !== a) { c.firstChild.textContent = a; wake(); } if (c.lastChild.textContent !== b) { c.lastChild.textContent = b; wake(); } setTimeout(tick, 1000 - n.getMilliseconds() + 20); }
function drawSense() {
  const s = S.sense; if (!s) return;
  $("#vol").innerHTML = '<path d="M7 19v10h7l10 8V11l-10 8z"/>' + (s.mute || !s.volume ? '<path d="M32 19l9 10M41 19l-9 10"/>' : '<path d="M31 18a9 9 0 0 1 0 12"/>' + (s.volume > 45 ? '<path d="M36 12a17 17 0 0 1 0 24"/>' : ""));
  const o = n => s.bars >= n ? 1 : .3;
  $("#net").innerHTML = s.net === "wire" ? '<rect x="8" y="9" width="32" height="22" rx="3"/><path d="M24 31v8M15 39h18"/>' : s.net === "wifi" ? `<path d="M6 19a26 26 0 0 1 36 0" opacity="${o(4)}"/><path d="M13 27a16 16 0 0 1 22 0" opacity="${o(2)}"/><circle cx="24" cy="36" r="2.4" fill="currentColor"/>` : '<circle cx="24" cy="24" r="16"/><path d="M13 13l22 22"/>';
  if (tip === "volume") $("#tip span").textContent = volumeWords();
}
const volumeWords = () => S.sense.mute ? "Muted" : "Volume " + Math.round(S.sense.volume) + " %";

/* ---- one picture after the other, as long as something moves */
function frame(t) {
  // The clock may tick before the settings are here.
  if (!S.cfg) { running = false; return; }
  const dt = Math.min(.05, Math.max(.001, (t - last) / 1000)); last = t; let moves = false;
  const c = S.cfg, tall = c.shape.tall, list = [...$("#apps").children].map(e => items.get(e.dataset.key)).filter(Boolean);
  // Too many programs for this monitor: everything a little smaller.
  const rest = $("#left").offsetWidth + $("#right").offsetWidth + 60, size = Math.min(c.shape.icon, tall - 6), fit = Math.min(1, Math.max(.4, (innerWidth - rest) / Math.max(1, list.length * (size + c.shape.space))));
  const pic = Math.round(size * fit), step = pic + c.shape.space * fit; document.documentElement.style.setProperty("--pic", pic + "px");
  const box = $("#bar").getBoundingClientRect(), apps = $("#apps").getBoundingClientRect(), mid = (apps.left + apps.right) / 2, from = mid - list.length * step / 2;
  const grow = c.shape.grow / 100, near = mouse && !drag && !pops.looks.open && mouse.y > box.top - 6 && grow > 0;
  list.forEach((it, i) => {
    const d = near ? Math.abs(mouse.x - (from + (i + .5) * step)) / (step * 2.5) : 1; it.size.to = d < 1 && mouse.x > apps.left - 20 && mouse.x < apps.right + 20 ? 1 + grow * .9 * (Math.cos(d * Math.PI) + 1) / 2 : 1;
    if (it.starts) { if (t - it.starts > 5000) it.starts = 0; else if (!it.hop.v && !it.hop.x) kick(it, 13); }
    for (const s of [it.size, it.here, it.hop, it.slide]) moves = s.step(dt) || moves;
    if (it.hop.x < 0) { it.hop.x = 0; it.hop.v *= -.45; if (Math.abs(it.hop.v) < 12) it.hop.v = 0; }
    const k = Math.max(0, it.here.x); it.e.style.width = step * it.size.x * k + "px";
    it.e.style.transform = it.slide.x ? `translateX(${it.slide.x}px)` : ""; it.e.style.opacity = Math.min(1, k);
    it.pic.style.transform = `translateY(${-it.hop.x}px) scale(${it.size.x * (.4 + .6 * k)})`;
    if (it.gone && k < .01) { it.e.remove(); items.delete(it.key); moves = true; }
  });
  if (roundness.x < 0) roundness.x = c.shape.round; roundness.to = c.shape.round; moves = roundness.step(dt) || moves;
  const pieces = [], solid = [], bar = $("#bar").getBoundingClientRect(), r = bar.height / 2 * Math.max(0, Math.min(100, roundness.x)) / 100, put = (b, k = {}) => pieces.push({ x: b.left, y: b.top, w: b.width, h: b.height, r, a: 1, bar: true, ...k });
  if (c.shape.split) for (const id of ["#left", "#apps", "#right"]) { const b = $(id).getBoundingClientRect(); if (b.width > 4) put(b); } else put(bar);
  if (mouse && grow) solid.push({ x: apps.left, y: bar.top - pic * grow * .9, w: apps.width, h: pic * grow * .9 });
  solid.push({ x: bar.left, y: bar.top - 4, w: bar.width, h: bar.height + 8 });
  let busy = !!drag;
  if (t < still) moves = true;
  for (const p of Object.values(pops)) {
    moves = p.grow.step(dt) || moves; const k = p.grow.x; p.e.style.opacity = Math.max(0, Math.min(1, (k - .35) * 1.9)); if (k <= .01 && !p.open) { p.e.style.transform = "translateY(-9999px)"; continue; }
    // It comes out of the bar like a drop and stays above the button it belongs to.
    if (p.tall) { moves = p.tall.step(dt) || moves; p.e.style.height = p.tall.x + "px"; }
    const w = p.w, h = p.tall ? p.tall.x : p.h, x = Math.max(10, Math.min(innerWidth - w - 10, p.flush ? bar.left : p.tall ? Math.min(p.at - w / 2, Math.max(bar.right, p.at + 60) - w) : p.at - w / 2)), lift = p === pops.tip ? pic * grow * .62 : 0, y = bar.top - p.gap - lift - h, ox = Math.min(Math.max(p.at - x, 24), w - 24);
    p.e.style.transformOrigin = `${ox}px 100%`; const sx = .25 + .75 * k, sy = Math.max(.05, k), sink = (1 - k) * (p.gap + lift + 6);
    p.e.style.transform = `translate(${x}px,${y + sink}px) scale(${sx},${sy})`;
    pieces.push({ x: x + ox * (1 - sx), y: y + sink + h * (1 - sy), w: w * sx, h: h * sy, r: p === pops.tip ? h / 2 : 12 + 18 * Math.max(0, roundness.x) / 100, a: Math.max(0, Math.min(1, k * 2.2)), bar: false, fill: p.fill * Math.max(0, Math.min(1, k)) });
    if (p === pops.peek && p.open) solid.push({ x, y: y + h - 2, w, h: p.gap + 4 });
    if (p.open && p !== pops.tip) busy = true;
  }
  const s = JSON.stringify([pieces, solid, busy]); if (s !== said) { said = s; say({ cmd: "pieces", list: pieces, solid, busy }); moves = true; }
  thumbs();
  if (moves) requestAnimationFrame(frame); else running = false;
}

/* ---- the mouse */
addEventListener("pointermove", e => {
  mouse = { x: e.clientX, y: e.clientY }; wake();
  if (drag && drag.it.data.pinned && (drag.moved || Math.abs(e.clientX - drag.x) > 7)) {
    if (!drag.moved) { drag.moved = true; drag.it.e.classList.add("drag"); close_(pops.tip); hidePeek(); }
    const box = $("#apps"), mine = drag.it, r = mine.e, x = e.clientX - drag.x;
    mine.slide.x = mine.slide.to = x; mine.slide.v = 0;
    const next = r.nextSibling, before = r.previousSibling, w = r.offsetWidth, swap = (o, to) => { const it = items.get(o.dataset.key); if (!it || !it.data.pinned) return false; box.insertBefore(r, to); it.slide.x = o === next ? w : -w; it.slide.to = 0; drag.x += o === next ? w : -w; mine.slide.x = mine.slide.to = e.clientX - drag.x; return true; };
    if (next && x > w * .55) swap(next, next.nextSibling); else if (before && x < -w * .55) swap(before, before);
  }
  const a = e.target.closest ? e.target.closest(".app") : null, it = a && items.get(a.dataset.key), t = e.target.closest ? e.target.closest(".tool") : null;
  const key = it || t || (e.target.closest && e.target.closest("#peek") ? over : null);
  if (key !== over) { over = key; clearTimeout(peek.timer);
    if (it && !drag) { const go = () => { if (over !== it) return; it.data.wins.length ? showPeek(it) : (hidePeek(), tipFor(it, it.data.name, middle(it.e))); };
      if (peek.open) go(); else { tipFor(it, it.data.name, middle(it.e)); if (it.data.wins.length) peek.timer = setTimeout(go, 420); } }
    else if (t) { hidePeek(); const w = { start: "Start", search: "Search", tray: "Icons of running programs", quick: S.sense ? volumeWords() : "", stay: (S.cfg.stay ? "Let the bar hide again" : "Keep the bar on the screen") + (S.cfg.stay_key ? "  (" + S.cfg.stay_key.split("+").join(" + ") + ")" : ""), clock: new Intl.DateTimeFormat(undefined, { dateStyle: "full" }).format(new Date()) }[t.id]; if (w) { tipFor(t, w, middle(t)); if (t.id === "quick") tip = "volume"; } }
    else { close_(pops.tip); tip = null; peek.timer = setTimeout(() => { if (!over) hidePeek(); }, 220); } }
});
addEventListener("pointerup", () => { if (!drag) return; const d = drag; setTimeout(() => { drag = null; wake(); }, 0); if (d.moved) { d.it.slide.to = 0; d.it.e.classList.remove("drag"); say({ cmd: "order", keys: [...$("#apps").children].map(e => e.dataset.key) }); } });
document.documentElement.addEventListener("pointerleave", () => { mouse = null; over = null; tip = null; close_(pops.tip); clearTimeout(peek.timer); peek.timer = setTimeout(hidePeek, 260); wake(); });
addEventListener("pointerdown", e => { const out = (p, id) => p.open && !e.target.closest(id); if (out(pops.menu, "#menu")) close_(pops.menu); if (out(pops.looks, "#looks") && !e.target.closest("#menu")) close_(pops.looks); }, true);
addEventListener("contextmenu", e => { e.preventDefault(); if (!e.target.closest(".app") && e.target.closest("#bar")) barMenu(e.clientX); });
addEventListener("wheel", e => { if (e.target.closest("#bar")) { say({ cmd: "volume", by: e.deltaY < 0 ? 2 : -2 }); if (S.sense) { tip = "volume"; hidePeek(); tipFor("volume", volumeWords(), middle($("#quick").offsetWidth ? $("#quick") : $("#bar"))); } } }, { passive: true });
// One click and the bar stays, another one and it hides as it is set.
const stayWords = on => on ? "Stays on the screen" : S.cfg.hide === "overlap" ? "Hides again when a window covers it" : "Hides by itself again";
$("#stay").onclick = () => say({ cmd: "stay" });
function stays(on) { const b = $("#stay"); if (!b.offsetWidth) return; tipFor("stays", stayWords(on), middle(b)); setTimeout(() => { if (tip === "stays") close_(pops.tip); }, 2400); }
$("#quick").onauxclick = e => { if (e.button === 1) say({ cmd: "volume", mute: true }); };
addEventListener("resize", wake);

/* ---- what the program tells */
window.chrome.webview.addEventListener("message", e => {
  const m = e.data; Object.assign(S.icons, m.icons || {});
  for (const k of ["presets", "sense", "apps"]) if (k in m) S[k] = m[k];
  if (m.ink) ["#left", "body", "#right"].forEach((q, i) => { const c = $(q).classList; c.toggle("day", m.ink[i]); c.toggle("night", !m.ink[i]); });
  if (m.cfg) { S.cfg = m.cfg; still = performance.now() + 700; const s = S.cfg.shape, b = document.body.classList; b.toggle("wide", s.wide); b.toggle("split", s.split); b.toggle("slim", s.slim); b.toggle("both", !S.cfg.alone); for (const [k, v] of [["tall", s.tall + "px"], ["ends", s.ends + "px"], ["dots", s.dots + "px"], ["clock", s.clock / 100]]) document.documentElement.style.setProperty("--" + k, v); $("#bar").style.bottom = S.cfg.gap + "px"; if (pops.looks.open && !document.querySelector(".rail:active") && !glassWheel.held) drawLooks(); }
  if (!S.cfg) return;
  if (m.apps) { for (const k of Object.keys(S.icons)) if (!S.apps.some(a => a.key === k)) delete S.icons[k]; drawApps(); }
  if (m.sense) drawSense(); wake();
  // For tests: what is to be open is said in words.
  if (m.cannot) cannotEnd(m.cannot);
  if (m.cfg) { const b = $("#stay"); b.setAttribute("aria-pressed", !!m.cfg.stay); b.hidden = m.cfg.hide === "never"; }
  if ("stays" in m) stays(m.stays);
  if (m.test && !/^(press|demo) /.test(m.test)) { shutPanel(); close_(pops.menu); close_(pops.looks); hidePeek(); }
  if (m.test === "where") say({ cmd: "wrong", what: JSON.stringify({ open: Object.entries(pops).filter(([, p]) => p.open).map(([k]) => k).join(), drag: !!drag, sel: ($("#begin .tile.sel") || {}).innerText || "", w: innerWidth, h: innerHeight, start: Math.round(middle($("#start"))), y: $("#bar").getBoundingClientRect().top + 24, apps: Object.fromEntries([...items.values()].map(i => [i.key, Math.round(middle(i.e))])) }) });
  if (m.test === "looks") openLooks(); if (m.test && m.test.startsWith("looks ")) openLooks(m.test.slice(6)); if (m.test === "menu") appMenu([...items.values()].find(i => i.data.wins.length) || [...items.values()][0]); if (m.test === "peek") { const i = [...items.values()].find(i => i.data.wins.some(w => !w[2])); if (i) showPeek(i); } if (m.test === "mouse") { mouse = { x: middle($("#apps")), y: $("#bar").getBoundingClientRect().top + 20 }; wake(); }
});
tick();
