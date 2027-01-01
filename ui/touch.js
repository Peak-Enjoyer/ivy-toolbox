/* ---- IVY Touch: the phone in a window. This page pairs it, opens it and says what is wrong; the window itself is scrcpy's. */
const T = () => S.cfg.touch, TS = () => S.touch || {};
const touchDo = (what, o) => send("touch", { do: what, ...o });
const saveTouch = () => touchDo("set", { v: T() });
const phoneName = () => TS().name || "your phone";
const PHONEPIC = '<svg viewBox="0 0 120 230" aria-hidden="true"><rect x="4" y="4" width="112" height="222" rx="20" fill="#0b0b12" stroke="currentColor" stroke-width="3"/><rect class="glass" x="11" y="11" width="98" height="208" rx="14"/><circle cx="60" cy="22" r="3.200" fill="#0b0b12"/><g fill="#fff" fill-opacity=".82"><rect x="22" y="150" width="16" height="16" rx="5"/><rect x="42.700" y="150" width="16" height="16" rx="5"/><rect x="63.300" y="150" width="16" height="16" rx="5"/><rect x="84" y="150" width="16" height="16" rx="5"/></g><rect x="24" y="186" width="72" height="14" rx="7" fill="#fff" fill-opacity=".34"/><path class="finger" d="M58 96v-20a5.500 5.500 0 0 1 11 0v15l13 3.500c4 1 6 4 5.400 8l-2 12c-.8 5-4.400 8-9.400 8H66c-3.500 0-6-1.500-8-4.500L48 103c-3-5 3-9 6.500-5.500z" fill="#fff" stroke="#0b0b12" stroke-width="2"/></svg>';
const TSIDES = [["left", "Left"], ["mid", "Middle"], ["right", "Right"]];
const LEVELNAMES = { light: "Light", fair: "Fair", good: "Good", fine: "Very good", best: "Best" };
let tCode = "", tAt = "", tMade = null, tSaid = "", tWired = false, tWheel = 0;

function touchWords() {
  const s = TS();
  if (s.load != null) return [null, "Getting scrcpy… " + s.load + "%"];
  if (!s.engine) return [null, "Not set up yet"];
  if (!s.paired) return [null, "No phone paired yet"];
  if (s.input === false) return [false, "The phone ignores mouse and keyboard"];
  if (s.step === "open") return [true, s.name + (s.recording ? " · recording" : " · window open")];
  if (s.trouble) return [false, { debug_off: "Wireless debugging is off", gone: "Phone not found", offline: "This PC has no network", refused: "The phone forgot this PC" }[s.trouble] || "Something is wrong"];
  if (s.step === "looking" || s.step === "connecting") return [null, "Looking for " + phoneName() + "…"];
  return [s.here ? true : null, s.here ? s.name + " is ready" : "Window closed"];
}

/* what to tap on the phone */
const path = (...l) => el("b", {}, l.join(" → "));
const steps = (...l) => el("ol", { className: "steps" }, ...l.map(x => el("li", {}, ...(Array.isArray(x) ? x : [x]))));
const DEV = ["Settings", "Additional settings", "Developer options"];
const switchOn = () => steps(["On the phone, open ", path(...DEV), "."], ["Tap ", path("Wireless debugging"), " and turn on the switch at the top."], ["If Android asks about this network, tick ", path("Always allow on this network"), ", then ", path("Allow"), "."]);
const quickTile = () => el("p", { className: "hint" }, "Quicker next time: in Developer options, open ", path("Quick settings developer tiles"), " and turn on ", path("Wireless debugging"), ". Then it is one tap in the menu you pull down from the top.");
const TROUBLE = {
  debug_off: () => ["Wireless debugging is off on " + phoneName(), "The phone is in your Wi-Fi, but it does not let the PC in. Android turns this off when the phone restarts, and sometimes when it changes Wi-Fi.", switchOn(), quickTile()],
  gone: () => ["Cannot find " + phoneName() + " in your Wi-Fi", "One of these is the reason:", steps(["The phone is off, or its ", path("Wi-Fi"), " is. Turn it on."], "It is in another Wi-Fi than this PC, or in the guest network. Both have to be in the same one.", ["Wireless debugging is off, for example after a restart: ", path(...DEV, "Wireless debugging"), "."])],
  offline: () => ["This PC has no network", "Connect the PC to your Wi-Fi. The phone is found again by itself."],
  refused: () => [phoneName() + " does not know this PC any more", "That happens when paired devices were removed on the phone, or the phone was reset. Pair it once more; it takes a moment.", el("div", { className: "tools" }, button("Pair again", () => touchDo("pair"), "btn main"))],
  engine: s => ["scrcpy could not be fetched", s.detail, el("div", { className: "tools" }, button("Try again", () => touchDo("fetch"), "btn main"))],
  strange: s => ["The phone's window did not open", (s.detail || "scrcpy ended without saying why.") + " Often it helps to turn wireless debugging on the phone off and on again.", el("div", { className: "tools" }, button("Try again", () => touchDo("open"), "btn main"))],
};
const troubleBox = ([title, text, ...rest]) => el("section", { className: "box warn" }, el("h2", {}, title), el("p", {}, text), ...rest);
const inputBox = () => troubleBox(["One more switch, or the phone ignores your mouse and keyboard", "Phones by Xiaomi and POCO have a second switch for this. It counts for Wi-Fi too.",
  steps(["On the phone, open ", path(...DEV), "."], ["Turn on ", path("USB debugging (Security settings)"), ". The phone may ask you to sign in to your Xiaomi account and shows a few warnings with a countdown: tap ", path("Next"), " and then ", path("Accept"), "."], "Restart the phone.", "Turn wireless debugging on again: a restart switches it off."),
  el("div", { className: "tools" }, button("I have done that", () => { touchDo("close"); touchDo("open"); }))]);

