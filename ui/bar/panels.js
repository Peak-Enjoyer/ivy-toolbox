
/* ==== the glass panels above the clock, the speaker and the arrow ==== */
Object.assign(S, { quick: null, covers: {}, notes: null, notePics: {}, tray: [], focus: null, dot: false });
for (const [k, id, fill] of [["quick", "#quickp", .62], ["notes", "#notesp", .68], ["tray", "#trayp", .62]]) { pops[k] = pop(id, fill, 12, 270, 22); pops[k].tall = new Spring(0, 300, 31); }
Object.assign(ICO, {
  wifi: '<path d="M6 19a26 26 0 0 1 36 0M13 27a16 16 0 0 1 22 0"/><circle cx="24" cy="36" r="2.500" fill="currentColor"/>', bt: '<path d="M14 15l20 18-10 9V6l10 9-20 18"/>', air: '<path d="M21 8a3 3 0 0 1 6 0v11l15 9v4l-15-4v9l5 4v3l-8-2-8 2v-3l5-4v-9L6 32v-4l15-9z"/>',
  quiet: '<circle cx="24" cy="24" r="17"/><path d="M15 24h18"/>', power: '<path d="M26 5L11 27h11l-2 16 17-23H25z"/>', captions: '<rect x="5" y="10" width="38" height="28" rx="5"/><path d="M21 21a5 5 0 1 0 0 6M36 21a5 5 0 1 0 0 6"/>',
  light: '<circle cx="24" cy="24" r="8"/><path d="M24 5v5M24 38v5M5 24h5M38 24h5M10.600 10.600l3.500 3.500M33.900 33.900l3.500 3.500M37.400 10.600l-3.500 3.500M14.100 33.900l-3.500 3.500"/>', out: '<rect x="13" y="5" width="22" height="38" rx="4"/><circle cx="24" cy="29" r="6"/><circle cx="24" cy="14" r="2"/>',
  next: '<path d="M11 10l20 14-20 14zM37 10v28"/>', prev: '<path d="M37 10L17 24l20 14zM11 10v28"/>', play: '<path d="M14 8l26 16-26 16z"/>', pause: '<path d="M16 9v30M32 9v30"/>', more: '<path d="M18 11l13 13-13 13"/>', back: '<path d="M30 11L17 24l13 13"/>', up: '<path d="M11 30l13-13 13 13"/>', down: '<path d="M11 18l13 13 13-13"/>',
  cross: '<path d="M12 12L36 36M36 12L12 36"/>', stop: '<rect x="13" y="13" width="22" height="22" rx="4"/>', bell: '<path d="M10 35h28l-4-6V20a10 10 0 0 0-20 0v9zM20 41h8"/>', phone: '<rect x="14" y="5" width="20" height="38" rx="4"/><path d="M22 37h4"/>',
});
const icon = (n, more = {}) => el("i", { className: "ico", innerHTML: ico(n), ...more });
const do_ = (what, more = {}) => say({ cmd: "quick", do: what, ...more }), page = key => () => { say({ cmd: "go", key }); shutPanel(true); };
// Keeps the elements that are there already, so nothing flickers and a switch can move softly.
function fillIn(box, list, key, make, dress) {
  const had = new Map([...box.children].map(e => [e.dataset.k, e])); let at = box.firstChild;
  for (const o of list) { const k = String(key(o)); let e = had.get(k); if (!e) { e = make(o); e.dataset.k = k; } had.delete(k); dress(e, o); if (e === at) at = at.nextSibling; else box.insertBefore(e, at); }
  for (const e of had.values()) e.remove();
}
const put = (e, words) => { if (e.textContent !== words) e.textContent = words; };
// What was just switched shows at once; the truth from Windows follows, and wins after a while.
const hopes = {}, hope = (id, v) => { hopes[id] = { v, t: performance.now() }; }, truth = (id, v) => { const h = hopes[id]; if (!h) return v; if (h.v === v || performance.now() - h.t > 5000) { delete hopes[id]; return v; } return h.v; };

