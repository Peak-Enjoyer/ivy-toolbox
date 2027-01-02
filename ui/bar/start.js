
/* ======== the Start menu. It hangs on the same springs and the same glass as everything else. */
pops.begin = pop("#begin", .58, 12, 270, 22);
S.begin = { pins: [], best: [] }; S.all = null; S.pages = []; S.places = []; S.pics = {}; S.files = null;
const asked = new Set(); let text = "", listing = false, sel = 0, armed = "", wanted = [], eyes = null, held = null;
const ICO = {
  docs: '<path d="M13 6h15l9 9v27H13zM28 6v9h9M19 25h12M19 33h12"/>', downloads: '<path d="M24 7v23M14 21l10 10 10-10M9 40h30"/>', pictures: '<rect x="6" y="9" width="36" height="30" rx="4"/><path d="M7 34l11-11 8 8 5-5 10 10"/><circle cx="31" cy="18" r="3"/>', music: '<path d="M18 36V11l21-4v25"/><circle cx="12.500" cy="36" r="5.500"/><circle cx="33.500" cy="32" r="5.500"/>',
  settings: '<circle cx="24" cy="24" r="6.500"/><path d="M24 5v7M24 36v7M5 24h7M36 24h7M10.600 10.600l5 5M32.400 32.400l5 5M37.400 10.600l-5 5M15.600 32.400l-5 5"/>', lock: '<rect x="10" y="21" width="28" height="20" rx="4"/><path d="M16 21v-6a8 8 0 0 1 16 0v6"/>', sleep: '<path d="M38 29A16 16 0 0 1 19 10a16 16 0 1 0 19 19z"/>', restart: '<path d="M39 24a15 15 0 1 1-5-11M35 5v9h-9"/>', off: '<path d="M24 6v16M14 12a16 16 0 1 0 20 0"/>',
  open: '<path d="M19 9H9v30h30V29M27 8h13v13M39 9L22 26"/>', window: '<rect x="6" y="12" width="28" height="26" rx="4"/><path d="M14 6h24a4 4 0 0 1 4 4v22M20 19v12M14 25h12"/>', admin: '<path d="M24 5l15 5v12c0 10-6 17-15 21C15 39 9 32 9 22V10z"/><path d="M17 23l5 5 9-10"/>', folder: '<path d="M5 13a3 3 0 0 1 3-3h10l5 5h17a3 3 0 0 1 3 3v18a3 3 0 0 1-3 3H8a3 3 0 0 1-3-3z"/>', pin: '<path d="M17 7h14l-2 13 7 7H12l7-7zM24 27v15"/>', unpin: '<path d="M17 7h14l-2 13 7 7H12l7-7zM24 27v15M7 7l34 34"/>', front: '<path d="M9 9v30M41 24H17M26 14L16 24l10 10"/>', store: '<path d="M9 16h30l-3 25H12zM17 16v-3a7 7 0 0 1 14 0v3"/>', star: '<path d="M24 6l5.500 12 13 1.500-9.600 8.800L35.500 41 24 34.500 12.500 41l2.600-12.700L5.500 19.500l13-1.500z"/>', bin: '<path d="M8 13h32M19 13V8h10v5M12 13l2 28h20l2-28M20 20v14M28 20v14"/>', hide: '<path d="M5 24s7-12 19-12 19 12 19 12-7 12-19 12S5 24 5 24zM8 8l32 32"/>', copy: '<rect x="15" y="15" width="25" height="27" rx="4"/><path d="M33 15V10a4 4 0 0 0-4-4H12a4 4 0 0 0-4 4v19a4 4 0 0 0 4 4h3"/>', info: '<circle cx="24" cy="24" r="18"/><path d="M24 22v12M24 14v.500"/>', file: '<path d="M12 5h17l9 9v29H12zM28 5v10h10"/>',
 look: '<path d="M24 5c9 11 13 17 13 23a13 13 0 0 1-26 0c0-6 4-12 13-23z"/>', find: '<circle cx="21" cy="21" r="12"/><path d="M30 30L40 40"/>',
};
const ico = n => `<svg viewBox="0 0 48 48" aria-hidden="true">${ICO[n]}</svg>`;
const begin = () => S.cfg.start;
// What is switched on gets the liveliest color of the look: lighter on dark glass, deeper on light glass, so it always
// stands out from what is behind it. Looks without a color use the color of the writing.
function accent(g) {
  const rgb = h => { const n = parseInt(h.slice(1), 16); return [n >> 16, n >> 8 & 255, n & 255]; }, life = c => Math.max(...c) - Math.min(...c), light = c => c[0] * .3 + c[1] * .59 + c[2] * .11;
  const c = [g.tint, g.tint2, ...(g.neon > 10 ? [g.neon_color] : [])].map(rgb).reduce((a, b) => life(b) > life(a) * 1.15 ? b : a), put = (k, v) => v ? document.body.style.setProperty(k, v) : document.body.style.removeProperty(k);
  const to = (c, goal, white) => { let n = c; for (let k = 0; k < 20 && (white ? light(n) < goal : light(n) > goal); k++) n = n.map(v => v + ((white ? 255 : 0) - v) * .07); return n; };
  for (const [name, ink, n] of [["--on1", "--ink1", to(c, 104, true)], ["--on2", "--ink2b", to(c, 150, false)]]) { put(name, life(c) > 40 && `rgb(${n.map(Math.round)})`); put(ink, life(c) > 40 && (light(n) > 150 ? "#12141b" : "#fff")); }
}