/* the first two steps: scrcpy, then pairing */
function touchSetup() {
  const s = TS();
  return el("div", { className: "welcome box" }, el("h2", {}, "Your phone in a window on this PC"),
    el("p", {}, "See it, tap with the mouse and type with this keyboard, all over your Wi-Fi. Nothing is installed on the phone."),
    el("p", {}, "The picture comes from scrcpy, a free and open program by Genymobile. IVY Touch gets its official version " + S.touch_about.scrcpy + " from GitHub (12 MB), checks that it is the real one, and keeps it in its own folder."),
    s.trouble === "engine" ? el("p", { style: "color:var(--warn)" }, s.detail) : "",
    s.load != null ? el("div", { className: "bar", role: "progressbar", "aria-valuenow": s.load }, el("i", { style: `width:${s.load}%` })) : el("div", { className: "tools" }, button(s.trouble === "engine" ? "Try again" : "Get scrcpy", () => touchDo("fetch"), "btn main")));
}
function touchPair() {
  const p = TS().pair || {}, code = el("input", { type: "text", inputMode: "numeric", maxLength: 7, className: "text code", placeholder: "000000", value: tCode, "aria-label": "The six digits" });
  const at = el("input", { type: "text", className: "text", placeholder: "192.168.1.20:41235", value: tAt, "aria-label": "Address on the phone" }), go = () => touchDo("code", { v: tCode, at: tAt });
  code.oninput = () => { tCode = code.value.replace(/\D/g, "").slice(0, 6); if (tCode.length === 6 && p.seen && !p.busy) go(); }; at.oninput = () => tAt = at.value; code.onkeydown = at.onkeydown = e => { if (e.key === "Enter") go(); };
  if (!p.on) return el("div", { className: "welcome box" }, el("h2", {}, "Pair your phone"), el("p", {}, "You do this once. After that the phone is found by itself, also when its address changes."), el("p", {}, "The phone and this PC have to be in the same Wi-Fi."), el("div", { className: "tools" }, button("Start pairing", () => touchDo("pair"), "btn main")));
  const [n, d] = p.qr, sq = el("div", { className: "qr" }); sq.innerHTML = `<svg viewBox="-3 -3 ${n + 6} ${n + 6}" shape-rendering="crispEdges" role="img" aria-label="Code to scan with the phone"><path fill="#fff" d="M-3-3h${n + 6}v${n + 6}h-${n + 6}z"/><path d="${d}"/></svg>`;
  return el("div", { className: "pairing" },
    el("section", { className: "box" }, el("h2", {}, "First, on the phone"), switchOn(), el("p", { className: "hint" }, "No Developer options? Open ", path("Settings", "About phone"), " and tap ", path("OS version"), " seven times.")),
    el("section", { className: "box" }, el("h2", {}, "Then scan this"), el("p", { className: "hint", style: "margin-top:0" }, "On the same page of the phone, tap ", path("Pair device with QR code"), " and point the phone at this. Take the scanner that opens there, not the camera: that one takes the code for a Wi-Fi network."), sq),
    el("section", { className: "box" }, el("h2", {}, "Or type the code"), el("p", { className: "hint", style: "margin-top:0" }, "Tap ", path("Pair device with pairing code"), " instead. Leave that window open and type its six digits here."), code,
      el("div", { className: "state", role: "status" }, el("i", { className: "dot" + (p.seen ? " ok" : "") }), el("span", {}, p.busy ? "Pairing…" : p.seen ? "The phone is waiting for the code" : "Waiting for the phone to show a code")),
      p.error ? el("p", { className: "wrong", role: "alert" }, p.error) : "",
      el("details", { className: "more", open: !!tAt }, el("summary", {}, "The phone is not found?"), el("p", { className: "hint", style: "margin-top:0" }, "Type the address that stands below the six digits, with the number after the colon."), at),
      el("div", { className: "tools" }, button("Pair", go, "btn main"), button("Cancel", () => { tCode = tAt = ""; touchDo("pair_stop"); }))));
}