function slider(act) {
  let held = false, sent = 0, late = 0; const rail = el("div", { className: "glide", role: "slider", tabIndex: 0 }, el("i"));
  const show = v => { rail.style.setProperty("--v", Math.max(0, Math.min(100, v)) + "%"); rail.now = v; rail.setAttribute("aria-valuenow", Math.round(v)); };
  const out = v => { clearTimeout(late); const t = performance.now(); if (t - sent > 45) { sent = t; act(v); } else late = setTimeout(() => { sent = performance.now(); act(v); }, 45); };
  const go = e => { const r = rail.getBoundingClientRect(), v = Math.round(Math.min(1, Math.max(0, (e.clientX - r.left - 9) / (r.width - 18))) * 100); if (v !== rail.now) { show(v); out(v); } };
  rail.onpointerdown = e => { if (e.button) return; held = true; rail.setPointerCapture(e.pointerId); go(e); }; rail.onpointermove = e => { if (held) go(e); };
  rail.onpointerup = rail.onpointercancel = () => { held = false; rail.quiet = performance.now(); };
  rail.onwheel = e => { e.stopPropagation(); const v = Math.max(0, Math.min(100, (rail.now || 0) + (e.deltaY < 0 ? 2 : -2))); show(v); out(v); rail.quiet = performance.now(); };
  rail.onkeydown = e => { const d = { ArrowLeft: -2, ArrowDown: -2, ArrowRight: 2, ArrowUp: 2 }[e.key]; if (d) { e.preventDefault(); const v = Math.max(0, Math.min(100, (rail.now || 0) + d)); show(v); out(v); rail.quiet = performance.now(); } };
  // While it is in the hand, and a moment longer, news from outside does not pull at it.
  rail.set = v => { if (!held && performance.now() - (rail.quiet || -9e9) > 1100) show(v); };
  show(0); return rail;
}

/* ---- opening and closing */
let part = "main", says = "", saysWait = 0, clockWork = 0;
const PANELS = { quick: () => $("#quick"), notes: () => $("#clock"), tray: () => $("#tray") };
const inner = () => $("#" + panel + "p .in");
function openPanel(which, sub = "main") {
  if (panel === which) return shutPanel();
  const was = panel; if (was) { close_(pops[was]); PANELS[was]().classList.remove("sure"); }
  hidePeek(); close_(pops.menu); close_(pops.looks); close_(pops.tip); if (pops.begin.open) shutStart(true);
  panel = which; part = sub; says = ""; picked = month = null; say({ cmd: "panel", which, was, part }); say({ cmd: "focus", v: true });
  PANELS[which]().classList.add("sure");
  const go = () => { if (panel !== which || pops[which].open) return; drawPanel(); const p = pops[which]; fitPanel(); p.tall.x = p.tall.to; p.tall.v = 0; open_(p, middle(PANELS[which]())); p.h = p.tall.to; };
  // The very first time it waits a blink for what is to stand in it.
  if (which === "tray" || S[which]) go(); else { openPanel.go = go; setTimeout(go, 700); }
  clearInterval(clockWork); clockWork = setInterval(() => { if (panel === "notes") drawFocus(); }, 1000);
}
// `opened`: something was started, so the keyboard is for that and does not go back.
function shutPanel(opened) {
  if (!panel) return; const was = panel; panel = ""; close_(pops[was]); PANELS[was]().classList.remove("sure"); clearInterval(clockWork); clearTimeout(saysWait); picked = null;
  for (const i of document.querySelectorAll("#quickp input")) i.value = "";
  say({ cmd: "panel", which: "", was }); if (!opened) say({ cmd: "focus", v: false });
}
function fitPanel() { if (!panel) return; const p = pops[panel], e = p.e, most = $("#bar").getBoundingClientRect().top - p.gap - 14; e.style.setProperty("--most", most + "px"); p.w = e.offsetWidth; p.tall.to = Math.min(most, inner().offsetHeight); wake(); }
function drawPanel() { if (!panel) return; ({ quick: drawQuick, notes: drawNotes, tray: drawTray })[panel](); fitPanel(); }
function goTo(sub) { part = sub; says = ""; picked = null; say({ cmd: "panel", which: "quick", part }); drawPanel(); }