// Small portions, and only what can be seen.
function want(key) { if (asked.has(key) || S.pics[key] !== undefined) return; asked.add(key); if (!wanted.length) setTimeout(() => { for (let i = 0; i < wanted.length; i += 12) say({ cmd: "pics", keys: wanted.slice(i, i + 12) }); wanted = []; }, 0); wanted.push(key); }
function face(key, name) { const src = S.pics[key] || S.icons[key]; if (src) return el("img", { src, alt: "", draggable: false }); return el("i", {}, (name || "?").slice(0, 1).toUpperCase()); }
function tile(key, name, n, more = {}) {
  const f = el("div", { className: "face" }); if (more.svg) f.innerHTML = ico(more.svg); else { f.append(face(key, name)); if (!S.icons[key]) eyes ? eyes.observe(f) : want(key); }
  const t = el("button", { className: "tile", "data-key": key, onclick: () => { if (held && held.moved) return; (more.act || (() => say({ cmd: "go", key, name })))(); shutStart(true); } }, f, el("span", {}, name.replace(/([a-z])([A-Z])/g, "$1\u200b$2"))); t.style.setProperty("--n", Math.min(n, 26)); t.dataset.name = name;
  if (more.small) t.append(el("small", {}, more.small)); if (!more.svg) t.oncontextmenu = e => { e.preventDefault(); e.stopPropagation(); tileMenu(e, key, name); };
  if (more.pin) t.onpointerdown = e => { if (e.button === 0) held = { t, x: e.clientX, y: e.clientY, moved: false }; };
  return t;
}
/* The menu of a right click. What an app offers the program has to look up first, which takes the blink of an eye. */
let asking = null;
const point = e => { const b = $("#begin").getBoundingClientRect(); return [e.clientX - b.left, e.clientY - b.top]; };
function shutCtx() { const c = $("#begin .ctx"); if (c) c.remove(); if (asking) clearTimeout(asking.wait); asking = null; }
function ctx([x, y], ...kids) {
  const box = $("#begin"), old = $("#begin .ctx"); if (old) old.remove(); const c = el("div", { className: "ctx", role: "menu" }, ...kids); c.onclick = e => e.stopPropagation(); c.oncontextmenu = e => { e.preventDefault(); e.stopPropagation(); };
  c.style.maxHeight = box.clientHeight - 20 + "px"; box.append(c); c.style.left = Math.max(10, Math.min(x, box.clientWidth - c.offsetWidth - 10)) + "px"; c.style.top = Math.max(10, Math.min(y, box.clientHeight - c.offsetHeight - 10)) + "px"; return c;
}
const pick = (icon, words, act, more = "") => el("button", { className: more, role: "menuitem", onclick: () => { shutCtx(); act(); } }, el("i", { innerHTML: ico(icon) }), el("span", {}, words));
// Groups with a line between them, without the empty ones.
const groups = (...all) => all.map(g => g.filter(Boolean)).filter(g => g.length).flatMap((g, i) => i ? [el("hr"), ...g] : g);
function tileMenu(e, key, name) { shutCtx(); const at = point(e); asking = { key, name, at, wait: setTimeout(() => drawMenu({ key }), 900) }; say({ cmd: "offers", key }); }
function drawMenu(o) {
  if (!asking || asking.key !== o.key || asking.sure) return; clearTimeout(asking.wait); const { key, name, at } = asking, pins = S.begin.pins, place = pins.findIndex(p => p[0] === key), inBar = S.apps.some(a => a.key === key && a.pinned), act = (what, shut = true) => () => { say({ cmd: "act", key, what }); if (shut) shutStart(true); };
  const recent = (o.recent || []).map(([path, n]) => pick("file", n, () => { say({ cmd: "file", at: path, what: "open" }); shutStart(true); }));
  ctx(at, ...groups(
    [pick("open", "Open", () => { say({ cmd: "go", key, name }); shutStart(true); }), o.window && pick("window", "Open new window", act("window")), o.admin && pick("admin", "Run as administrator", act("admin")), o.folder && pick("folder", "Open file location", act("folder"))],
    recent.length ? [el("h5", {}, "Recent"), ...recent] : [],
    [pick(place < 0 ? "pin" : "unpin", place < 0 ? "Pin to Start" : "Unpin from Start", () => say({ cmd: "start_pin", key, name })), place > 0 && pick("front", "Move to front", () => say({ cmd: "start_first", key })), inBar ? pick("unpin", "Unpin from the bar", () => say({ cmd: "pin", key, name })) : pick("pin", "Pin to the bar", () => say({ cmd: "bar_pin", key, name })), S.begin.best.some(b => b[0] === key) && pick("hide", "Don’t show under most used", () => say({ cmd: "forget", key }))],
    [o.settings && pick("settings", "App settings", act("settings")), o.store && pick("store", "Show in the Store", act("store")), o.store && pick("star", "Rate and review", act("review"))],
    [o.remove ? el("button", { className: "bad", role: "menuitem", onclick: () => sureRemove(o) }, el("i", { innerHTML: ico("bin") }), el("span", {}, "Uninstall…")) : o.list && pick("bin", "Uninstall…", () => { say({ cmd: "go", key: "ms-settings:appsfeatures" }); shutStart(true); }, "bad")]));
}
// Nothing is uninstalled before this was answered, and it says the very name Windows has for it.
function sureRemove(o) {
  asking.sure = true; const { at, key } = asking;
  ctx(at, el("div", { className: "ask" }, el("b", {}, `Uninstall “${o.remove}”?`), el("p", {}, o.clean ? "It is taken off this PC together with its settings." : key.startsWith("steam:") || key.startsWith("com.epic") ? "The launcher of the game opens and does it." : "Its own uninstaller opens and does it."),
    el("div", {}, el("button", { className: "yes", onclick: () => { say({ cmd: "remove", key }); if (!o.clean) { shutCtx(); return shutStart(true); } ctx(at, el("div", { className: "ask" }, el("b", {}, `Uninstalling “${o.remove}”…`), el("p", {}, "This takes a moment."))); } }, "Uninstall"), el("button", { onclick: shutCtx }, "Cancel"))));
}
function removed(r) {
  if (!asking || asking.key !== r.key || !asking.sure) return; const { at, name, key } = asking;
  if (r.gone) { S.all = (S.all || []).filter(a => a[0] !== key); if (S.begin.pins.some(p => p[0] === key)) say({ cmd: "start_pin", key, name }); say({ cmd: "forget", key }); drawStart(true); }
  ctx(at, el("div", { className: "ask" }, el("b", {}, r.gone ? `“${name}” is uninstalled.` : "That did not work."), r.gone ? "" : el("p", {}, r.said), el("div", {}, el("button", { onclick: shutCtx }, "OK"))));
}
function copyText(t) { const a = el("textarea", { value: t }); a.style.cssText = "position:fixed;opacity:0"; document.body.append(a); a.select(); document.execCommand("copy"); a.remove(); $("#seek").focus(); }
function fileMenu(e, path, dir) {
  shutCtx(); const act = what => () => { say({ cmd: "file", at: path, what }); shutStart(true); };
  ctx(point(e), ...groups([pick("open", "Open", act("open")), !dir && pick("window", "Open with…", act("with")), /\.(exe|bat|cmd|msi)$/i.test(path) && pick("admin", "Run as administrator", act("admin")), pick("folder", "Open file location", act("folder"))], [pick("copy", "Copy path", () => copyText(path)), pick("info", "Properties", act("props"))]));
}
// The better the words fit the higher, and what is used often a little more.
const clear = s => s.normalize("NFD").replace(/\p{M}/gu, "").replace(/[’`]/g, "'").toLowerCase();
function fits(q, name, words) {
  const n = clear(name), at = n.indexOf(q), w = words ? words.split(" ") : []; let s = 0;
  if (n === q) s = 130; else if (at === 0) s = 100; else if (at > 0) s = /[\s\-_.(]/.test(n[at - 1]) ? 84 : 58; else if (words && (w.includes(q) || (" " + words + " ").includes(` ${q} `))) s = 92; else if (words && (" " + words).includes(" " + q)) s = q.length > 1 ? 70 : 30;
  else if (q.length > 1 && name.split(/[\s\-_]+|(?<=[a-z])(?=[A-Z])/).map(w => (w[0] || "").toLowerCase()).join("").startsWith(q)) s = 62;
  // Several words in any order, each at the start of one: "manager task".
  else if (q.includes(" ") && q.split(/\s+/).every(t => (" " + n.replace(/[\-_.(]/g, " ") + " " + (words || "")).includes(" " + t))) s = 52;
  // A letter left out or swallowed: only close together and from the start of a word, because Enter opens the first one.
  else if (q.length > 2) for (const m of n.matchAll(/(?:^|[\s\-_.(])(\S)/g)) { let i = 0, k = m.index + m[0].length - 1; const from = k; for (; k < n.length && i < q.length && k - from < q.length + 2; k++) if (n[k] === q[i]) i++; if (i === q.length) { s = 24; break; } }
  return s && s - n.length * .12;
}
function found(q) {
  q = clear(q).replace(/\.(exe|lnk|msc|cpl)$/, "").replace(/\s+/g, " ");
  const list = [], best = new Map(S.begin.best.map((b, i) => [b[0], 14 - i])), seen = new Set();
  for (const [key, name, words] of [...S.begin.pins, ...(S.all || [])]) { const s = fits(q, name, words); if (s && !seen.has(name)) { seen.add(name); list.push([s + 6 + (best.get(key) || 0), key, name]); } }
  for (const [name, words, key] of S.pages) { const s = fits(q, name, words); if (s && !seen.has(name)) list.push([s, key, name, "settings"]); }
  return list.sort((a, b) => b[0] - a[0]).slice(0, 24);
}
const rows = (...kids) => el("div", { className: "rows" }, ...kids), grid = (...kids) => el("div", { className: "tiles" }, ...kids);
// Files by name come a moment later. Until then those of the last word stay, if they still fit.
let seekWait = 0;
function seekFiles() { clearTimeout(seekWait); const q = text.trim(); if (q.length < 2) { S.files = null; return; } seekWait = setTimeout(() => say({ cmd: "seek", words: q }), 110); }
function files(q) { if (!S.files || q.length < 2) return []; const w = q.split(/\s+/); return S.files.list.filter(f => S.files.q.toLowerCase() === q || w.every(x => f[1].toLowerCase().includes(x))); }
function fileRow([path, name, where, dir], n) { const t = tile(path, name, n, { small: where, act: () => say({ cmd: "file", at: path, what: "open" }) }); t.title = path; t.classList.add("file"); t.oncontextmenu = e => { e.preventDefault(); e.stopPropagation(); fileMenu(e, path, dir); }; return t; }
const byLetter = () => { const out = []; let l = ""; (S.all || []).filter(a => !a[3]).forEach(([key, name], i) => { const f = clear(name)[0] || "#", c = /[a-z]/.test(f) ? f.toUpperCase() : "#"; if (c !== l) { l = c; out.push(el("div", { className: "letter" }, c)); } out.push(tile(key, name, i)); }); return out; };

function drawStart(still) {
  const c = begin(), box = $("#begin"), q = text.trim().toLowerCase(), style = c.style, slim = style === "slim"; if (eyes) eyes.disconnect();
  box.className = `pop ${pops.begin.open ? "open" : ""} ${c.names || slim ? "" : "nonames"} ${q ? "searching" : ""} ${still ? "still" : ""}`;
  box.style.setProperty("--cols", c.cols); box.style.setProperty("--face", c.size + "px");
  let seek = $("#seek"); if (!seek) { seek = el("input", { id: "seek", type: "text", placeholder: "Search apps, files and settings", spellcheck: false, autocomplete: "off", "aria-label": "Search" }); seek.oninput = () => { text = seek.value; sel = 0; shutCtx(); seekFiles(); drawStart(true); }; }
  const glass = el("div", { innerHTML: ico("find"), className: "glass" }), body = el("div", { className: "body" }); let main = body;
  eyes = new IntersectionObserver(list => { for (const e of list) if (e.isIntersecting) { eyes.unobserve(e.target); want(e.target.parentNode.dataset.key); } }, { root: body, rootMargin: "160px" });
  const head = (w, more, act) => el("h4", {}, el("span", {}, w), ...(more ? [el("button", { onclick: act }, more)] : [])), pins = () => S.begin.pins.map(([k, n], i) => tile(k, n, i, { pin: true }));
  const best = S.begin.best.filter(b => !S.begin.pins.some(p => p[0] === b[0])).slice(0, c.cols), turn = v => () => { listing = v; drawStart(); };
  if (q) {
    const list = found(q).slice(0, q.length > 1 ? 9 : 24), names = new Set(list.map(l => l[2].toLowerCase())), docs = files(q).filter(f => !(/\.(lnk|url)$/i.test(f[1]) && names.has(f[1].replace(/\.\w+$/, "").toLowerCase()))); sel = Math.max(0, Math.min(sel, list.length + docs.length));
    body.append(rows(...list.map(([, key, name, page], i) => tile(key, name, i, { svg: page, small: page ? "Settings" : "" }))), ...(docs.length ? [head("Files and folders"), rows(...docs.map((f, i) => fileRow(f, list.length + i)))] : []), rows(tile("", `Search the File Explorer for “${text.trim()}”`, list.length + docs.length, { svg: "find", act: () => say({ cmd: "files", words: text }) })));
  } else if (style === "classic") {
    const left = el("div", { className: "body" }, rows(...byLetter())); const right = el("div", { className: "body" }, head("Pinned"), grid(...pins()), ...(c.used && best.length ? [head("Most used"), grid(...best.map(([k, n], i) => tile(k, n, i + 8)))] : [])); main = el("div", { className: "split" }, el("div", {}, left), el("div", {}, right)); eyes.disconnect(); eyes = null;
    (S.begin.pins.concat(best)).forEach(p => want(p[0])); left.onscroll = () => peekRows(left); requestAnimationFrame(() => peekRows(left));
  } else if (listing) body.append(head("All apps", "Back", turn(false)), rows(...byLetter()));
  else if (slim) body.append(rows(...pins(), ...(c.used ? best.map(([k, n], i) => tile(k, n, i + 8)) : [])), head("", "All apps", turn(true)));
  else body.append(head(style === "spot" ? "" : "Pinned", "All apps", turn(true)), grid(...pins()), ...(c.used && best.length ? [head("Most used"), grid(...best.map(([k, n], i) => tile(k, n, i + 10)))] : []));
  const em = el("em"), foot = el("div", { className: "foot" }), small = (id, name, act) => { const b = el("button", { innerHTML: ico(id), "aria-label": name, onclick: () => act(b, em) }); b.onpointerenter = () => { em.textContent = armed === id ? em.textContent : name; }; b.onpointerleave = () => { if (armed !== id) em.textContent = ""; }; return b; };
  if (c.places) foot.append(...S.places.map(([id, name]) => small(id, name, () => { say({ cmd: "go", key: id }); shutStart(true); })));
  foot.append(small("look", "Change the looks", () => { shutStart(); openLooks("start"); }), em);
  const sure = (id, words) => (b, em) => { if (armed !== id) { armed = id; b.classList.add("arm"); em.textContent = words; setTimeout(() => { if (armed === id) { armed = ""; b.classList.remove("arm"); em.textContent = ""; } }, 3500); return; } armed = ""; say({ cmd: "power", what: id }); };
  if (c.power) foot.append(small("lock", "Lock", () => { say({ cmd: "power", what: "lock" }); shutStart(); }), small("sleep", "Sleep", () => { say({ cmd: "power", what: "sleep" }); shutStart(); }), small("restart", "Restart", sure("restart", "Click again to restart")), small("off", "Shut down", sure("off", "Click again to shut down")));
  const typing = document.activeElement === seek, keep = box.querySelector(".body"), y = still && keep ? keep.scrollTop : 0;
  if (box.firstChild !== seek) box.replaceChildren(seek, glass, main, foot); else { while (box.children.length > 1) box.lastChild.remove(); box.append(glass, main, foot); }
  if (typing) seek.focus(); if (!q) body.scrollTop = y; choose();
}
// The long list of the classic layout: pictures only for the lines that can be seen.
function peekRows(list) { const b = list.getBoundingClientRect(); for (const t of list.querySelectorAll(".tile")) { const r = t.getBoundingClientRect(); if (r.bottom > b.top - 200 && r.top < b.bottom + 300) want(t.dataset.key); } }
function choose() { const q = text.trim(), list = [...document.querySelectorAll("#begin .tile")]; list.forEach((t, i) => t.classList.toggle("sel", (!!q || sel > 0) && i === (q ? sel : sel - 1))); const t = $("#begin .tile.sel"); if (t) t.scrollIntoView({ block: "nearest" }); }

function sizeStart() {
  const c = begin(), e = $("#begin"), cell = Math.max(c.size + (c.names ? 54 : 22), 62), room = Math.max(280, $("#bar").getBoundingClientRect().top - pops.begin.gap - 14), lines = Math.ceil(Math.max(1, S.begin.pins.length) / c.cols) + (c.used && S.begin.best.length ? 1.4 : 0), line9 = c.size + (c.names ? 58 : 22);
  const w = c.style === "slim" ? 318 : c.style === "classic" ? c.cols * cell + 330 : c.cols * cell + 40, h = c.style === "slim" || c.style === "classic" ? 620 : c.style === "spot" ? 168 + line9 * Math.min(2, lines) : 190 + Math.min(4.4, Math.max(2, lines)) * line9;
  e.style.width = Math.min(innerWidth - 24, w) + "px"; e.style.height = Math.min(room, Math.max(h, 330)) + "px";
  // Above the left end of the bar, where its button is, or in the middle.
  const p = pops.begin, mid = c.middle || c.style === "spot"; p.flush = !mid; p.at = mid ? innerWidth / 2 : middle($("#start")); p.w = e.offsetWidth; p.h = e.offsetHeight;
}
function openStart() {
  if (!begin().on) return say({ cmd: "start" }); if (pops.begin.open) return shutStart();
  shutPanel(true);
  hidePeek(); close_(pops.menu); close_(pops.looks); close_(pops.tip); text = ""; listing = false; sel = 0; armed = ""; S.files = null; shutCtx(); if ($("#seek")) $("#seek").value = ""; pops.begin.fill = begin().fill / 100;
  sizeStart(); pops.begin.open = true; drawStart(); pops.begin.open = false; open_(pops.begin, pops.begin.at); $("#start").classList.add("sure"); say({ cmd: "focus", v: true }); setTimeout(() => $("#seek").focus(), 30);
}
// `opened`: something was started, so the keyboard is for that and does not go back.
function shutStart(opened) { if (!pops.begin.open) return; shutCtx(); clearTimeout(seekWait); close_(pops.begin); $("#start").classList.remove("sure"); held = null; if (!opened) say({ cmd: "focus", v: false }); }

addEventListener("keydown", e => {
  if (!pops.begin.open) return; const n = document.querySelectorAll("#begin .tile").length, q = !!text.trim(), step = q || begin().style === "slim" || listing ? 1 : begin().cols, go = d => { e.preventDefault(); sel = q ? Math.max(0, Math.min(n - 1, sel + d)) : Math.max(0, Math.min(n, sel ? sel + d : 1)); choose(); };
  if (e.key === "Escape") { e.preventDefault(); if ($("#begin .ctx")) shutCtx(); else if (text) { text = $("#seek").value = ""; sel = 0; drawStart(true); } else shutStart(); }
  else if (e.key === "ArrowDown") go(step); else if (e.key === "ArrowUp") go(-step); else if (e.key === "ArrowRight" && !q) go(1); else if (e.key === "ArrowLeft" && !q) go(-1);
  // As in the menu of Windows: Ctrl + Shift + Enter starts it as administrator.
  else if (e.key === "Enter") { e.preventDefault(); const t = $("#begin .tile.sel"); if (t) e.ctrlKey && e.shiftKey && t.dataset.key && !t.querySelector("svg") ? (t.classList.contains("file") ? say({ cmd: "file", at: t.dataset.key, what: "admin" }) : say({ cmd: "act", key: t.dataset.key, what: "admin" }), shutStart(true)) : t.click(); }
  else if (e.key === "ContextMenu" || e.key === "F10" && e.shiftKey) { const t = $("#begin .tile.sel"); if (t) { e.preventDefault(); const r = t.getBoundingClientRect(); t.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: r.left + 60, clientY: r.top + 20 })); } }
});
// Pinned apps are sorted by pulling them.
addEventListener("pointermove", e => {
  if (!held || !held.moved && Math.hypot(e.clientX - held.x, e.clientY - held.y) < 8) return; if (!held.moved) { held.moved = true; held.t.classList.add("drag"); $("#begin").classList.add("still"); }
  const o = e.target.closest ? e.target.closest("#begin .tile") : null, home = held.t.parentNode; if (!o || o === held.t || o.parentNode !== home) return; const all = [...home.children], was = all.map(t => t.getBoundingClientRect());
  home.insertBefore(held.t, all.indexOf(o) > all.indexOf(held.t) ? o.nextSibling : o); all.forEach((t, i) => { const r = t.getBoundingClientRect(), x = was[i].left - r.left, y = was[i].top - r.top; if (x || y) t.animate([{ transform: `translate(${x}px,${y}px)` }, { transform: "none" }], { duration: 260, easing: "cubic-bezier(.2,1.25,.4,1)" }); });
});
addEventListener("pointerup", () => { if (!held) return; const h = held; h.t.classList.remove("drag"); if (h.moved) say({ cmd: "start_order", keys: [...h.t.parentNode.children].map(t => t.dataset.key) }); setTimeout(() => { held = null; }, 0); });
addEventListener("pointerdown", e => { if ($("#begin .ctx") && !e.target.closest(".ctx")) shutCtx(); if (pops.begin.open && !e.target.closest("#begin") && !e.target.closest("#start, #search")) shutStart(); }, true);
$("#start").onclick = openStart;
// The magnifier opens the same menu, with the field for searching. Once it is open it only goes back to that field.
$("#search").onclick = () => { if (!begin().on) return say({ cmd: "search" }); if (!pops.begin.open) return openStart(); say({ cmd: "focus", v: true }); $("#seek").focus(); }; $("#start").oncontextmenu = e => { e.preventDefault(); e.stopPropagation(); shutStart(); showMenu(middle($("#start")), line("Customize the Start menu…", () => openLooks("start")), line("Windows tools (Win + X)", () => say({ cmd: "power_menu" })), line("Start menu of Windows", () => say({ cmd: "start" }))); };
window.chrome.webview.addEventListener("message", e => {
  const m = e.data; for (const k of ["pages", "places"]) if (k in m) S[k] = m[k]; let draw = false;
  if (m.all) { draw = JSON.stringify(m.all) !== JSON.stringify(S.all); S.all = m.all; } if (m.begin) { S.begin = m.begin; draw = true; }
  if (m.offers) drawMenu(m.offers); if (m.removed) removed(m.removed); if (m.files && m.files.q === text.trim()) { S.files = m.files; draw = true; }
  if (m.pics) { Object.assign(S.pics, m.pics); for (const t of document.querySelectorAll("#begin .tile")) if (m.pics[t.dataset.key]) t.querySelector(".face").replaceChildren(face(t.dataset.key, t.dataset.name)); }
  if (m.away && pops.begin.open) shutStart(true); if (draw && pops.begin.open && !(held && held.moved)) drawStart(true);
  if (m.cfg) { const g = S.cfg.glass, hex = g.neon > 10 ? g.neon_color : g.tint, n = parseInt(hex.slice(1), 16), hi = Math.max(n >> 16, n >> 8 & 255, n & 255), lo = Math.min(n >> 16, n >> 8 & 255, n & 255); document.documentElement.style.setProperty("--hue", hi - lo > 24 ? glassColor(hex, .5) : "var(--press)"); accent(g); pops.begin.fill = begin().fill / 100; if (pops.begin.open) { sizeStart(); drawStart(true); } wake(); }
  if (m.call) openStart();
  if (m.test === "start") openStart(); if (m.test && m.test.startsWith("type ") && pops.begin.open) { $("#seek").value = text = m.test.slice(5); sel = 0; seekFiles(); drawStart(true); } if (m.test && m.test.startsWith("right ") && pops.begin.open) { const t = [...document.querySelectorAll("#begin .tile")].find(t => t.dataset.name === m.test.slice(6)); if (t) { const r = t.getBoundingClientRect(); t.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: r.left + r.width / 2, clientY: r.top + r.height / 2 })); } } if (m.test === "sure") { const b = $("#begin .ctx .bad"); if (b) b.click(); } if (m.test === "all") { listing = true; drawStart(); } if (m.test === "looks start") openLooks("start"); if (m.test === "looks place") openLooks("place"); if (m.test === "looks icons") openLooks("icons"); if (m.test === "looks color") openLooks("color"); if (m.test === "looks glass") openLooks("glass");
});
// Ready only now: the answer needs everything above.
say({ cmd: "ready" });