/* the phone: how it is doing, its window, its buttons */
function touchHome() {
  const s = TS(), open = s.step === "open", busy = s.step === "looking" || s.step === "connecting", nice = k => k.split("+").join(" + "), hold = T().hold === "lalt" ? "Left Alt" : "Right Ctrl", key = (k, t) => el("div", {}, el("span", {}, t), el("kbd", {}, k));
  const pic = el("div", { className: "phonepic" + (open ? " on" : "") }); pic.innerHTML = PHONEPIC;
  const press = (v, t) => { const b = button(t, () => touchDo("key", { v })); b.disabled = !open; return b; };
  const say = open ? [s.name, s.picture] : busy ? ["Looking for " + phoneName() + "…", "Its window opens as soon as it answers."] : [s.name || "Your phone", s.here ? "It is in your Wi-Fi and ready." : s.here === false ? "It does not answer right now. You can open its window anyway: it comes up as soon as the phone is there." : "Checking whether it is there…"];
  return [el("div", { id: "tstage", className: "room" }, pic, el("div", { className: "say" }, el("h1", {}, say[0]), el("p", {}, say[1]),
      el("div", { className: "tools" }, open || busy ? button(open ? "Close the window" : "Stop looking", () => touchDo("close")) : button("Open phone window", () => touchDo("open"), "btn main"), ...(open && !s.inside ? [button("Put it in this window", () => touchDo("in", { v: s.side })), button("Bring to front", () => touchDo("open"))] : []), ...(open && s.inside ? [button("Let it float", () => touchDo("out"))] : [])),
      open ? el("p", { className: "small", id: "tdelay" }, delayWords()) : el("p", { className: "small" }, s.inside ? "It opens inside this window." : "You can drag its window into this one: it snaps in on the left, in the middle or on the right."))),
    ...(askCode(s) ? [el("section", { className: "box", id: "tcode" }, lockBox(s, true))] : []),
    ...(s.input === false ? [inputBox()] : []), ...(s.trouble && TROUBLE[s.trouble] ? [troubleBox(TROUBLE[s.trouble](s))] : []),
    ...(s.slow_band && !more().fastenough ? [el("section", { className: "box" }, el("h2", {}, "It can be smoother: this PC is in the slow part of your Wi-Fi"), el("p", {}, "The PC uses 2.4 GHz, which is slow and shared with Bluetooth and the neighbours. That makes the picture stutter now and then. Click the Wi-Fi symbol next to the clock in Windows and choose the network your phone is in, or the one with 5G or 5 GHz in its name."),
      el("div", { className: "tools" }, button("Do not show this again", () => { more().fastenough = true; saveUi(); drawTouch(); })))] : []),
    ...(s.lowered ? [el("section", { className: "box" }, el("h2", {}, "Picture lowered for a while"), el("p", {}, "The Wi-Fi was too slow for more. After some smooth minutes it goes up again by itself, the next time you open the window."))] : []),
    ...(s.slow ? [troubleBox(["The connection struggles", "The phone answers slowly, so the picture may stutter. A lower quality helps, or being closer to the router.", el("div", { className: "tools" }, button("Pick the quality by itself", () => { T().quality = "auto"; saveTouch(); drawTouch(); }, "btn main"))])] : []),
    el("section", { className: "box" }, el("h2", {}, "Buttons"), el("div", { className: "tools" }, press("back", "Back"), press("home", "Home"), press("recent", "Recent apps"), press("quieter", "Quieter"), press("louder", "Louder"), press("power", "Power")),
      el("div", { className: "tools" }, press("shot", "Screenshot"), press("record", s.recording ? "Stop recording" : "Record the screen"), button("Open pictures", () => touchDo("folder", { v: "Pictures" })), button("Open recordings", () => touchDo("folder", { v: "Videos" })))),
    el("section", { className: "box" }, el("h2", {}, "How to use it"), el("div", { className: "keys" }, key("Click", "Tap"), key("Hold the button down", "Long-press"), key("Drag", "Swipe"), key("Wheel", "Scroll"), key("Ctrl + drag", "Zoom with two fingers"), key("Wheel on the bar beside it", "The phone's volume"), key("Right-click", "Back"), key("Press the wheel", "Home"), key("Click a text field, then type", "Write with this keyboard"), key("Ctrl + C, Ctrl + V", "Copy and paste, both ways"), key("Drop a file on the window", "Send it to the phone's Downloads"), key(nice(T().key || "not set"), "Open or close the window")),
      el("details", { className: "more" }, el("summary", {}, "More keys in the phone's window"), el("div", { className: "keys" }, key(hold + " + H", "Home"), key(hold + " + B", "Back"), key(hold + " + S", "Recent apps"), key(hold + " + ↑ ↓", "Volume"), key(hold + " + P", "Power button"), key(hold + " + O", "Phone's own screen dark"), key(hold + " + Shift + O", "Phone's own screen on again"), key(hold + " + N", "Notifications"), key(hold + " + R", "Turn the phone's picture"), key("F11", "Full screen")))),
    ...(s.inside && !besidePanel() ? [el("section", { className: "box", id: "tset" })] : []),
    el("p", { className: "hint" }, "Apps for banking and films may show a black picture. That is their own protection.")];
}
const delayWords = () => { const d = TS().delay; return d == null ? "" : `The phone answers in ${d} ms` + (d <= 60 ? ": very quick" : d <= 150 ? ": good" : d <= 280 ? ": a little slow" : ": slow"); };

