/* ---- IVY AI: the real Claude app in this window. This page keeps a place free for it and says how it is doing; what is in
   Claude's window, neither the page nor the program knows. */
const AIC = () => S.cfg.ai, AIS = () => S.claude || {};
const aiDo = (what, o) => send("claude", { do: what, ...o });
const AIICON = '<path d="M20.500 11.200a8.500 7.400 0 0 1-11.800 6.900L4 19.700l1.400-3.900a6.900 6.900 0 0 1-1.900-4.600 8.500 7.400 0 0 1 17 0z"/><path d="M12 7.300l1.100 2.800 2.800 1.100-2.800 1.100L12 15.100l-1.100-2.800-2.800-1.100 2.800-1.100z"/>';
let aiWired = false, aiSaid = "", aiKey = "";

const aiWords = () => ({ in: [true, "Claude is here"], out: [null, "Claude is in its own window"], starting: [null, "Opening Claude…"], closed: [null, "Claude is closed"], missing: [null, "Claude is not installed"] })[AIS().step] || null;
// Nothing of this page can lie in front of Claude, so it makes room for the search and for the menu of a small window.
const aiFree = () => view === "ai" && AIC().inside && AIS().step !== "missing" && !$("#finder").open && !document.body.classList.contains("menuopen");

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
  const key = JSON.stringify([v, view === "ai"]); if (key === aiSaid) return; aiSaid = key; if (v || view === "ai") aiDo("slot", { v });
}
const aiStart = () => flip("Open Claude when I open this page", AIC().start, v => { AIC().start = v; aiDo("start", { v }); });
/* Claude wears the theme: whenever the place, a color or the glass changed, it gets a new parcel (aiglass.js). */
let aiPlace = null, aiLook = "", aiLookT = 0;
function dressClaude() {
  if (!S || !AIC().dress || !aiWired) return; if (view === "ai") { const r = $("#aiplace").getBoundingClientRect(); if (r.width > 60) aiPlace = [r.left, r.top, r.width, r.height]; }
  clearTimeout(aiLookT); aiLookT = setTimeout(() => { if (!aiPlace || !AIC().dress) return; const v = claudeLook(aiPlace), key = JSON.stringify(v); if (key === aiLook) return; aiLook = key; aiDo("look", { v }); }, 260);
}
// Said in the bar at the top: Claude would lie over a message at the foot of the window.
let aiNote = "", aiNoteT = 0;
const dressing = v => { AIC().dress = v; aiLook = ""; aiDo("dress", { v }); dressClaude(); aiNote = v ? "On. Chats that are open now put it on after Claude was restarted" : "Claude has its own look again"; clearTimeout(aiNoteT); aiNoteT = setTimeout(() => { aiNote = ""; if (view === "ai") drawAi(); }, 12000); drawAi(); };
function drawAi() {
  const page = $("#pai"), s = AIS(), step = s.step || "", inside = AIC().inside && step !== "missing", key = JSON.stringify([step, s.need, inside, AIC().start, AIC().dress, aiNote]);
  page.classList.toggle("inside", inside); document.body.classList.toggle("aiin", inside);
  if (key !== aiKey || !page.children.length) {
    aiKey = key; const w = aiWords(), need = (s.need || []).map(n => Math.ceil(n / devicePixelRatio));
    const say = s.need ? ["Claude needs a little more room", `Make this window bigger: the place for Claude has to be at least ${need[0]} × ${need[1]}. Ctrl + B makes the menu smaller.`] : step === "closed" ? ["Claude is closed", "Your chats are safe. Open it and go on where you were."] : step === "starting" ? ["Opening Claude…", "This takes a few seconds."] : ["", ""];
    const bar = el("div", { id: "aibar" }, icon("ai"), el("b", {}, "IVY AI"), el("span", { className: "state", role: "status" }, el("i", { className: "dot" + (w && w[0] ? " ok" : "") }), el("span", {}, aiNote || (w ? w[1] : ""))), el("button", { className: "btn", "aria-pressed": !!AIC().dress, title: "Claude takes on the colors and the glass of this window while it is in here", onclick: () => dressing(!AIC().dress) }, "My theme"), button("Pull it out", () => aiDo("out")));
    bar.lastChild.style.display = step === "closed" || step === "starting" ? "none" : ""; bar.lastChild.title = "Claude gets its own window back, where it was before. Dragging it out at its top works, too.";
    const place = $("#aiplace") || el("div", { id: "aiplace" });
    place.replaceChildren(...(say[0] ? [icon("ai"), el("h2", {}, say[0]), el("p", {}, say[1]), ...(step === "closed" ? [button("Open Claude", () => aiDo("open"), "btn main"), aiStart()] : [])] : []));
    const there = step === "out" || step === "in";
    const card = el("div", { className: "tool", id: "aicard" }, step === "missing"
      ? setBox("Claude is not installed on this PC", el("p", {}, "Install the Claude app and sign in there. Then this page can hold it, with your chats and Claude Code."), el("div", { className: "tools" }, button("Get Claude", () => aiDo("get"), "btn main")))
      : setBox("Claude, right here in IVY Toolbox", el("p", {}, "This page can hold the real Claude app: the same chats, Claude Code, sign-in and settings as always. Only its window moves in here."),
        el("div", { className: "tools" }, button(there ? "Bring Claude in here" : "Open Claude in here", () => { AIC().inside = true; aiDo("in"); drawAi(); }, "btn main")), aiStart(), flip("Claude wears my theme and glass in here", !!AIC().dress, v => dressing(v), "Code chats only. Adds a small mod to Claude Code; off removes it again."),
        el("p", { className: "hint" }, "You can pull it out again at any time. On other pages it hides and keeps working. IVY Toolbox only moves the window: it never reads your chats.")));
    page.replaceChildren(bar, place, card);
  }
  wireAi(); sendAi();
}
function claudeNews(c) { const was = JSON.stringify([AIS(), AIC()]); S.claude = c.state; S.cfg.ai = c.cfg; if (was === JSON.stringify([AIS(), AIC()])) return; dots(); if (view === "ai") drawAi(); }
