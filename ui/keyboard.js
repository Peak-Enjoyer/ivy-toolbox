/* ---- IVY Keyboard: a picture of the real keyboard. Its light goes over the cable; what keys do is up to IVY Toolbox. */
const K = () => S.cfg.keyboard, KL = () => K().light, KP = () => K().profiles[K().profile];
const KTABS = [["keys", "Keys"], ["light", "Light"], ["game", "Game mode"], ["profiles", "Profiles"], ["macros", "Macros"]];
const LIGHTS = [["light", "Like IVY Light", "The colors of the light around your monitor, also with every preset"], ["glow", "Like IVY Glow", "The colors of the lights in your PC"], ["effect", "An effect of its own", "The colors of any effect, just for the keys"], ["keys", "A color for every key", "Paint the keys yourself"],
  ["halo", "Like the room", "The color of IVY Halo"], ["mouse", "Like the mouse", "The colors of IVY Mouse"], ["own", "Built into the keyboard", "Its own effects. They move smoothly"]];
let kTab = "keys", kAt = "", kLayer = 0, kBrush = "#ff2d9b", kOne = false, kDrag = false, kf = null;
const saveKeys = push => send("keyboard", { v: K(), push: !!push });
const CAPS = { Escape: "Esc", Backspace: "←", Tab: "Tab", CapsLock: "Caps", Enter: "↵", ShiftLeft: "Shift", ShiftRight: "Shift", ControlLeft: "Ctrl", ControlRight: "Ctrl", MetaLeft: "Win", AltLeft: "Alt", AltRight: "Alt Gr", Fn: "Fn", Space: "", PageUp: "PgUp", PageDown: "PgDn", Delete: "Del", ArrowUp: "↑", ArrowDown: "↓", ArrowLeft: "←", ArrowRight: "→" };
const capName = c => CAPS[c] ?? keyName(c), fullName = c => c === "Fn" ? "Fn" : keyName(c);
const unused = b => !b.press.id && !b.double.id && !b.hold.id;
const layerName = n => (KP().layers[n] || {}).name || "a layer that is gone";
const changedKeys = p => p.layers.flatMap((l, n) => Object.entries(l.keys).map(([k, b]) => [n, k, b]));
const keyWords = b => [b.press.id && actionName(b.press), b.double.id && "twice: " + actionName(b.double), b.hold.id && "hold: " + actionName(b.hold)].filter(Boolean).join(" · ");
// The same rule as `lost` in remap.rs: letters, digits and the like that no key types any more.
function lostKeys(p) {
  const base = p.layers[0].keys, all = p.layers.flatMap(l => Object.values(l.keys)).flatMap(b => [b.press, b.double, b.hold]);
  return S.keyboard.keys.map(k => k[0]).filter(c => /^(Key|Digit)|^(Enter|Escape|Backspace|Tab|Space)$/.test(c) && base[c] && base[c].press.id && !all.some(a => a.id === "keys" && a.arg === c));
}
function keyboardWords() {
  const b = S.board || {}, game = (b.keys || {}).game ? "Game mode · " : "", n = K().remap ? changedKeys(KP()).length : 0, keys = n ? n + (n === 1 ? " changed key" : " changed keys") : "";
  if (!b.found) return [game || n ? true : null, game + (keys || (b.wireless ? "Wireless" : K().on ? "Not on its cable" : "Not connected"))];
  if (!K().on) return [null, game + (keys || "Connected, light not set up yet")];
  if (b.by_hand) return [null, game + "Light changed with the Fn keys"];
  if (!KL().on) return [null, game + "Light off"];
  return [true, game + (KL().show === "effect" ? mode(KL().effect).name : LIGHTS.find(l => l[0] === KL().show)[1])];
}

