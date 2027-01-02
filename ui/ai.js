/* ---- IVY AI: the real Claude app in this window. This page keeps a place free for it and says how it is doing; what is in
   Claude's window, neither the page nor the program knows. */
const AIC = () => S.cfg.ai, AIS = () => S.claude || {};
const aiDo = (what, o) => send("claude", { do: what, ...o });
const AIICON = '<path d="M20.500 11.200a8.500 7.400 0 0 1-11.800 6.900L4 19.700l1.400-3.900a6.900 6.900 0 0 1-1.900-4.600 8.500 7.400 0 0 1 17 0z"/><path d="M12 7.300l1.100 2.800 2.800 1.100-2.800 1.100L12 15.100l-1.100-2.800-2.800-1.100 2.800-1.100z"/>';
let aiWired = false, aiSaid = "", aiKey = "";

const aiWords = () => ({ in: [true, "Claude is here"], out: [null, "Claude is in its own window"], starting: [null, "Opening Claude…"], closed: [null, "Claude is closed"], missing: [null, "Claude is not installed"] })[AIS().step] || null;
// Nothing of this page can lie in front of Claude, so it makes room for the search and for the menu of a small window.
const aiFree = () => view === "ai" && (AIC().inside || AIS().over) && AIS().step !== "missing" && !$("#finder").open && !document.body.classList.contains("menuopen");

