
/* ======== the Start menu. It hangs on the same springs and the same glass as everything else. */
pops.begin = pop("#begin", .58, 12, 270, 22);
S.begin = { pins: [], best: [] }; S.all = null; S.pages = []; S.places = []; S.pics = {};
const asked = new Set(); let text = "", listing = false, sel = 0, armed = "", wanted = [], eyes = null, held = null;
const ICO = {
  docs: '<path d="M13 6h15l9 9v27H13zM28 6v9h9M19 25h12M19 33h12"/>', downloads: '<path d="M24 7v23M14 21l10 10 10-10M9 40h30"/>', pictures: '<rect x="6" y="9" width="36" height="30" rx="4"/><path d="M7 34l11-11 8 8 5-5 10 10"/><circle cx="31" cy="18" r="3"/>', music: '<path d="M18 36V11l21-4v25"/><circle cx="12.500" cy="36" r="5.500"/><circle cx="33.500" cy="32" r="5.500"/>',
  settings: '<circle cx="24" cy="24" r="6.500"/><path d="M24 5v7M24 36v7M5 24h7M36 24h7M10.600 10.600l5 5M32.400 32.400l5 5M37.400 10.600l-5 5M15.600 32.400l-5 5"/>', lock: '<rect x="10" y="21" width="28" height="20" rx="4"/><path d="M16 21v-6a8 8 0 0 1 16 0v6"/>', sleep: '<path d="M38 29A16 16 0 0 1 19 10a16 16 0 1 0 19 19z"/>', restart: '<path d="M39 24a15 15 0 1 1-5-11M35 5v9h-9"/>', off: '<path d="M24 6v16M14 12a16 16 0 1 0 20 0"/>', look: '<path d="M24 5c9 11 13 17 13 23a13 13 0 0 1-26 0c0-6 4-12 13-23z"/>', find: '<circle cx="21" cy="21" r="12"/><path d="M30 30L40 40"/>',
};
const ico = n => `<svg viewBox="0 0 48 48" aria-hidden="true">${ICO[n]}</svg>`;
const begin = () => S.cfg.start;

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
function tileMenu(e, key, name) {
  const box = $("#begin"), old = $("#begin .ctx"); if (old) old.remove(); const pinned = S.begin.pins.some(p => p[0] === key), inBar = S.apps.some(a => a.key === key && a.pinned), one = (w, act) => el("button", { onclick: v => { v.stopPropagation(); c.remove(); act(); } }, w);
  const c = el("div", { className: "ctx" }, one("Open", () => { say({ cmd: "go", key, name }); shutStart(true); }), one(pinned ? "Unpin from Start" : "Pin to Start", () => say({ cmd: "start_pin", key, name })), ...(inBar ? [] : [one("Pin to the bar", () => say({ cmd: "bar_pin", key, name }))]));
  box.append(c); const b = box.getBoundingClientRect(); c.style.left = Math.min(e.clientX - b.left, b.width - c.offsetWidth - 10) + "px"; c.style.top = Math.min(e.clientY - b.top, b.height - c.offsetHeight - 10) + "px";
}
// The better the words fit the higher, and what is used often a little more.
function fits(q, name, words) {
  const n = name.toLowerCase(), at = n.indexOf(q); let s = 0;
  if (n === q) s = 130; else if (at === 0) s = 100; else if (at > 0) s = /[\s\-_.(]/.test(n[at - 1]) ? 84 : 58; else if (words && words.split(" ").some(w => w.startsWith(q))) s = 46;
  else if (q.length > 1 && name.split(/[\s\-_]+|(?<=[a-z])(?=[A-Z])/).map(w => (w[0] || "").toLowerCase()).join("").startsWith(q)) s = 62;
  // A letter left out or swallowed: only close together and from the start of a word, because Enter opens the first one.
  else if (q.length > 2) for (const m of n.matchAll(/(?:^|[\s\-_.(])(\S)/g)) { let i = 0, k = m.index + m[0].length - 1; const from = k; for (; k < n.length && i < q.length && k - from < q.length + 2; k++) if (n[k] === q[i]) i++; if (i === q.length) { s = 24; break; } }
  return s && s - n.length * .12;
}
function found(q) {
  const list = [], best = new Map(S.begin.best.map((b, i) => [b[0], 14 - i])), seen = new Set();
  for (const [key, name] of [...S.begin.pins, ...(S.all || [])]) { const s = fits(q, name); if (s && !seen.has(name)) { seen.add(name); list.push([s + 6 + (best.get(key) || 0), key, name]); } }
  for (const [name, words, key] of S.pages) { const s = fits(q, name, words); if (s && !seen.has(name)) list.push([s, key, name, "settings"]); }
  return list.sort((a, b) => b[0] - a[0]).slice(0, 24);
}
const rows = (...kids) => el("div", { className: "rows" }, ...kids), grid = (...kids) => el("div", { className: "tiles" }, ...kids);
const byLetter = () => { const out = []; let l = ""; (S.all || []).forEach(([key, name], i) => { const c = /[a-z]/i.test(name[0]) ? name[0].toUpperCase() : "#"; if (c !== l) { l = c; out.push(el("div", { className: "letter" }, c)); } out.push(tile(key, name, i)); }); return out; };

function drawStart(still) {
  const c = begin(), box = $("#begin"), q = text.trim().toLowerCase(), style = c.style, slim = style === "slim"; if (eyes) eyes.disconnect();
  box.className = `pop ${pops.begin.open ? "open" : ""} ${c.names || slim ? "" : "nonames"} ${q ? "searching" : ""} ${still ? "still" : ""}`;
  box.style.setProperty("--cols", c.cols); box.style.setProperty("--face", c.size + "px");
  let seek = $("#seek"); if (!seek) { seek = el("input", { id: "seek", type: "text", placeholder: "Search apps and settings", spellcheck: false, autocomplete: "off", "aria-label": "Search" }); seek.oninput = () => { text = seek.value; sel = 0; drawStart(true); }; }
  const glass = el("div", { innerHTML: ico("find"), className: "glass" }), body = el("div", { className: "body" }); let main = body;
  eyes = new IntersectionObserver(list => { for (const e of list) if (e.isIntersecting) { eyes.unobserve(e.target); want(e.target.parentNode.dataset.key); } }, { root: body, rootMargin: "160px" });
  const head = (w, more, act) => el("h4", {}, el("span", {}, w), ...(more ? [el("button", { onclick: act }, more)] : [])), pins = () => S.begin.pins.map(([k, n], i) => tile(k, n, i, { pin: true }));
  const best = S.begin.best.filter(b => !S.begin.pins.some(p => p[0] === b[0])).slice(0, c.cols), turn = v => () => { listing = v; drawStart(); };
  if (q) {
    const list = found(q); sel = Math.max(0, Math.min(sel, list.length));
    body.append(rows(...list.map(([, key, name, page], i) => tile(key, name, i, { svg: page, small: page ? "Settings" : "" })), tile("", `Search files for “${text.trim()}”`, list.length, { svg: "find", act: () => say({ cmd: "files", words: text }) })));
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
  hidePeek(); close_(pops.menu); close_(pops.looks); close_(pops.tip); text = ""; listing = false; sel = 0; armed = ""; if ($("#seek")) $("#seek").value = ""; pops.begin.fill = begin().fill / 100;
  sizeStart(); pops.begin.open = true; drawStart(); pops.begin.open = false; open_(pops.begin, pops.begin.at); $("#start").classList.add("sure"); say({ cmd: "focus", v: true }); setTimeout(() => $("#seek").focus(), 30);
}
// `opened`: something was started, so the keyboard is for that and does not go back.
function shutStart(opened) { if (!pops.begin.open) return; close_(pops.begin); $("#start").classList.remove("sure"); held = null; if (!opened) say({ cmd: "focus", v: false }); }

addEventListener("keydown", e => {
  if (!pops.begin.open) return; const n = document.querySelectorAll("#begin .tile").length, q = !!text.trim(), step = q || begin().style === "slim" || listing ? 1 : begin().cols, go = d => { e.preventDefault(); sel = q ? Math.max(0, Math.min(n - 1, sel + d)) : Math.max(0, Math.min(n, sel ? sel + d : 1)); choose(); };
  if (e.key === "Escape") { e.preventDefault(); if (text) { text = $("#seek").value = ""; sel = 0; drawStart(true); } else shutStart(); }
  else if (e.key === "ArrowDown") go(step); else if (e.key === "ArrowUp") go(-step); else if (e.key === "ArrowRight" && !q) go(1); else if (e.key === "ArrowLeft" && !q) go(-1);
  else if (e.key === "Enter") { e.preventDefault(); const t = $("#begin .tile.sel"); if (t) t.click(); }
});
// Pinned apps are sorted by pulling them.
addEventListener("pointermove", e => {
  if (!held || !held.moved && Math.hypot(e.clientX - held.x, e.clientY - held.y) < 8) return; if (!held.moved) { held.moved = true; held.t.classList.add("drag"); $("#begin").classList.add("still"); }
  const o = e.target.closest ? e.target.closest("#begin .tile") : null, home = held.t.parentNode; if (!o || o === held.t || o.parentNode !== home) return; const all = [...home.children], was = all.map(t => t.getBoundingClientRect());
  home.insertBefore(held.t, all.indexOf(o) > all.indexOf(held.t) ? o.nextSibling : o); all.forEach((t, i) => { const r = t.getBoundingClientRect(), x = was[i].left - r.left, y = was[i].top - r.top; if (x || y) t.animate([{ transform: `translate(${x}px,${y}px)` }, { transform: "none" }], { duration: 260, easing: "cubic-bezier(.2,1.25,.4,1)" }); });
});
addEventListener("pointerup", () => { if (!held) return; const h = held; h.t.classList.remove("drag"); if (h.moved) say({ cmd: "start_order", keys: [...h.t.parentNode.children].map(t => t.dataset.key) }); setTimeout(() => { held = null; }, 0); });
addEventListener("pointerdown", e => { const c = $("#begin .ctx"); if (c && !e.target.closest(".ctx")) c.remove(); if (pops.begin.open && !e.target.closest("#begin") && !e.target.closest("#start, #search")) shutStart(); }, true);
$("#start").onclick = openStart;
// The magnifier opens the same menu, with the field for searching. Once it is open it only goes back to that field.
$("#search").onclick = () => { if (!begin().on) return say({ cmd: "search" }); if (!pops.begin.open) return openStart(); say({ cmd: "focus", v: true }); $("#seek").focus(); }; $("#start").oncontextmenu = e => { e.preventDefault(); e.stopPropagation(); shutStart(); showMenu(middle($("#start")), line("Customize the Start menu…", () => openLooks("start")), line("Windows tools (Win + X)", () => say({ cmd: "power_menu" })), line("Start menu of Windows", () => say({ cmd: "start" }))); };
window.chrome.webview.addEventListener("message", e => {
  const m = e.data; for (const k of ["pages", "places"]) if (k in m) S[k] = m[k]; let draw = false;
  if (m.all) { draw = JSON.stringify(m.all) !== JSON.stringify(S.all); S.all = m.all; } if (m.begin) { S.begin = m.begin; draw = true; }
  if (m.pics) { Object.assign(S.pics, m.pics); for (const t of document.querySelectorAll("#begin .tile")) if (m.pics[t.dataset.key]) t.querySelector(".face").replaceChildren(face(t.dataset.key, t.dataset.name)); }
  if (m.away && pops.begin.open) shutStart(true); if (draw && pops.begin.open && !(held && held.moved)) drawStart(true);
  if (m.cfg) { const g = S.cfg.glass, hex = g.neon > 10 ? g.neon_color : g.tint, n = parseInt(hex.slice(1), 16), hi = Math.max(n >> 16, n >> 8 & 255, n & 255), lo = Math.min(n >> 16, n >> 8 & 255, n & 255); document.documentElement.style.setProperty("--hue", hi - lo > 24 ? glassColor(hex, .5) : "var(--press)"); pops.begin.fill = begin().fill / 100; if (pops.begin.open) { sizeStart(); drawStart(true); } wake(); }
  if (m.call) openStart();
  if (m.test === "start") openStart(); if (m.test && m.test.startsWith("type ") && pops.begin.open) { $("#seek").value = text = m.test.slice(5); sel = 0; drawStart(true); } if (m.test === "all") { listing = true; drawStart(); } if (m.test === "looks start") openLooks("start"); if (m.test === "looks place") openLooks("place"); if (m.test === "looks icons") openLooks("icons"); if (m.test === "looks color") openLooks("color"); if (m.test === "looks glass") openLooks("glass");
});
// Ready only now: the answer needs everything above.
say({ cmd: "ready" });