// Somebody is typing the code: the page is not drawn anew under their hands.
const typingCode = () => { const e = document.activeElement; return !!e && e.type === "password" && !!e.value; };
// Asked for at the top of the page when the power button would need it.
const askCode = s => !["", "saved", "unsure", "covered"].includes(s.lock || "") && !more().nocode;
// The code goes straight to the program and is not kept here.
function lockBox(s, top) {
  const say = { wrong: "That is not the code of your phone. It was not saved.", odd: "Four or more digits or plain letters, please. A pattern cannot be sent.", closed: "The phone stayed locked with the saved code, so it is not tried again. Type it once more.", covered: "Something was in front of the lock screen, such as a call or an alarm. Nothing was typed.", saved: "Saved. The phone says it is the right code.", unsure: "Saved. Whether it is right shows the first time you use it: the phone could not be asked." }[s.lock], bad = ["wrong", "odd", "closed"].includes(s.lock);
  const i = el("input", { type: "password", className: "text", placeholder: "Code of your lock screen", autocomplete: "off", maxLength: 32, "aria-label": "Code of your lock screen" }), save = () => { const v = i.value; i.value = ""; if (v) touchDo("code_save", { v }); };
  i.onkeydown = e => { if (e.key === "Enter") save(); };
  i.onblur = () => setTimeout(() => { if (tLate && !tHeld && !typingCode()) { tLate = false; if (view === "touch") drawTouch(); } }, 60);
  const ask = !s.code || s.lock === "closed";
  return el("div", {}, el(top ? "h2" : "h3", {}, top && s.lock === "none" ? "To open the phone with the power button, IVY needs its code" : "Open the phone with the power button"), el("p", { className: "hint", style: "margin-top:0" }, ask ? "Type the code of your lock screen once. The power button beside the phone then wakes and opens it." : "The power button beside the phone wakes and opens it, and puts it to sleep when it is open."),
    ...(ask ? [i, el("div", { className: "tools" }, button("Save the code", save, "btn main"), ...(s.code ? [button("Forget the code", () => touchDo("code_forget"))] : []), ...(top ? [button("Not now", () => { more().nocode = true; saveUi(); drawTouch(); })] : []))] : [el("div", { className: "tools" }, button("Forget the code", () => touchDo("code_forget")))]),
    say ? el("p", { className: bad ? "wrong" : "hint", role: "status" }, say) : "", el("p", { className: "hint" }, "It is kept encrypted for your Windows account on this PC only. Whoever can use this PC while you are signed in can then open your phone, too."));
}
function drawTouchSide() {
  const c = T(), s = TS(), box = $("#tset") || $("#tside");
  // Drawn anew only when something in it is different: a switch must not be replaced under the finger.
  const look = () => JSON.stringify([c, s.inside, s.side, s.paired, s.name, s.key_ok, s.top, s.front, s.dark, s.code, s.lock]); if (box.children.length && box.dataset.for === look()) return; box.dataset.for = look();
  const y = box.scrollTop, set = (k, v) => { c[k] = v; saveTouch(); if (["typing", "hold", "flow"].includes(k)) return drawTouch(); box.dataset.for = look(); }, r = S.touch_about.rate;
  const pick = (label, k, list, note) => el("div", {}, field(label, list, String(c[k]), v => set(k, typeof c[k] === "number" ? +v : v)), note ? el("p", { className: "hint", style: "margin-top:-4px" }, note) : "");
  box.replaceChildren(
    el("h3", {}, "Picture"),
    pick("Quality", "quality", [["auto", "Automatic"], ...S.touch_about.levels.map(l => [l[0], `${LEVELNAMES[l[0]]} (${l[2]} Mbit/s)`])], "Automatic starts with what worked last time, goes down when the Wi-Fi struggles and up again after some smooth minutes."),
    pick("Sharpness", "size", [["0", "Fits the quality"], ["1024", "1024 pixels"], ["1280", "1280 pixels"], ["1600", "1600 pixels"], ["1920", "1920 pixels"], ["2400", "2400 pixels"], ["1", "Everything the phone has"]], "How many pixels the long side has. Fewer are quicker."),
    pick("Smoothness", "fps", [["0", "Fits the quality"], ...[30, 60, 90, 120].map(n => [String(n), `${n} pictures a second`])], "Your main monitor shows " + r + " a second."),
    el("h3", {}, "Window"),
    field("Where the phone is", [["", "Floats on its own"], ...TSIDES.map(([k, t]) => [k, "In this window: " + t.toLowerCase()])], s.inside ? s.side : "", v => touchDo(v ? "in" : "out", { v })), el("p", { className: "hint", style: "margin-top:-4px" }, "Or drag its window in and out."), flip(s.inside ? "Keep IVY Toolbox in front" : "Always on top", s.inside ? s.front : s.top, () => touchDo("key", { v: "pin" }), (s.inside ? "This window with the phone in it stays" : "The phone stays") + " in front of other windows. Also with the pin on the bar."), flip("Start in full screen", c.full, v => set("full", v), "F11 goes in and out at any time."),
    flip("Remember size and position", c.keep, v => set("keep", v), "Opens where you left it."), flip("Buttons next to the window", c.bar, v => set("bar", v), "Back, Home, Recent apps, power, dark screen, brightness, screenshot, recording, full screen and the pin. The wheel on it turns the phone's volume."),
    el("h3", {}, "Phone"),
    flip("Its own screen stays dark", s.dark, () => touchDo("key", { v: "dark" }), "Saves battery, and nobody reads along. You see everything here."), flip("Keep it awake", c.awake, v => set("awake", v), "It does not lock itself while the window is open."), flip("Sound on the PC", c.sound, v => set("sound", v), "The phone itself is silent meanwhile."),
    pick("Against stutter", "flow", [["steady", "Steady sound"], ["film", "For films: picture and sound together"], ["quick", "As quick as possible"]], { steady: "The sound comes 0.2 seconds later, and short pauses of the Wi-Fi are hardly heard.", film: "Picture and sound both wait a little, so lips and voices match. The phone reacts to clicks a bit later.", quick: "Nothing waits. In weak Wi-Fi the sound stutters and its pitch wavers." }[c.flow]),
    pick("Typing", "typing", [["text", "As text"], ["keys", "Like a keyboard on the phone"]], c.typing === "keys" ? "For games and for every sign. Its layout has to be set on the phone once: open the keyboard page with " + (c.hold === "lalt" ? "Left Alt" : "Right Ctrl") + " + K in the phone's window." : "Works right away with your PC's layout."),
    lockBox(s),
    el("h3", {}, "Shortcuts"),
    keyRow(c.key || "Alt+T", "touch_key", k => c.key = k, s.key_ok === false ? "Another program already uses this one. Click to pick another." : "From anywhere on the PC.", "Open or close the phone"),
    pick("Key held for more shortcuts", "hold", [["rctrl", "Right Ctrl"], ["lalt", "Left Alt"]], c.hold === "lalt" ? "Alt+H, Alt+W, Alt+C and Alt+X belong to your lights and do not reach the phone." : "Does not get in the way of your other shortcuts."),
    el("h3", {}, "The phone itself"),
    el("div", { className: "tools" }, ...(s.paired ? [button("Pair another phone", () => touchDo("pair")), button("Forget this phone", () => { if (confirm("Forget " + phoneName() + "? To use it again, pair it once more.")) touchDo("forget"); })] : [])),
    el("p", { className: "hint" }, "Picture and control by scrcpy " + S.touch_about.scrcpy + ", free software under the Apache License 2.0. ", el("button", { className: "link", onclick: () => touchDo("licence") }, "Read the licence")));
  box.scrollTop = y;
}
function drawTouch() {
  if (!S) return; if (tHeld || typingCode()) { tLate = true; return; } const old = $("#tset"), s = TS(), main = $("#tmain"), y = main.scrollTop, ready = s.engine && s.paired && !(s.pair || {}).on;
  $("#ptouch").classList.toggle("new", !ready);
  main.replaceChildren(...(!s.engine ? [touchSetup()] : ready ? touchHome() : [touchPair()]));
  if (!ready && s.input === false) main.append(inputBox());
  // The settings below the phone stay the same ones, too.
  const box = $("#tset"); if (old && box && old !== box) box.replaceWith(old);
  if (ready) drawTouchSide(); main.scrollTop = y; layoutSlot();
}