/* ---- quick settings */
const appName = id => { const k = id.toLowerCase(), a = (S.all || []).find(a => a[0].toLowerCase() === k) || (S.all || []).find(a => a[0].toLowerCase().endsWith("\\" + k)); return a ? [a[0], a[1]] : [id, id.replace(/^.*[\\!]/, "").replace(/\.exe$/i, "")]; };
const TILES = [
  ["wifi", "wifi", q => q.wifi && { on: q.wifi.on, name: q.wifi.on && q.wifi.name || "Wi-Fi", sub: "wifi" }],
  ["bt", "bt", q => q.bt && { on: q.bt.on, name: q.bt.on && (q.bt.list.find(d => d[1]) || [])[0] || "Bluetooth", sub: "bt" }],
  ["air", "air", q => q.air != null && { on: q.air, name: "Airplane mode" }],
  ["quiet", "quiet", q => q.quiet != null && { on: q.quiet, name: "Do not disturb" }],
  ["power", "power", q => q.power.list.length > 1 && { on: false, name: q.power.name || "Power", open: "power" }],
  ["captions", "captions", q => ({ on: q.captions, name: "Live captions" })],
];
let songAt = 0;
function buildQuick() {
  const box = $("#quickp .in"); if (box.firstChild) return; const B = buildQuick;
  B.song = el("div", { className: "song" }); B.tiles = el("div", { className: "tiles" });
  B.vol = slider(v => say({ cmd: "volume", to: v })); B.vol.setAttribute("aria-label", "Volume"); B.volIco = el("button", { className: "round", "aria-label": "Mute", onclick: () => say({ cmd: "volume", mute: true }) });
  B.lit = slider(v => do_("light", { v })); B.lit.setAttribute("aria-label", "Brightness"); B.litRow = el("div", { className: "line" }, el("span", { className: "round still" }, icon("light")), B.lit, el("span", { className: "num" }));
  B.main = el("div", { className: "page" }, B.song, B.tiles, el("div", { className: "line" }, B.volIco, B.vol, el("button", { className: "round", "aria-label": "Where the sound comes out", onclick: () => goTo("sound") }, icon("more"))), B.litRow,
    el("footer", {}, B.foot = el("span"), el("button", { className: "round", "aria-label": "Customize the bar", onclick: () => { shutPanel(); openLooks("glass"); } }, icon("look")), el("button", { className: "round", "aria-label": "All settings", onclick: page("ms-settings:") }, icon("settings"))));
  B.title = el("b"); B.flip = el("button", { className: "flip", role: "switch" }, el("i")); B.list = el("div", { className: "list" }); B.more = el("button", { className: "link" });
  B.sub = el("div", { className: "page sub" }, el("header", {}, el("button", { className: "round", "aria-label": "Back", onclick: () => goTo("main") }, icon("back")), B.title, B.flip), B.list, B.more);
  B.says = el("p", { className: "says" }); box.append(B.main, B.sub, B.says);
}
function drawQuick() {
  buildQuick(); const B = buildQuick, q = S.quick; B.main.hidden = part !== "main"; B.sub.hidden = part === "main"; B.says.hidden = !says; put(B.says, says); if (!q) return;
  if (part === "main") { drawSong(q); drawTiles(q); drawLevels(q); } else drawSub(q);
}
function drawSong(q) {
  const B = buildQuick, n = q.music.length; B.song.hidden = !n; if (!n) { B.song.replaceChildren(); B.song.sig = ""; return; } songAt = Math.min(songAt, n - 1); const s = q.music[songAt], [key, name] = appName(s.app), cover = S.covers[s.cover], sig = JSON.stringify([s, n, songAt, !!cover, name, !!S.pics[key]]);
  if (B.song.sig === sig) return; B.song.sig = sig; const play = what => () => do_("music", { id: s.app, what }), b = (n, what, can, label) => el("button", { className: "round", "aria-label": label, disabled: !can, onclick: play(what) }, icon(n));
  want(key); B.song.replaceChildren(el("div", { className: "cover" }, cover ? el("img", { src: cover, alt: "" }) : icon("music")), el("div", { className: "what" }, el("small", {}, S.pics[key] ? el("img", { src: S.pics[key], alt: "" }) : "", name), el("b", {}, s.title), el("span", {}, s.artist)),
    el("div", { className: "keys" }, b("prev", "prev", s.prev, "Previous"), b(s.playing ? "pause" : "play", "toggle", true, s.playing ? "Pause" : "Play"), b("next", "next", s.next, "Next")),
    ...(n > 1 ? [el("div", { className: "dots" }, ...q.music.map((_, i) => el("button", { className: i === songAt ? "sure" : "", "aria-label": "Player " + (i + 1), onclick: () => { songAt = i; drawPanel(); } })))] : []));
}
function drawTiles(q) {
  fillIn(buildQuick.tiles, TILES.map(([id, pic, f]) => ({ id, pic, t: f(q) })).filter(o => o.t), o => o.id, o => {
    const e = el("div", { className: "tile2" }), main = el("button", { className: "tap" }, icon(o.pic)), pill = el("div", { className: "pill" }, main);
    main.onclick = () => { const t = e.t; if (t.open) return goTo(t.open); hope(o.id, !t.on); do_(o.id, { v: !t.on }); drawPanel(); };
    if (o.t.sub) pill.append(el("button", { className: "tap side", "aria-label": "Show the list", onclick: () => goTo(o.t.sub) }, icon("more"))); if (o.t.open) main.append(icon("more", { className: "ico small" }));
    e.append(pill, el("span")); return e;
  }, (e, o) => { const t = { ...o.t, on: o.t.open ? false : truth(o.id, o.t.on) }; e.t = t; e.classList.toggle("on", t.on); const b = e.querySelector(".tap"); b.setAttribute("aria-label", t.name); if (!t.open) b.setAttribute("aria-pressed", t.on); put(e.lastChild, t.name); });
}
function drawLevels(q) {
  const B = buildQuick, s = S.sense; if (s) { B.vol.set(s.volume); B.vol.classList.toggle("off", s.mute); const v = $("#vol").innerHTML; if (B.volIco.sig !== v) { B.volIco.sig = v; B.volIco.innerHTML = `<i class="ico"><svg viewBox="0 0 48 48">${v}</svg></i>`; } }
  B.litRow.hidden = q.light == null; if (q.light != null) { B.lit.set(q.light); }
  put(B.foot, S.focus ? "Focus: " + leftWords() : ""); put(B.litRow.lastChild, "");
}
let picked = null;
const SUBS = { wifi: ["Wi-Fi", "More Wi-Fi settings", "ms-settings:network-wifi"], bt: ["Bluetooth", "Add a device and more", "ms-settings:bluetooth"], sound: ["Sound", "More sound settings", "ms-settings:sound"], power: ["Power", "More power settings", "ms-settings:powersleep"] };
function drawSub(q) {
  const B = buildQuick, [title, more, at] = SUBS[part]; put(B.title, title); put(B.more, more); B.more.onclick = page(at);
  const has = part === "wifi" ? q.wifi : part === "bt" ? q.bt : null, on = has && truth(part, has.on); B.flip.hidden = !has; B.flip.setAttribute("aria-checked", !!on); B.flip.setAttribute("aria-label", title); B.flip.onclick = () => { const sub = part; hope(sub, !on); do_(sub, { v: !on }); drawPanel(); };
  if (B.list.part !== part) { B.list.part = part; B.list.replaceChildren(); }
  ({ wifi: drawNets, bt: drawBlue, sound: drawSound, power: drawPower })[part](B.list, q, on);
}
const noteRow = words => ({ note: words }), noteEl = o => el("p", { className: "none" }, o.note);
const row = (pic, more) => { const e = el("button", { className: "item" }, pic ? icon(pic) : el("i", { className: "ico" }), el("span", {}, el("b"), el("small"))); if (more) e.append(more); return e; };
const dressRow = (e, name, small, on) => { const s = e.querySelector("span"); put(s.firstChild, name); put(s.lastChild, small || ""); e.classList.toggle("on", !!on); };
function drawNets(box, q, on) {
  const list = !on ? [noteRow("Wi-Fi is off.")] : q.nets === "location" ? [{ place: true }] : !Array.isArray(q.nets) ? [noteRow("Looking around…")] : q.nets.length ? q.nets : [noteRow("No network found yet.")];
  fillIn(box, list, o => o.note || (o.place ? "place" : o.name + o.lock), o => {
    if (o.note) return noteEl(o); if (o.place) return el("div", { className: "none" }, el("p", {}, "Windows shows the networks only if location is switched on."), el("button", { className: "chip", onclick: page("ms-settings:privacy-location") }, "Open that setting"));
    const head = row("wifi"), e = el("div", { className: "net" }, head, el("div", { className: "do" })); head.onclick = () => { picked = picked === o.name ? null : o.name; drawPanel(); }; return e;
  }, (e, o) => {
    if (o.note || o.place) return; const busy = q.joining === o.name, open = picked === o.name;
    dressRow(e.firstChild, o.name, busy ? "Connecting…" : o.on ? "Connected" : o.known ? "Saved" : o.lock === "open" ? "Open, without a password" : "Secured", o.on); e.style.setProperty("--bars", .3 + o.bars * .175);
    const box = e.lastChild, sig = open ? [o.on, o.known, o.lock, busy].join() : ""; if (box.sig === sig) return; box.sig = sig; e.classList.toggle("open", open); box.replaceChildren(); if (!open) return;
    const b = (words, act, sure) => el("button", { className: "chip" + (sure ? " sure" : ""), onclick: act }, words), join = pass => { do_("join", { id: o.name, ...(pass ? { pass } : {}) }); };
    if (busy) return; if (o.on) return box.append(b("Disconnect", () => do_("leave")));
    if (o.known) return box.append(b("Connect", () => join(), true), b("Forget", () => { do_("forget", { id: o.name }); picked = null; }));
    if (o.lock === "open") return box.append(b("Connect", () => join(), true)); if (o.lock === "other") return box.append(b("Sign in with Windows", page("ms-settings:network-wifi")));
    const i = el("input", { type: "password", placeholder: "Password", autocomplete: "off", spellcheck: false, maxLength: 64 }), go = () => { if (i.value.length < 8) return tellPanel("The password has at least 8 characters."); join(i.value); i.value = ""; };
    i.onkeydown = e => { if (e.key === "Enter") { e.stopPropagation(); go(); } }; box.append(i, b("Connect", go, true)); setTimeout(() => i.focus(), 30);
  });
}
function drawBlue(box, q, on) {
  const list = !on ? [noteRow("Bluetooth is off.")] : q.bt.list.length ? q.bt.list.map(([name, on]) => ({ name, on })) : [noteRow("No paired device.")];
  fillIn(box, list, o => o.note || o.name, o => o.note ? noteEl(o) : Object.assign(row(/phone|iphone|galaxy|pixel/i.test(o.name) ? "phone" : "bt"), { tabIndex: -1 }), (e, o) => { if (!o.note) { e.classList.add("calm"); dressRow(e, o.name, o.on ? "Connected" : "Paired, not connected now", o.on); } });
}
function drawSound(box, q) {
  const v = q.voices || []; fillIn(box, [{ head: "Comes out of" }, ...q.outs.map(o => ({ out: o })), ...(v.length ? [{ head: "Programs" }] : []), ...v.map(o => ({ voice: o }))], o => o.head || (o.out ? "o" + o.out.id : "v" + o.voice.id), o => {
    if (o.head) return el("h5", {}, o.head); if (o.out) { const e = row("out"); e.onclick = () => { hope("out", o.out.id); do_("out", { id: o.out.id }); drawPanel(); }; return e; }
    const e = el("div", { className: "voice" }), s = slider(v => { e.at = { ...e.at, volume: v, mute: false }; do_("voice", { id: o.voice.id, v, mute: false }); }); const pic = el("button", { className: "round", "aria-label": "Mute " + o.voice.name, onclick: () => { e.at.mute = !e.at.mute; do_("voice", { id: o.voice.id, v: e.at.volume, mute: e.at.mute }); } });
    e.append(pic, el("span", {}, o.voice.name), s); return e;
  }, (e, o) => {
    if (o.out) { const now = q.outs.find(x => x.on); dressRow(e, o.out.name, "", truth("out", now && now.id) === o.out.id); }
    if (o.voice) { const a = o.voice; e.at = { ...a }; e.lastChild.set(a.volume); e.classList.toggle("off", a.mute); const known = (S.all || []).find(x => x[0].toLowerCase() === a.id.toLowerCase() || x[1] === a.name), key = known && known[0]; if (key) want(key); const src = key && S.pics[key]; if (e.src !== (src || a.id)) { e.src = src || a.id; e.firstChild.replaceChildren(src ? el("img", { src, alt: "" }) : icon(a.id === "system" ? "bell" : "music")); } }
  });
}
function drawPower(box, q) {
  const l = q.power.list, first = l.findIndex(p => p.plan), list = [...(first > 0 ? [{ head: "Mode" }, ...l.slice(0, first), { head: "Plan" }, ...l.slice(first)] : [{ head: "Plan" }, ...l])];
  fillIn(box, list, o => o.head || o.id, o => { if (o.head) return el("h5", {}, o.head); const e = row("power"); e.onclick = () => { do_("power", { id: o.id }); }; return e; }, (e, o) => { if (!o.head) dressRow(e, o.name, "", o.on); });
}
function tellPanel(words) { says = words; clearTimeout(saysWait); saysWait = setTimeout(() => { says = ""; drawPanel(); }, 6000); drawPanel(); }