function wireAi() {
  if (aiWired) return; aiWired = true;
  new ResizeObserver(sendAi).observe($("#aiplace"));
  new MutationObserver(sendAi).observe($("#finder"), { attributes: true, attributeFilter: ["open"] });
  new MutationObserver(sendAi).observe(document.body, { attributes: true, attributeFilter: ["class", "data-view"] });
}
// Tells the program where the place is, in real pixels, or that it cannot be seen.
function sendAi() {
  if (!S || !aiWired) return; dressClaude(); const r = $("#aiplace").getBoundingClientRect(), k = devicePixelRatio;
  const v = aiFree() && r.width > 60 ? [r.left * k, r.top * k, r.width * k, r.height * k].map(Math.round) : null;
  const key = JSON.stringify([v, view === "ai"]); if (key === aiSaid) return; aiSaid = key; if (v || view === "ai") aiDo("slot", { v, calm: !!more().still });
}
const aiStart = () => flip("Open Claude when I open this page", AIC().start, v => { AIC().start = v; aiDo("start", { v }); });
/* Claude wears the theme: whenever the place, a color or the glass changed, it gets a new parcel (aiglass.js). */
let aiPlace = null, aiLook = "", aiLookT = 0;
function dressClaude() {
  if (!S || !AIC().dress || !aiWired) return; if (view === "ai" && AIS().step === "in") { const r = $("#aiplace").getBoundingClientRect(); if (r.width > 60) aiPlace = [r.left, r.top, r.width, r.height]; }
  // At most eight times a second, and always once more at the end: so it follows while a slider is pulled.
  aiLookT ||= setTimeout(() => { aiLookT = 0; if (!S || !aiPlace || !AIC().dress) return; const v = claudeLook(aiPlace), key = JSON.stringify(v); if (key === aiLook) return; aiLook = key; aiDo("look", { v }); }, 120);
}
// Said in the bar at the top: Claude would lie over a message at the foot of the window.
let aiNote = "", aiNoteT = 0; const aiMod = () => !!S.claude_mod;
const dressing = v => { const had = aiMod(); AIC().dress = v; aiLook = ""; aiDo("dress", { v }); dressClaude(); aiNote = !v ? "Claude has its own look again" : had ? "Claude wears your theme in every chat" : "On. Restart Claude once, and every chat joins in"; clearTimeout(aiNoteT); aiNoteT = setTimeout(() => { aiNote = ""; if (view === "ai") drawAi(); }, 12000); if (view === "ai") drawAi(); else toast(aiNote); };
// The same switch on the page of the themes.
const syncSwitch = () => flip("Sync the theme with Claude", !!AIC().dress, dressing, "While the Claude app is in IVY AI, all its Claude Code chats wear this theme and its glass, and follow every change.");
function drawAi() {
  const page = $("#pai"), s = AIS(), step = s.step || "", over = !!s.over, inside = (AIC().inside || over) && step !== "missing", key = JSON.stringify([step, s.need, inside, over, aiMod(), AIC().start, AIC().dress, aiNote]);
  page.classList.toggle("inside", inside); page.classList.toggle("target", over); document.body.classList.toggle("aiin", inside);
  if (key !== aiKey || !page.children.length) {
    aiKey = key; const w = aiWords(), need = (s.need || []).map(n => Math.ceil(n / devicePixelRatio));
    const say = over ? ["Let go, and Claude snaps in", "Like a magnet. Carry it out of this window to let it float."] : s.need ? ["Claude needs a little more room", `Make this window bigger: the place for Claude has to be at least ${need[0]} × ${need[1]}. Ctrl + B makes the menu smaller.`] : step === "closed" ? ["Claude is closed", "Your chats are safe. Open it and go on where you were."] : step === "starting" ? ["Opening Claude…", "This takes a few seconds."] : ["", ""];
    const bar = el("div", { id: "aibar" }, icon("ai"), el("b", {}, "IVY AI"), el("span", { className: "state", role: "status" }, el("i", { className: "dot" + (w && w[0] ? " ok" : "") }), el("span", {}, aiNote || (w ? w[1] : ""))), Object.assign(flip("Sync theme", !!AIC().dress, dressing), { title: "Claude wears the theme and the glass of IVY Toolbox while it is in here, in every Claude Code chat" }), button("Pull it out", () => aiDo("out")));
    bar.lastChild.style.display = step === "closed" || step === "starting" ? "none" : ""; bar.lastChild.title = "Claude gets its own window back, where it was before. Or drag it out at its top, and drop it on this window to bring it back.";
    const place = $("#aiplace") || el("div", { id: "aiplace" });
    place.replaceChildren(...(say[0] ? [icon("ai"), el("h2", {}, say[0]), el("p", {}, say[1]), ...(step === "closed" ? [button("Open Claude", () => aiDo("open"), "btn main"), aiStart()] : [])] : []));
    const there = step === "out" || step === "in";
    const card = el("div", { className: "tool", id: "aicard" }, step === "missing"
      ? setBox("Claude is not installed on this PC", el("p", {}, "Install the Claude app and sign in there. Then this page can hold it, with your chats and Claude Code."), el("div", { className: "tools" }, button("Get Claude", () => aiDo("get"), "btn main")))
      : setBox("Claude, right here in IVY Toolbox", el("p", {}, "This page can hold the real Claude app: the same chats, Claude Code, sign-in and settings as always. Only its window moves in here."),
        el("div", { className: "tools" }, button(there ? "Bring Claude in here" : "Open Claude in here", () => { AIC().inside = true; aiDo("in"); drawAi(); }, "btn main")), aiStart(), syncSwitch(), ...(aiMod() && !AIC().dress ? [button("Remove the mod from Claude Code", () => aiDo("undress"))] : []),
        el("p", { className: "hint" }, "Or take Claude's window at its top and drop it on this one: it snaps in like a magnet. You can pull it out again at any time. On other pages it hides and keeps working. IVY Toolbox only moves the window: it never reads your chats.")));
    page.replaceChildren(bar, place, card);
  }
  wireAi(); sendAi();
}
let aiFrom = null; // the page that was open before Claude was carried over this window
function claudeNews(c) {
  const a = AIS(), was = JSON.stringify([a, AIC(), aiMod()]); S.claude = c.state; S.cfg.ai = c.cfg; S.claude_mod = c.mod; if (was === JSON.stringify([AIS(), AIC(), aiMod()])) return; const b = AIS(); dots();
  if (b.over && !a.over && view !== "ai") { aiFrom = view; return go("ai", true); }
  // Carried away again: back to where the user was.
  if (!b.over && a.over && !AIC().inside && aiFrom) { const v = aiFrom; aiFrom = null; if (view === "ai") return go(v, true); } if (AIC().inside) aiFrom = null;
  if (view === "ai") { drawAi(); if (b.landed !== a.landed && b.step === "in") aiSnapped(); }
}
// It has arrived: a ring and a few sparks around it, as with the phone.
function aiSnapped() {
  if (more().still) return; const page = $("#pai"), e = $("#aiplace"); e.classList.remove("snap"); void e.offsetWidth; e.classList.add("snap");
  const r = e.getBoundingClientRect(), o = page.getBoundingClientRect(), f = el("div", { className: "sparks" });
  for (let i = 0; i < 34; i++) { const side = i % 4, t = Math.random(), x = side === 0 ? 0 : side === 1 ? r.width : t * r.width, y = side === 2 ? 0 : side === 3 ? r.height : t * r.height, d = 20 + Math.random() * 50, s = el("i"); s.style.cssText = `left:${r.left - o.left + x}px;top:${r.top - o.top + y}px;--x:${side === 0 ? -d : side === 1 ? d : (Math.random() - .5) * 60}px;--y:${side === 2 ? -d : side === 3 ? d : (Math.random() - .5) * 60}px;--d:${Math.random() * .12}s;--s:${5 + Math.random() * 7}px`; f.append(s); }
  page.append(f); setTimeout(() => { f.remove(); e.classList.remove("snap"); }, 1000);
}