/* the picture */
function boardPic() {
  const W = S.keyboard.wide, l = KP().layers[kLayer] || KP().layers[0], pic = el("div", { className: "board room", id: "board" }, el("canvas", { id: "boardglow", width: W * 8, height: 40 }));
  for (const [code, row, x, w] of S.keyboard.keys) {
    const b = kTab === "keys" ? l.keys[code] : null, below = kTab === "keys" && kLayer && !b ? KP().layers[0].keys[code] : null, sel = kTab === "keys" && code === kAt;
    const e = el("button", { className: "key" + (code === "Enter" ? " ent" : "") + (b ? " new" : ""), "data-k": code, "aria-pressed": sel, title: fullName(code) + (b || below ? ": " + keyWords(b || below) : "") }, el("b", {}, capName(code)), ...(b ? [el("small", {}, keyWords(b))] : []));
    e.style.cssText = `left:${x / W * 100}%;top:${row * 20}%;width:${w / W * 100}%;height:${code === "Enter" ? 40 : 20}%`;
    pic.append(e);
  }
  const at = e => { const k = e.target.closest && e.target.closest(".key"); return k && k.dataset.k; };
  if (kTab === "keys") pic.onclick = e => { const k = at(e); if (k) { kAt = k; drawKeyboard(); if (innerWidth <= 980) { document.body.classList.add("drawer"); drawAdjust(); } } };
  else if (kTab === "light" && KL().show === "keys") {
    pic.classList.add("paint");
    // Whoever clicks a key means that key.
    const dab = k => { if (!k) return; if (!kOne) { kOne = true; drawKeyboardSide(); } if (KL().keys[k] === kBrush) return; KL().keys[k] = kBrush; saveKeys(); };
    pic.onpointerdown = e => { kDrag = true; dab(at(e)); e.preventDefault(); }; pic.onpointerover = e => { if (kDrag) dab(at(e)); };
  }
  setTimeout(drawBoardGlow);
  return pic;
}
addEventListener("pointerup", () => kDrag = false);
function drawBoardGlow() {
  const cv = view === "keyboard" ? $("#boardglow") : view === "home" ? $("#homekeys") : null; if (!cv || !S) return;
  const g = cv.getContext("2d"), small = cv.id === "homekeys", sx = cv.width / S.keyboard.wide, sy = cv.height / 5, live = kf && kf.length === S.keyboard.keys.length * 3 && KL().show !== "own";
  g.clearRect(0, 0, cv.width, cv.height);
  S.keyboard.keys.forEach(([code, row, x, w], i) => {
    const c = live ? [kf[i * 3], kf[i * 3 + 1], kf[i * 3 + 2]] : null, h = code === "Enter" ? 2 : 1, gap = small ? sx * .14 : 0;
    g.fillStyle = c ? `rgb(${small ? c.map(v => Math.max(v, 34)) : c})` : small ? "rgba(255,255,255,.16)" : KL().show === "own" ? "rgba(150,140,255,.35)" : "transparent";
    if (small) { g.beginPath(); g.roundRect(x * sx + gap, row * sy + gap, w * sx - gap * 2, h * sy - gap * 2, sx * .16); g.fill(); } else g.fillRect(x * sx, row * sy, w * sx, h * sy);
  });
}