/* ---- notifications, calendar, focus */
const day = new Intl.DateTimeFormat(undefined, { weekday: "long", day: "numeric", month: "long" }), monthName = new Intl.DateTimeFormat(undefined, { month: "long", year: "numeric" }), short = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short" });
let month = null, minutes = 30, unfolded = new Set(), calendar = true; try { calendar = localStorage.calendar !== "shut"; minutes = Math.min(240, Math.max(5, +localStorage.minutes || 30)); } catch {}
const keepWord = (k, v) => { try { localStorage[k] = v; } catch {} };
const when = at => { const d = new Date(at), n = new Date(), m = Math.floor((n - d) / 60000); if (m < 1) return "now"; if (m < 60) return m + " min"; return d.toDateString() === n.toDateString() ? time.format(d) : short.format(d); };
const leftWords = () => { const m = Math.max(0, S.focus.until - Date.now()), s = Math.ceil(m / 1000); return s >= 3600 ? Math.floor(s / 3600) + " h " + String(Math.floor(s % 3600 / 60)).padStart(2, "0") + " min" : Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0"); };
function buildNotes() {
  const box = $("#notesp .in"); if (box.firstChild) return; const B = buildNotes;
  B.quiet = el("button", { className: "round", onclick: () => { const on = !truth("nquiet", S.notes && S.notes.quiet); hope("nquiet", on); say({ cmd: "notes", do: "quiet", v: on }); drawPanel(); } }, icon("quiet"));
  B.clear = el("button", { className: "chip", onclick: () => { const ids = S.notes.list.flatMap(g => g.notes.map(n => n.id)); S.notes.list = []; say({ cmd: "notes", do: "away_all", ids }); drawPanel(); } }, "Clear all"); B.list = el("div", { className: "notes" });
  B.day = el("b"); B.fold = el("button", { className: "foldday", onclick: () => { calendar = !calendar; keepWord("calendar", calendar ? "open" : "shut"); month = null; drawPanel(); } }, B.day, icon("down")); B.month = el("div", { className: "month" }); B.focus = el("div", { className: "focusrow" });
  box.append(el("header", {}, el("b", {}, "Notifications"), B.quiet, B.clear), B.list, el("hr"), B.fold, B.month, B.focus);
}
// Notifications name their app in their own way: it is looked up in the list of all apps.
const noteKey = g => { const k = g.app.toLowerCase(), a = (S.all || []).find(a => a[0].toLowerCase() === k) || (S.all || []).find(a => a[1] === g.name); return a && a[0]; };
function drawNotes() {
  buildNotes(); const B = buildNotes, n = S.notes, l = n ? n.list : [], quiet = !!truth("nquiet", n && n.quiet); B.quiet.classList.toggle("sure", quiet); B.quiet.setAttribute("aria-pressed", quiet); B.quiet.setAttribute("aria-label", quiet ? "Do not disturb is on" : "Do not disturb is off"); B.clear.hidden = !l.length;
  const gone = ids => { S.notes.list = S.notes.list.map(g => ({ ...g, notes: g.notes.filter(n => !ids.includes(n.id)) })).filter(g => g.notes.length); say({ cmd: "notes", do: "away_all", ids }); drawPanel(); };
  const list = l.length ? l.flatMap(g => { const k = g.app + g.name, all = unfolded.has(k) ? g.notes : g.notes.slice(0, 2); return [{ k: "g" + k, g }, ...all.map(n => ({ k: "n" + n.id, n, g })), ...(g.notes.length > 2 ? [{ k: "m" + k, more: k, rest: g.notes.length - 2 }] : [])]; }) : [noteRow(!n || n.allowed ? "Nothing new." : "Windows does not let this program read the notifications.")];
  fillIn(B.list, list, o => o.note || o.k, o => {
    if (o.note) return noteEl(o); if (o.more) return el("button", { className: "link", onclick: () => { unfolded.has(o.more) ? unfolded.delete(o.more) : unfolded.add(o.more); drawPanel(); } });
    if (!o.n) { const e = el("div", { className: "from" }, el("i"), el("b", {}, o.g.name || "Windows"), el("button", { className: "round", "aria-label": "Clear these", onclick: () => gone(e.g.notes.map(n => n.id)) }, icon("cross"))); return e; }
    return el("div", { className: "note", onclick: () => { const key = noteKey(o.g) || o.g.app; if (key) say({ cmd: "go", key, name: o.g.name }); gone([o.n.id]); shutPanel(true); } }, el("div", {}, el("b"), el("time")), el("p"), el("button", { className: "round", "aria-label": "Clear", onclick: v => { v.stopPropagation(); gone([o.n.id]); } }, icon("cross")));
  }, (e, o) => {
    if (o.more) put(e, unfolded.has(o.more) ? "Show less" : "+ " + o.rest + " more"); if (o.n) { put(e.firstChild.firstChild, o.n.title); put(e.firstChild.lastChild, when(o.n.at)); put(e.children[1], o.n.text); }
    if (o.g && !o.n) { e.g = o.g; const key = noteKey(o.g), open = S.apps.find(a => a.key === key || a.name === o.g.name); if (key) want(key); const src = open && S.icons[open.key] || key && S.pics[key] || S.notePics[o.g.app]; if (e.src !== src || !e.firstChild.firstChild) { e.src = src; e.firstChild.replaceChildren(src ? el("img", { src, alt: "" }) : (o.g.name || "W").slice(0, 1).toUpperCase()); } }
  });
  drawMonth(); drawFocus();
}
const weekStart = () => { try { const l = new Intl.Locale(navigator.language), i = l.getWeekInfo ? l.getWeekInfo() : l.weekInfo; return i.firstDay % 7; } catch { return 1; } };
function drawMonth() {
  const B = buildNotes, now = new Date(); put(B.day, day.format(now)); B.fold.classList.toggle("open", calendar); B.fold.setAttribute("aria-expanded", calendar); B.month.hidden = !calendar; if (!calendar) return;
  const m = month || new Date(now.getFullYear(), now.getMonth(), 1), sig = m.getTime() + now.toDateString(); if (B.month.sig === sig) return; B.month.sig = sig;
  const go = d => () => { month = new Date(m.getFullYear(), m.getMonth() + d, 1); drawPanel(); }, first = weekStart(), from = new Date(m.getFullYear(), m.getMonth(), 1 - (m.getDay() - first + 7) % 7), name = new Intl.DateTimeFormat(undefined, { weekday: "short" });
  const cells = Array.from({ length: 42 }, (_, i) => { const d = new Date(from.getFullYear(), from.getMonth(), from.getDate() + i); return el("span", { className: (d.getMonth() === m.getMonth() ? "" : "pale") + (d.toDateString() === now.toDateString() ? " today" : "") }, String(d.getDate())); });
  B.month.replaceChildren(el("header", {}, el("button", { className: "link", onclick: () => { month = null; drawPanel(); } }, monthName.format(m)), el("button", { className: "round", "aria-label": "Month before", onclick: go(-1) }, icon("up")), el("button", { className: "round", "aria-label": "Next month", onclick: go(1) }, icon("down"))),
    el("div", { className: "days" }, ...Array.from({ length: 7 }, (_, i) => el("small", {}, name.format(new Date(2024, 0, 7 + first + i)).slice(0, 2))), ...cells)); B.month.onwheel = e => { e.stopPropagation(); go(e.deltaY < 0 ? -1 : 1)(); };
}
function drawFocus() {
  const B = buildNotes, f = S.focus; if (!B.focus) return; const sig = f ? "on" : "off" + minutes;
  if (B.focus.sig !== sig) {
    B.focus.sig = sig; const turn = d => () => { minutes = Math.min(240, Math.max(5, minutes + d)); keepWord("minutes", minutes); drawFocus(); };
    B.focus.replaceChildren(...(f ? [el("span", {}, "Focus"), el("b"), el("i", { className: "way" }, el("i")), el("button", { className: "chip", onclick: () => { S.focus = null; say({ cmd: "notes", do: "focus_end" }); drawPanel(); } }, "End")]
      : [el("button", { className: "round", "aria-label": "Shorter", onclick: turn(-5) }, "−"), el("b", {}, minutes + " min"), el("button", { className: "round", "aria-label": "Longer", onclick: turn(5) }, "+"), el("i", { className: "way none" }), el("button", { className: "chip sure", onclick: () => { S.focus = { from: Date.now(), until: Date.now() + minutes * 60000 }; say({ cmd: "notes", do: "focus", min: minutes }); drawPanel(); } }, icon("play"), "Focus")]));
  }
  if (f) { put(B.focus.children[1], leftWords()); B.focus.style.setProperty("--way", Math.min(100, (Date.now() - f.from) / (f.until - f.from) * 100) + "%"); }
}

/* ---- the icons of running programs */
function drawTray() {
  const box = $("#trayp .in"); if (!box.firstChild) box.append(el("div", { className: "icons" }), el("p", { className: "name" })); const [grid, name] = box.children, over = i => { put(name, i ? i.tip.split("\n")[0] || "No name" : "Running programs"); };
  grid.hidden = !S.tray.length; if (!grid.matches(":hover")) over(null); if (!S.tray.length) put(name, "No icons yet. They come a moment after the start.");
  fillIn(grid, S.tray, i => i.id, i => { const e = el("button", { className: "trayicon" }, el("img", { alt: "", draggable: false })), press = what => say({ cmd: "tray_press", id: i.id, what });
    e.onclick = v => { press(v.detail > 1 ? "double" : "left"); }; e.oncontextmenu = v => { v.preventDefault(); v.stopPropagation(); press("right"); }; e.onauxclick = v => { if (v.button === 1) press("middle"); }; e.onpointerenter = () => { over(e.i); press("over"); }; e.onpointerleave = () => over(null); return e;
  }, (e, i) => { e.i = i; e.setAttribute("aria-label", i.tip || "No name"); if (e.src !== i.pic) { e.src = i.pic; e.firstChild.src = i.pic; } });
}

/* ---- the mouse, the keys and what the program tells */
$("#quick").onclick = () => openPanel("quick"); $("#clock").onclick = () => openPanel("notes"); $("#tray").onclick = () => openPanel("tray");
addEventListener("pointerdown", e => { if (panel && !e.target.closest(".side.pop, #quick, #clock, #tray")) shutPanel(); }, true);
addEventListener("keydown", e => { if (panel && e.key === "Escape") { e.preventDefault(); if (panel === "quick" && part !== "main") goTo("main"); else shutPanel(); } });
addEventListener("resize", () => { if (panel) fitPanel(); });
window.chrome.webview.addEventListener("message", e => {
  const m = e.data; let draw = false;
  if (m.cover) { S.covers[m.cover[0]] = m.cover[1]; draw = panel === "quick"; const k = Object.keys(S.covers); if (k.length > 24) delete S.covers[k[0]]; }
  if (m.note_pic) { S.notePics[m.note_pic[0]] = m.note_pic[1]; draw = draw || panel === "notes"; }
  if (m.quick) { S.quick = m.quick; draw = draw || panel === "quick" && m.quick.part === part || panel === "quick" && part === "main"; }
  if (m.notes) { S.notes = m.notes; draw = draw || panel === "notes"; }
  if (m.tray) { S.tray = m.tray; draw = draw || panel === "tray"; }
  if ("focus" in m) { S.focus = m.focus; $("#clock").classList.toggle("focusing", !!m.focus); draw = draw || !!panel; }
  if ("dot" in m) { S.dot = !!m.dot; $("#clock").classList.toggle("dot", S.dot); }
  if (m.quick_says && panel === "quick") { for (const k of Object.keys(hopes)) delete hopes[k]; tellPanel(m.quick_says); }
  if (m.focus_done) { const b = $("#clock"); tipFor("focus", "Focus time is over", middle(b)); setTimeout(() => { if (tip === "focus") close_(pops.tip); }, 8000); }
  if (m.away) shutPanel(true);
  if ((m.sense || m.pics) && panel) draw = true;
  if (panel && !pops[panel].open) { if (S[panel] && openPanel.go) openPanel.go(); } else if (draw && panel) drawPanel();
  if (m.test === "quick") openPanel("quick"); if (m.test && m.test.startsWith("quick ")) { const w = m.test.slice(6); openPanel("quick", w); }
  if (m.test === "notes") openPanel("notes"); if (m.test === "trayicons") openPanel("tray"); if (m.test === "tray demo") { S.tray = S.apps.slice(0, 13).map((a, id) => ({ id, tip: a.name, pic: S.icons[a.key] })); openPanel("tray"); }
});
// For tests: the panel with everything in it, also what this PC does not have just now.
window.chrome.webview.addEventListener("message", e => { if (!e.data.test) return; if (e.data.test.startsWith("press ") && panel) { const w = e.data.test.slice(6), b = [...document.querySelectorAll("#" + panel + "p button, #" + panel + "p .note")].find(b => b.offsetWidth && (b.getAttribute("aria-label") || b.innerText.trim()) === w); return b ? b.click() : say({ cmd: "wrong", what: "no button " + w }); } if (e.data.test !== "demo quick" || !S.quick) return; const q = S.quick; S.quick = { ...q, light: 64, music: [{ app: "Spotify.exe", title: "A long song title that does not fit", artist: "Somebody", cover: "x", playing: true, next: true, prev: false }, { app: "x.exe", title: "b", artist: "", cover: "y", playing: false, next: false, prev: false }] }; part = "main"; drawPanel(); });