/* the place for the phone in this window. Its picture is a window of its own that lies exactly on it. */
const SLOTKEYS = [["back", "Back", '<path d="M14.500 5.500L8 12l6.500 6.500"/>'], ["home", "Home", '<circle cx="12" cy="12" r="6.600"/>'], ["recent", "Recent apps", '<rect x="6.200" y="6.200" width="11.600" height="11.600" rx="1"/>'], ["power", "Power button", '<path d="M8 7.800a6.400 6.400 0 1 0 8 0M12 4.400v7"/>'], ["dark", "The phone\'s own screen dark; again to switch it on", '<path d="M19.500 14.500A8 8 0 0 1 9.500 4.500a8 8 0 1 0 10 10z"/>'],
  ["shot", "Screenshot", '<path d="M4 8.200h3.600l1.600-2.400h5.600l1.600 2.400H20v10H4z"/><circle cx="12" cy="13" r="2.900"/>'], ["record", "Record the screen; again to stop", '<circle cx="12" cy="12" r="7.400"/><circle cx="12" cy="12" r="2.600" fill="currentColor"/>'], ["full", "Full screen (F11)", '<path d="M9 4.800H4.800V9M15 4.800h4.200V9M19.200 15v4.200H15M9 19.200H4.800V15"/>'], ["pin", "Keep IVY Toolbox with the phone in front of other windows; again to let go", '<path d="M9 4.200h6l-1 5.800 3.200 3.200H6.800L10 10zM12 13.200V20"/>']];