/* colors and sliders of an effect, for the keys only */
function keyEffect() {
  const m = mode(KL().effect), own = () => (KL().sets[m.id] ||= structuredClone(mcfg(m.id))), now = p => (KL().sets[m.id] || mcfg(m.id)).vals[p.key] ?? p.def, kids = [];
  kids.push(effectList()(KL().effect, v => { KL().effect = v; saveKeys(); drawKeyboard(); }), el("p", { className: "hint", style: "margin-top:-4px" }, m.about));
  if (m.needs & 2 && KL().moving) kids.push(el("p", { className: "hint", style: "color:var(--warn)" }, "This one listens to the sound your PC plays. While it is quiet, the keys stay dark."));
  const put = (key, v) => { own().vals[key] = v; saveKeys(); }, set = KL().sets[m.id] || mcfg(m.id), list = set.colors.length ? set.colors : m.colors;
  if (m.colors.length && m.id !== "load") { const [min, max] = HOW_MANY[m.id] || [1, 8]; kids.push(colorEditor([...list], min, max, l => { own().colors = [...l]; saveKeys(); })); }
  for (const p of m.params) {
    const v = now(p);
    if (p.kind === "choice") kids.push(field(p.label, p.list.map((t, i) => [i, t]), v, x => put(p.key, +x)));
    else if (p.kind === "toggle") kids.push(flip(p.label, v > .5, x => put(p.key, x ? 1 : 0)));
    else kids.push(slider(p.label, p.min, p.max, v, x => p.kind === "range" ? x + (UNIT[m.id + "." + p.key] || "") : x + "%", x => put(p.key, x)));
  }
  if (KL().sets[m.id]) kids.push(button("The same as in IVY Light", () => { delete KL().sets[m.id]; saveKeys(); drawKeyboard(); }, "quiet"));
  return kids;
}
const GROUPS = [["Everything", () => true], ["Letters", c => /^Key|Semicolon/.test(c)], ["WASD", c => /^Key[WASD]$/.test(c)], ["Numbers", c => /^Digit/.test(c)], ["Arrows", c => /^Arrow/.test(c)], ["Top row", c => (S.keyboard.keys.find(k => k[0] === c) || [])[1] === 0]];

