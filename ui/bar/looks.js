// The small pictures of the glass looks, for the gallery on the bar and the page in IVY Toolbox.
const glassColor = (hex, a) => { const n = parseInt(hex.slice(1), 16); return `rgba(${n >> 16},${n >> 8 & 255},${n & 255},${a})`; };
function glassSample(p) {
  const g = p.glass, s = p.shape, add = (to, tag, ...kids) => { const e = document.createElement(tag); e.append(...kids); to.append(e); return e; };
  const scene = document.createElement("div"), row = add(scene, "u"); scene.className = "gscene";
  const one = (n, wide) => {
    const d = add(row, "s"), a = g.solid / 100;
    d.style.cssText = `background:linear-gradient(90deg,${glassColor(g.tint, a)},${glassColor(g.tint2, a)});backdrop-filter:blur(${g.blur / 9}px) saturate(${g.vivid}%);border-radius:${s.round / 10}px;border-color:${g.neon ? g.neon_color : `rgba(255,255,255,${.25 + g.rim / 220}) rgba(255,255,255,.22) rgba(255,255,255,${.1 + g.rim / 400})`};box-shadow:${g.neon ? `0 0 9px ${g.neon_color}` : `0 3px 9px rgba(0,0,0,${g.shade / 190})`},inset 0 1px ${g.bend / 18}px rgba(255,255,255,${g.rim / 210});height:${s.tall / 2.9}px${wide ? ";width:122px" : ""}`;
    for (let i = 0; i < n; i++) add(d, "i");
  };
  if (s.split) { one(1); one(3); one(1); } else one(s.slim ? 3 : 5, s.wide);
  return scene;
}
// A whole look in small: the colors of the theme, the bar in its glass, and the layout of the Start menu above it.
function outfitSample(colors, bar, start) {
  const shape = bar ? { round: bar.round, split: bar.split, tall: 58 } : null, e = bar ? glassSample({ glass: bar.glass, shape }) : document.createElement("div"); e.className = "gscene ofit";
  const [menu, , back, back2, , , a, b, c] = colors; e.style.background = `radial-gradient(70% 90% at 12% 100%, ${a}cc, transparent 70%), radial-gradient(60% 80% at 92% 8%, ${b}99, transparent 70%), radial-gradient(50% 60% at 75% 100%, ${c}88, transparent 70%), linear-gradient(160deg, ${menu}, ${back2} 55%, ${back})`;
  if (start) {
    const m = document.createElement("em"), n = { tiles: 8, classic: 9, spot: 5, slim: 4 }[start.style] || 8, g = bar ? bar.glass : null; m.className = "ostart " + start.style; for (let i = 0; i < n; i++) m.append(document.createElement("i"));
    if (g) { m.style.borderColor = g.neon ? g.neon_color : "rgba(255,255,255,.45)"; m.style.background = `linear-gradient(90deg,${glassColor(g.tint, .35 + start.fill / 250)},${glassColor(g.tint2, .35 + start.fill / 250)})`; if (g.neon) m.style.boxShadow = "0 0 7px " + g.neon_color; } e.append(m);
  }
  return e;
}
/* ---- the color wheel: round the wheel goes the color, from the middle outwards it gets stronger, and one rail makes it darker.
   `o`: colors (tint, tint2, neon_color), solid and neon in percent, set(place, value), keys() before something is typed,
   drop: a color can be taken from the screen. */