const WHEELPIC = '<path d="M4 9.800h3.200l4.200-3.600v11.600l-4.200-3.600H4zM14.300 9.200a4.400 4.400 0 0 1 0 5.600M17.200 8.400l2.100-2.200 2.100 2.200M17.200 15.600l2.100 2.200 2.100-2.200"/>';
const pic24 = d => { const t = document.createElement("template"); t.innerHTML = `<svg class="i" viewBox="0 0 24 24" aria-hidden="true">${d}</svg>`; return t.content.firstChild; };
function wireSlot() {
  if (tWired) return; tWired = true;
  const grip = $("#tgrip"), slot = $("#tslot"), free = () => { if (!tHeld) return; tHeld = false; setTimeout(() => { if (tLate && !tHeld) { tLate = false; if (view === "touch") drawTouch(); } }, 30); };
  // While the button is down nothing is drawn anew, or the click would land nowhere.
  $("#ptouch").addEventListener("pointerdown", e => tHeld = !e.target.closest("#tgrip"), true); addEventListener("pointerup", free, true); addEventListener("pointercancel", free, true); addEventListener("blur", free);
  // A little way with the button down, and the phone hangs on the pointer: the program goes on from there.
  grip.onpointerdown = e => { if (e.button) return; const x = e.clientX, y = e.clientY;
    const done = () => { removeEventListener("pointermove", move, true); removeEventListener("pointerup", done, true); }, move = m => { if (Math.hypot(m.clientX - x, m.clientY - y) > 6) { done(); touchDo("out", { v: "pull" }); } };
    addEventListener("pointermove", move, true); addEventListener("pointerup", done, true); };
  grip.onkeydown = e => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); touchDo("out"); } };
  $("#tfloat").onclick = () => touchDo("out"); $("#tfloat").append(pic24('<path d="M13 5h6v6M19 5l-8 8M17 14v5H5V7h5"/>'));
  slot.addEventListener("wheel", e => { if (e.ctrlKey) return; e.preventDefault(); if (e.deltaY > 0 !== tWheel > 0) tWheel = 0; tWheel += e.deltaMode ? e.deltaY * 40 : e.deltaY; const n = Math.trunc(tWheel / 100); if (n) { tWheel -= n * 100; touchDo("wheel", { v: String(-n) }); } }, { passive: false });
  const eye = new ResizeObserver(() => layoutSlot()); eye.observe($("#pages"));
  new ResizeObserver(sendSlot).observe($("#tplace"));
  // Nothing of this page can lie in front of the phone, so it makes room for the search.
  new MutationObserver(sendSlot).observe($("#finder"), { attributes: true, attributeFilter: ["open"] });
}
const slotOpen = () => { const s = TS(); return !!S && s.engine && s.paired && !(s.pair || {}).on && s.inside && s.step !== "closed"; };
// In the middle the settings stand on its other side, if there is room for both.
const besidePanel = () => TS().step === "closed" || TS().side === "mid" && innerWidth > 980;
let tBeside = null, tHeld = false, tLate = false, tPanel = "";
function layoutSlot() {
  wireSlot(); const s = TS(), on = slotOpen(), page = $("#ptouch"), zones = $("#tzones"); page.classList.toggle("inside", on); page.classList.toggle("target", !!s.over);
  for (const [k] of TSIDES) page.classList.toggle(k, on && s.side === k);
  if (s.over) TSIDES.forEach(([k, t], i) => { let z = zones.children[i]; if (!z) { z = el("div", {}, el("span", { className: "phonepic" }), el("p", {})); z.firstChild.innerHTML = PHONEPIC; zones.append(z); } const hot = s.over === i + 1; z.classList.toggle("hot", hot); z.firstChild.classList.toggle("on", hot); z.lastChild.textContent = hot ? t + ": let go" : t; });
  // The settings move between the panel and the page with the room there is.
  if (on && tBeside !== null && tBeside !== besidePanel()) { tBeside = besidePanel(); return drawTouch(); } tBeside = on ? besidePanel() : null;
  if (on) {
    const box = $("#pages"), W = box.clientWidth, a = (s.shape || 460) / 1000, cap = Math.max(200, s.side === "mid" && innerWidth > 980 ? W - 560 : (a > 1 ? W * .64 : W * .56) - 90); let h = box.clientHeight - 62, w = h * a; if (w > cap) { w = cap; h = w / a; }
    const e = $("#tplace"); e.style.width = Math.round(w) + "px"; e.style.height = Math.round(h) + "px";
    const say = s.step === "open" ? "" : { debug_off: "Wireless debugging is off. The steps are on the left.", gone: "Cannot find " + phoneName() + ". Help is on the left.", offline: "This PC has no network" }[s.trouble] || "Looking for " + phoneName() + "…";
    if (e.dataset.say !== say) { e.dataset.say = say; const p = el("span", { className: "phonepic" }); p.innerHTML = PHONEPIC; e.replaceChildren(p, el("p", {}, say)); }
    const keys = s.step + s.recording + s.front + s.dark; if ($("#tkeys").dataset.for !== keys) { $("#tkeys").dataset.for = keys; $("#tkeys").replaceChildren(...SLOTKEYS.map(([v, t, d]) => { const b = el("button", { className: "tiny" + (v === "record" && s.recording ? " rec" : "") + (v === "pin" && s.front || v === "dark" && s.dark ? " on" : ""), title: t, "aria-label": t, onclick: () => touchDo("key", { v }) }); b.append(pic24(d)); if (v === "pin" || v === "dark") b.setAttribute("aria-pressed", !!(v === "pin" ? s.front : s.dark)); b.disabled = s.step !== "open"; return v === "dark" ? [b, brightSlider()] : [b]; }).flat(), Object.assign(el("span", { className: "tiny", title: "Turn the wheel here: the phone's volume" }, pic24(WHEELPIC)))); }
  }
  showBright(); sendSlot();
}
// The slider beside the phone: how bright the picture is here. The phone itself does not change.
function brightSlider() {
  const i = el("input", { type: "range", min: 15, max: 100, id: "tbright", title: "How bright this picture is", "aria-label": "How bright this picture is" }); let at = 0, late = 0;
  const say = () => { at = performance.now(); touchDo("bright", { v: i.value }); };
  i.oninput = () => { i.style.setProperty("--v", (i.value - 15) / 85 * 100 + "%"); clearTimeout(late); if (performance.now() - at > 100) say(); else late = setTimeout(say, 110); }; i.onchange = () => { clearTimeout(late); say(); i.blur(); };
  return el("span", { className: "vert" }, pic24('<circle cx="12" cy="12" r="3.400"/><path d="M12 5.600V3.400M12 20.600v-2.200M5.600 12H3.400M20.600 12h-2.200M7.500 7.500L5.900 5.900M18.100 18.100l-1.600-1.600M7.500 16.500l-1.600 1.600M18.100 5.900l-1.600 1.600"/>'), el("div", {}, i));
}
function showBright() { const i = $("#tbright"), v = TS().bright; if (!i || i === document.activeElement) return; i.disabled = TS().step !== "open"; i.value = v ?? 100; i.style.setProperty("--v", (i.value - 15) / 85 * 100 + "%"); }
// Tells the program where the place is, in real pixels, or that it cannot be seen.
function sendSlot() {
  if (!S || !tWired) return; const on = view === "touch" && slotOpen() && !$("#finder").open, r = $("#tplace").getBoundingClientRect(), k = devicePixelRatio;
  const v = on && r.width > 60 ? [r.left * k, r.top * k, r.width * k, r.height * k].map(Math.round) : null, p = $("#pages").getBoundingClientRect(), zones = [1, 2].map(i => Math.round((p.left + p.width * i / 3) * k));
  const key = JSON.stringify([v, zones]); if (key === tSaid) return; tSaid = key; touchDo("slot", { v, zones });
}
// It has arrived: a ring and a few sparks around it.
function snapped() {
  if (view !== "touch" || more().still) return; const slot = $("#tslot"), e = $("#tplace"); e.classList.remove("snap"); void e.offsetWidth; e.classList.add("snap");
  const r = e.getBoundingClientRect(), o = slot.getBoundingClientRect(), f = el("div", { className: "sparks" });
  for (let i = 0; i < 26; i++) { const side = i % 4, t = Math.random(), x = side === 0 ? 0 : side === 1 ? r.width : t * r.width, y = side === 2 ? 0 : side === 3 ? r.height : t * r.height, d = 26 + Math.random() * 60, s = el("i"); s.style.cssText = `left:${r.left - o.left + x}px;top:${r.top - o.top + y}px;--x:${side === 0 ? -d : side === 1 ? d : (Math.random() - .5) * 60}px;--y:${side === 2 ? -d : side === 3 ? d : (Math.random() - .5) * 60}px;--d:${Math.random() * .12}s;--s:${5 + Math.random() * 7}px`; f.append(s); }
  slot.append(f); setTimeout(() => { f.remove(); e.classList.remove("snap"); }, 1000);
}
// News about the phone. Only what is different is drawn, so nothing jumps while the answers come in.
function touchNews(t) {
  const was = S.touch || {}, rest = o => JSON.stringify({ ...o, delay: 0, made: 0, landed: 0, bright: 0 }); S.touch = t; dots();
  if (tMade != null && t.made[0] !== tMade) toast(t.made[1] ? "Saved: " + t.made[1] : "That did not work. Is the phone still there?");
  tMade = t.made[0];
  if (view !== "touch") { if (t.over && !was.over) go("touch"); return; }
  if (t.landed !== was.landed && t.inside) snapped();
  if (was.bright !== t.bright) showBright();
  if (rest(was) === rest(t)) { const d = $("#tdelay"); if (d) d.textContent = delayWords(); return; }
  if (rest({ ...was, over: 0, shape: 0 }) === rest({ ...t, over: 0, shape: 0 })) return layoutSlot();
  const e = document.activeElement, code = e && e.classList.contains("code"), at = code ? e.selectionStart : 0;
  if (was.pair && was.pair.on && !(t.pair || {}).on) tCode = tAt = "";
  drawTouch();
  if (code) { const n = $("#tmain .code"); if (n) { n.focus(); n.setSelectionRange(at, at); } }
}