const KPAGES = {
  keys() {
    const p = KP(), kids = [], n = S.keyboard.layers;
    kids.push(el("div", { className: "tools", style: "margin:0 0 12px" }, el("div", { className: "chips", style: "margin:0" }, ...p.layers.map((l, i) => el("button", { "aria-pressed": i === kLayer, onclick: () => { kLayer = i; drawKeyboard(); } }, l.name))),
      ...(p.layers.length < n ? [button("+ Add a layer", () => { p.layers.push({ name: "Layer " + p.layers.length, keys: {} }); kLayer = p.layers.length - 1; saveKeys(); drawKeyboard(); })] : [])));
    kids.push(boardPic());
    if (kLayer) kids.push(el("p", { className: "hint" }, changedKeys(p).some(([, , b]) => [b.press, b.double, b.hold].some(a => a.id.startsWith("layer") && +a.arg === kLayer)) ? "Keys without a change do here what they do on the normal layer." : "No key leads to this layer yet. Go to “" + p.layers[0].name + "”, click a key such as Caps, and give it “Another layer while held”."));
    else kids.push(el("p", { className: "hint" }, "Click a key to change what it does."));
    const list = Object.entries((p.layers[kLayer] || p.layers[0]).keys);
    if (list.length) kids.push(el("h2", { className: "group" }, "Changed on this layer"), el("div", { className: "mlist" }, ...list.map(([k, b]) => el("button", { "aria-pressed": k === kAt, onclick: () => { kAt = k; drawKeyboard(); } }, el("b", {}, fullName(k)), el("span", {}, keyWords(b)), el("i")))));
    const t = el("input", { type: "text", className: "text", placeholder: "Type here to try your keys", "aria-label": "Try your keys", style: "width:min(100%,420px)" });
    kids.push(el("h2", { className: "group" }, "Try it"), el("p", { className: "hint", id: "kused" }), t);
    return kids;
  },
  light() {
    // Without the cable no color arrives, so nothing here pretends it would.
    if (!(S.board || {}).found) return [el("div", { className: "box", style: "max-width:640px" }, el("h2", {}, "The light needs the cable"),
      el("p", { className: "hint" }, "On its dongle this keyboard takes no colors from the PC. Everything else works there: changed keys, layers, macros and game mode."),
      el("p", { className: "hint" }, "Plug in the cable and press MODE under the keyboard until the USB light is on. Your colors come back by themselves, and you can choose them here again."),
      el("h3", { style: "margin-top:16px" }, "On the dongle, with the keyboard's own keys"),
      el("div", { className: "keys" }, ...[["Fn + ↑ and ↓", "Brighter and darker"], ["Fn + Backspace", "Light on or off"], ["Fn + Enter", "Another color"]].map(([a, b]) => el("div", {}, el("span", {}, b), el("kbd", {}, a)))))];
    const now = K().on, cards = el("div", { className: "looks" }, ...LIGHTS.map(([id, name, about]) => el("button", { className: "preset", "aria-pressed": now && KL().show === id, onclick: () => { K().on = true; KL().show = id; KL().on = true; saveKeys(); again(); } }, el("span", { className: "words" }, el("b", {}, name), el("small", {}, about)))));
    return [boardPic(), ...(now ? [] : [el("div", { className: "box", style: "margin-top:16px;max-width:640px" }, el("h2", {}, "Let IVY Keyboard color your keys"), el("p", { className: "hint" }, "Nothing has been sent to the keyboard yet. When you choose a light below, IVY Toolbox colors every key over the cable. What the keyboard plays now is remembered and comes back when IVY Toolbox is closed."))]),
      el("h2", { className: "group" }, "Where the light comes from"), cards];
  },
  game() {
    const g = K().game, save = () => { saveKeys(); drawKeyboard(); }, f = (k, t, s) => flip(t, g[k], v => { g[k] = v; save(); }, s);
    return [el("div", { className: "narrow box" }, f("on", "Game mode", "Keeps you from being thrown out of a game by accident."), f("auto", "On by itself", "Whenever a game fills the main monitor.")),
      el("div", { className: "narrow box", style: "margin-top:14px" }, el("h2", {}, "While it is on, these do nothing"), f("win", "Windows key"), f("alt_tab", "Alt + Tab"), f("alt_f4", "Alt + F4"), f("esc", "Ctrl + Esc and Alt + Esc"), f("menu", "Menu key"), f("caps", "Caps Lock"))];
  },
  profiles() {
    const k = K(), kids = k.profiles.map((p, i) => {
      const n = el("input", { className: "text", value: p.name, maxLength: 40, "aria-label": "Name" }); n.onchange = () => { p.name = n.value.trim() || p.name; saveKeys(); drawKeyboard(); };
      const a = el("input", { className: "text", value: p.app, placeholder: "game.exe", "aria-label": "Program for " + p.name }); a.onchange = () => { p.app = a.value.trim(); saveKeys(true); };
      return el("section", { className: "app", style: "margin-bottom:12px;max-width:640px" }, el("div", { className: "tools", style: "margin-top:0" }, n, i === k.profile ? el("b", { style: "align-self:center" }, "In use") : button("Use", () => { k.profile = i; kLayer = 0; saveKeys(); drawKeyboard(); }),
          ...(k.profiles.length > 1 ? [button(mAsk === "kdel" + i ? "Really delete?" : "Delete", () => { if (mAsk !== "kdel" + i) { mAsk = "kdel" + i; return drawKeyboard(); } mAsk = ""; k.profiles.splice(i, 1); if (k.profile >= i && k.profile) k.profile--; kLayer = 0; saveKeys(); drawKeyboard(); })] : [])),
        el("p", { className: "hint" }, changedKeys(p).length + " changed keys, " + p.layers.length + (p.layers.length === 1 ? " layer" : " layers")),
        ...(k.by_app ? [el("div", { className: "tools" }, el("span", { style: "align-self:center;color:var(--soft)" }, "With this program:"), a, button("Choose", () => { mPick = f => { p.app = f.split("\\").pop(); saveKeys(); drawKeyboard(); }; send("gear_pick", { v: "app" }); }))] : []));
    });
    return [flip("Change profiles by themselves", k.by_app, v => { k.by_app = v; saveKeys(); drawKeyboard(); }, "When a certain program is in front, its profile is used; afterwards the one in use comes back."), ...kids,
      el("div", { className: "tools" }, ...(k.profiles.length < S.keyboard.profiles ? [button("+ Copy of the one in use", () => { k.profiles.push({ ...structuredClone(KP()), name: "Profile " + (k.profiles.length + 1), app: "" }); k.profile = k.profiles.length - 1; saveKeys(); drawKeyboard(); }), button("Import", () => send("gear_import"))] : []), button("Export the one in use", () => send("gear_export", { what: "keys" }))),
      el("h3", {}, "Start over"), el("div", { className: "tools" }, button(mAsk === "kreset" ? "Really undo all changes?" : "All keys as printed", () => { if (mAsk !== "kreset") { mAsk = "kreset"; return drawKeyboard(); } mAsk = ""; KP().layers = [{ name: "Normal", keys: {} }]; kLayer = 0; kAt = ""; saveKeys(true); drawKeyboard(); })),
      el("p", { className: "hint" }, "This empties the profile in use. Your other profiles, the light and your macros stay.")];
  },
  macros: () => MPAGES.macros(),
};