const wheelRgb = hex => [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16)), wheelHex = c => "#" + c.map(v => Math.round(Math.max(0, Math.min(255, v))).toString(16).padStart(2, "0")).join("");
function wheelHsv(hex) { const [r, g, b] = wheelRgb(hex).map(v => v / 255), v = Math.max(r, g, b), d = v - Math.min(r, g, b); return [d ? (v === r ? (g - b) / d + 6 : v === g ? (b - r) / d + 2 : (r - g) / d + 4) % 6 * 60 : 0, v ? d / v : 0, v]; }
function wheelOf(h, s, v) { const f = n => { const k = (n + h / 60) % 6; return 255 * (v - v * s * Math.max(0, Math.min(k, 4 - k, 1))); }; return wheelHex([f(5), f(3), f(1)]); }
const WHEEL_DOTS = ["#ffffff", "#101218", "#d97757", "#ffb547", "#ffe06b", "#3d8f4f", "#15b58a", "#2f7fb8", "#4a3596", "#b04ad8", "#ff6fa8", "#e5484d"];
function glassWheel(o) {
  const make = (tag, cls, ...kids) => { const e = document.createElement(tag); if (cls) e.className = cls; e.append(...kids); return e; }, W = glassWheel, parts = [["both", "Whole bar"], ["tint", "Left end"], ["tint2", "Right end"], ["neon_color", "Shining line"]];
  const part = () => W.part || "both", hex = () => o.colors[part() === "both" ? "tint" : part()], line = () => part() === "neon_color";
  // Grey has no color of its own and black no strength: what was set last is remembered, or the dot would jump.
  let [h, s, v] = W.last && W.last[0] === hex() ? W.last[1] : wheelHsv(hex());
  const root = make("div", "gwheel"), seg = make("div", "gwparts"), disc = make("div", "gwdisc"), dot = make("i"), side = make("div", "gwside"), code = make("input"), dots = make("div", "gwdots"), look = make("span", "gwlook");
  disc.append(dot); code.type = "text"; code.maxLength = 7; code.spellcheck = false; code.setAttribute("aria-label", "Color code"); disc.setAttribute("role", "img"); disc.setAttribute("aria-label", "Color wheel");
  const rail = (label, get, put) => {
    const r = make("div", "gwrail"), k = make("i"), out = make("output"), box = make("div", "gwknob", make("span", "", label), out, r); r.append(k);
    box.show = () => { k.style.left = get() * 100 + "%"; out.textContent = Math.round(get() * 100) + " %"; }; box.rail = r; box.label = box.firstChild;
    drag(r, e => { const b = r.getBoundingClientRect(); put(Math.max(0, Math.min(1, (e.clientX - b.left) / b.width))); }); return box;
  };
  // While something is held nobody draws the page anew under the hand.
  function drag(e, go) { e.onpointerdown = a => { if (a.button) return; a.preventDefault(); W.held = true; e.setPointerCapture(a.pointerId); go(a); e.onpointermove = go; }; e.onpointerup = e.onpointercancel = () => { e.onpointermove = null; W.held = false; if (o.done) o.done(); }; }
  // Many steps of the hand, one message for each picture.
  const later = new Map(); const send = (at, x) => { if (!later.size) requestAnimationFrame(() => { for (const [a, b] of later) o.set(a, b); later.clear(); }); later.set(at, x); };
  const put = () => { const c = wheelOf(h, s, v); W.last = [c, [h, s, v]]; for (const k of part() === "both" ? ["tint", "tint2"] : [part()]) { o.colors[k] = c; send("/glass/" + k, c); } show(); };
  const dark = rail("Brightness", () => v, x => { v = x; put(); }), much = rail("", () => (line() ? o.neon : o.solid) / 100, x => { const n = Math.round(x * 100); if (line()) { o.neon = n; send("/glass/neon", n); } else { o.solid = n; send("/glass/solid", n); } show(); });
  function show() {
    const a = h * Math.PI / 180; dot.style.left = 50 + Math.sin(a) * s * 50 + "%"; dot.style.top = 50 - Math.cos(a) * s * 50 + "%"; const c = wheelOf(h, s, v); dot.style.background = look.style.background = c; disc.style.setProperty("--dim", 1 - v);
    if (document.activeElement !== code) code.value = c; dark.rail.style.background = `linear-gradient(90deg, #000, ${wheelOf(h, s, 1)})`; much.rail.style.background = `linear-gradient(90deg, ${c}18, ${c})`; much.label.textContent = line() ? "How bright the line is" : "How strong the color is"; dark.show(); much.show();
    for (const b of seg.children) b.className = b.dataset.k === part() ? "on" : ""; for (const b of dots.children) b.classList.toggle("on", b.dataset.c === c);
  }
  const take = c => { [h, s, v] = wheelHsv(c); put(); if (o.done) o.done(); };
  drag(disc, e => { const b = disc.getBoundingClientRect(), x = e.clientX - b.left - b.width / 2, y = e.clientY - b.top - b.height / 2; h = (Math.atan2(x, -y) * 180 / Math.PI + 360) % 360; s = Math.min(1, Math.hypot(x, y) / (b.width / 2)); if (v < .04) v = 1; put(); });
  for (const [k, n] of parts) { const b = make("button", "", n); b.dataset.k = k; b.onclick = () => { W.part = k; [h, s, v] = wheelHsv(hex()); show(); }; seg.append(b); }
  for (const c of WHEEL_DOTS) { const b = make("button"); b.dataset.c = c; b.style.background = c; b.setAttribute("aria-label", "Color " + c); b.onclick = () => take(c); dots.append(b); }
  code.onpointerdown = () => { if (o.keys) { o.keys(); setTimeout(() => code.focus(), 60); } }; code.onfocus = () => { W.held = true; code.select(); }; code.onblur = () => { W.held = false; show(); if (o.done) o.done(); };
  code.oninput = () => { const m = /^#?([0-9a-f]{6}|[0-9a-f]{3})$/i.exec(code.value.trim()); code.classList.toggle("bad", !m); if (!m) return; let c = m[1].toLowerCase(); if (c.length === 3) c = [...c].map(q => q + q).join(""); [h, s, v] = wheelHsv("#" + c); put(); };
  code.onkeydown = e => { e.stopPropagation(); if (e.key === "Enter" || e.key === "Escape") code.blur(); };
  const line1 = make("div", "gwcode", look, code); if (o.drop && window.EyeDropper) { const b = make("button", "gwdrop", "Take one from the screen"); b.onclick = async () => { try { take((await new EyeDropper().open()).sRGBHex.toLowerCase()); } catch { /* let go without choosing */ } }; line1.append(b); }
  side.append(line1, dark, much, dots); root.append(seg, make("div", "gwmain", disc, side)); show(); return root;
}