function drawKeyboardSide() {
  const box = $("#kside"), y = box.scrollTop, k = K(), kids = [], h = t => el("h3", {}, t), hint = t => el("p", { className: "hint" }, t);
  if (kTab === "keys") {
    const layer = KP().layers[kLayer];
    if (kAt === "Fn") kids.push(h("Fn"), hint("Fn works inside the keyboard and never tells the PC, so it cannot be changed. Its light can."), hint("Any other key can lead to a layer of your own instead."));
    else if (kAt) {
      const none = () => ({ press: noAction(), double: noAction(), hold: noAction() }), b = layer.keys[kAt] || none();
      const save = redraw => { if (unused(b)) delete layer.keys[kAt]; else layer.keys[kAt] = b; saveKeys(redraw); if (redraw) drawKeyboard(); };
      kids.push(h(fullName(kAt) + (kLayer ? " · " + layer.name : "")), actionEditor("Press", b.press, false, save));
      if (b.press.id !== "layer") kids.push(actionEditor("Press twice", b.double, false, save), actionEditor("Hold", b.hold, false, save));
      if (b.double.id) kids.push(hint("A single press now waits a quarter of a second, to see if a second one comes. The next key you type brings it at once, so nothing changes places."));
      else if (b.hold.id) kids.push(hint("A short press now counts when you let go."));
      if (!unused(b)) kids.push(el("div", { className: "tools" }, button(kLayer ? "As on the normal layer" : "As printed on the key", () => { delete layer.keys[kAt]; saveKeys(true); drawKeyboard(); })));
    } else kids.push(h("Pick a key"), hint("Click a key in the picture, or press the button and then the key itself."));
    kids.push(el("div", { className: "tools" }, (() => { const b = button("Find a key by pressing it", () => { b.textContent = "Press it now…"; send("capture", { v: true }); const off = () => { removeEventListener("keydown", dn, true); b.onblur = null; send("capture", { v: false }); }, dn = e => { e.preventDefault(); e.stopPropagation(); if (e.repeat) return; off(); if (S.keyboard.keys.some(x => x[0] === e.code)) kAt = e.code; drawKeyboard(); }; addEventListener("keydown", dn, true); b.onblur = () => { off(); drawKeyboardSide(); }; }); return b; })()));
    if (kLayer) { const n = el("input", { className: "text", value: layer.name, maxLength: 24, "aria-label": "Name of the layer" }); n.onchange = () => { layer.name = n.value.trim() || layer.name; saveKeys(); drawKeyboard(); };
      kids.push(h("This layer"), n, el("div", { className: "tools" }, button(mAsk === "klayer" ? "Really delete?" : "Delete this layer", () => { if (mAsk !== "klayer") { mAsk = "klayer"; return drawKeyboardSide(); } mAsk = ""; KP().layers.splice(kLayer, 1);
        for (const l of KP().layers) for (const b of Object.values(l.keys)) for (const a of [b.press, b.double, b.hold]) if (a.id.startsWith("layer")) { if (+a.arg === kLayer) Object.assign(a, noAction()); else if (+a.arg > kLayer) a.arg = String(+a.arg - 1); }
        kLayer = 0; saveKeys(true); drawKeyboard(); }))); }
    const lost = lostKeys(KP());
    if (lost.length) kids.push(el("p", { className: "hint", style: "color:var(--warn)" }, "No key types " + lost.map(fullName).join(", ") + " any more."));
    kids.push(h("All changed keys"), flip("Changed keys work", k.remap, v => { k.remap = v; saveKeys(); drawKeyboardSide(); }, "Off: every key does what is printed on it."),
      hint("They work while IVY Toolbox runs, over the cable and wirelessly, with every keyboard on this PC. In windows that run as administrator keys stay as printed."),
      hint("Way out: hold Esc for five seconds, and everything is as printed again. What you type is never kept or sent."),
      hint("Online games with anti-cheat may not like changed keys and macros. Switch them off here for those, or give such a game a profile without changes."));
  } else if (kTab === "light") {
    const l = KL(), save = () => saveKeys();
    if (!(S.board || {}).found) { box.replaceChildren(h("Why not?"), hint("The dongle has no way in for the light that anybody has written down. Trying things out could break the keyboard, so IVY Toolbox sends nothing to it."), hint("Your choice for the cable: " + LIGHTS.find(x => x[0] === l.show)[1] + ".")); return drawKeyboardState(); }
    kids.push(h(LIGHTS.find(x => x[0] === l.show)[1]));
    if (l.show === "own") {
      const o = k.own ||= { mode: 1, palette: 1, slow: 2, bright: 5 }, go = () => { k.on = true; saveKeys(); drawKeyboardSide(); };
      kids.push(hint("The keyboard has 18 effects of its own but no names for them, so try them. They stay in the keyboard while IVY Toolbox is closed."),
        el("div", { className: "chips" }, ...Array.from({ length: 18 }, (_, i) => el("button", { "aria-pressed": o.mode === i + 1, onclick: () => { o.mode = i + 1; go(); } }, i === 14 ? "15 · one color" : i + 1))),
        el("p", { className: "hint" }, "Colors"), el("div", { className: "chips" }, ...Array.from({ length: 11 }, (_, i) => el("button", { "aria-pressed": o.palette === i, onclick: () => { o.palette = i; go(); } }, i + 1))),
        slider("Speed", 1, 5, 5 - o.slow, v => v + " of 5", v => { o.slow = 5 - v; save(); }), slider("Brightness", 0, 5, o.bright, v => v + " of 5", v => { o.bright = v; save(); drawHead(); }));
    } else {
      kids.push(slider("Brightness", 1, 100, Math.round(l.bright), v => v + "%", v => { l.bright = v; save(); drawHead(); }));
      if (l.show === "effect") kids.push(...keyEffect());
      if (l.show !== "keys") kids.push(flip("Moving colors", l.moving, v => { l.moving = v; saveKeys(); drawKeyboardSide(); }, l.moving ? "Your keyboard blinks for a moment with every new picture, so this flickers." : "Off: the keys show the colors and stand still. Moving ones flicker on this keyboard."));
      if (l.show !== "keys" && !l.moving) kids.push(hint("The picture changes when you choose another preset or effect. Colors that follow the screen or a temperature go along every ten seconds at most. For smooth movement, “Built into the keyboard” has 18 effects."));
      if (l.show === "keys") {
        // For all keys a color shows at once. For single ones it is the brush.
        const c = el("input", { type: "color", value: kOne ? kBrush : l.base, "aria-label": "Color" }), dabs = [];
        const pick = x => { kBrush = c.value = x; if (!kOne) { l.base = x; l.keys = {}; save(); } dabs.forEach(d => d.setAttribute("aria-pressed", d.title === x)); };
        c.oninput = () => pick(c.value);
        dabs.push(...["#ff2d2d", "#ff8a00", "#ffe600", "#22e05a", "#00c8ff", "#2f5bff", "#9742ff", "#ff2d9b", "#ffffff", "#000000"].map(x => el("button", { className: "dab", style: "background:" + x, title: x, "aria-label": "Color " + x, "aria-pressed": x === c.value, onclick: () => pick(x) })));
        kids.push(el("div", { className: "chips" }, ...[[false, "All keys"], [true, "Single keys"]].map(([v, t]) => el("button", { "aria-pressed": kOne === v, onclick: () => { kOne = v; if (v) kBrush = l.base; drawKeyboardSide(); } }, t))),
          el("div", { className: "colors" }, el("div", { className: "sw" }, c), ...dabs), hint(kOne ? "Pick a color, then click or drag over the keys in the picture, or press a group below. Black turns a key off." : "Pick a color: all keys get it at once."),
          ...(kOne ? [el("div", { className: "chips" }, ...GROUPS.slice(1).map(([t, f]) => el("button", { onclick: () => { for (const [x] of S.keyboard.keys) if (f(x)) l.keys[x] = kBrush; save(); } }, t)))] : []));
      }
      kids.push(hint("Over the cable only: wirelessly the keyboard takes no colors from the PC."));
    }
  } else if (kTab === "game") {
    kids.push(h("Good to know"), hint("Ctrl + Shift + Esc and Ctrl + Alt + Del always work."), hint("“Game mode on / off” can also sit on a key or a mouse button."), hint("Some games with anti-cheat may not like that a program looks at the keys. IVY Toolbox only does so while game mode or a changed key needs it."));
  } else if (kTab === "macros") {
    kids.push(h("About macros"), hint("These are the same macros as in IVY Mouse. On a key they are played by IVY Toolbox."), hint("Keys are recorded only after you press Record, and only inside this window. Macros stay on this PC. They are never uploaded with your settings, but do not record passwords all the same."), el("div", { className: "tools" }, button("Stop all running macros", () => send("gear_stop"))));
  } else kids.push(h("Profile"), field("In use", k.profiles.map((p, i) => [String(i), p.name]), String(k.profile), v => { k.profile = +v; kLayer = 0; saveKeys(); drawKeyboard(); }), hint("A profile holds the changed keys and layers. The light is the same in every profile; sync presets and personal presets can bring their own."),
    ...((S.board.keys || {}).profile !== k.profile && k.by_app ? [hint("Right now “" + (k.profiles[S.board.keys.profile] || {}).name + "” is used, because its program is in front.")] : []));
  box.replaceChildren(...kids); box.scrollTop = y; drawKeyboardState();
}
function drawKeyboardState() {
  if (view !== "keyboard") return; const b = S.board || {}, ks = b.keys || {};
  notice(ks.out ? ["Esc was held for five seconds: changed keys and game mode are off.", "Changed keys on again", () => { K().remap = true; saveKeys(); S.board.keys.out = false; drawKeyboard(); }]
    : kTab !== "light" || !b.found ? null : b.by_hand ? ["The light was changed with the Fn keys, so IVY Keyboard leaves it alone.", "Color the keys again", () => send("board_again")] : null);
  const used = $("#kused"), done = ks.last && [...KP().layers.slice(1).reverse(), KP().layers[0]].map(l => l.keys[ks.last]).find(Boolean);
  if (used) used.textContent = ks.listens === false ? "No key is changed, so IVY Toolbox is not listening." : ks.last ? "Last: " + fullName(ks.last) + (done ? " → " + keyWords(done) : "") + " (" + ks.times + (ks.times === 1 ? " press)" : " presses)") : "Press a changed key: what it does shows up here.";
  const at = kTab === "keys" && ks.layer; for (const c of document.querySelectorAll("#kbody > .tools .chips button")) c.classList.toggle("now", !!at && c.textContent === layerName(ks.layer));
}
function drawKeyboard() {
  if (!S) return; const y = $("#kmain").scrollTop; if (!KP().layers[kLayer]) kLayer = 0;
  $("#ktabs").replaceChildren(...KTABS.map(([k, t]) => el("button", { role: "tab", "aria-selected": k === kTab, onclick: () => { if (mRec) stopRecording(); kTab = k; mAsk = ""; drawKeyboard(); } }, t)));
  $("#kbody").replaceChildren(...KPAGES[kTab]()); $("#kmain").scrollTop = y; drawKeyboardSide();
}
