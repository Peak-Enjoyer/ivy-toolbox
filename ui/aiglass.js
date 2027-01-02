/* ---- IVY AI: Claude wears the theme. What lies behind Claude in this window, its colors and the glass are put into one small
   parcel. The program lays it down as a file, and a small add-on in Claude (assets/claude-mod) dresses Claude with it, only
   while Claude lies in this window. Claude takes drawings as lines and areas alone, so the landscape is drawn once more here,
   by a pen that writes down what it does instead of coloring dots. */
class Pen {
  // x, y, w, h: the part that is needed, all else is left out. `thin`: of tiny things only every so-many-th is kept.
  constructor(x, y, w, h, thin = 1) { Object.assign(this, { view: [x, y, w, h], thin, count: 0, strips: 0, m: [1, 0, 0, 1, 0, 0], stack: [], out: [], defs: [], known: new Map(), clipped: "", tiny: null, fillStyle: "#000000", strokeStyle: "#000000", lineWidth: 1, globalAlpha: 1, lineCap: "butt", lineJoin: "miter", shadowColor: "#000000", shadowBlur: 0, font: "10px sans-serif", textAlign: "start", textBaseline: "alphabetic" }); this.beginPath(); }
  static get kept() { return ["m", "clipped", "fillStyle", "strokeStyle", "lineWidth", "globalAlpha", "lineCap", "lineJoin", "shadowColor", "shadowBlur", "font", "textAlign", "textBaseline"]; }
  save() { this.stack.push(Pen.kept.map(k => this[k])); } restore() { const s = this.stack.pop(); if (s) Pen.kept.forEach((k, i) => this[k] = s[i]); }
  static times(a, b) { return [a[0] * b[0] + a[2] * b[1], a[1] * b[0] + a[3] * b[1], a[0] * b[2] + a[2] * b[3], a[1] * b[2] + a[3] * b[3], a[0] * b[4] + a[2] * b[5] + a[4], a[1] * b[4] + a[3] * b[5] + a[5]]; }
  setTransform(...m) { this.m = m; } turnBy(b) { this.m = Pen.times(this.m, b); } translate(x, y) { this.turnBy([1, 0, 0, 1, x, y]); } scale(x, y) { this.turnBy([x, 0, 0, y, 0, 0]); } rotate(a) { const c = Math.cos(a), s = Math.sin(a); this.turnBy([c, s, -s, c, 0, 0]); }
  get size() { const m = this.m; return Math.sqrt(Math.abs(m[0] * m[3] - m[1] * m[2])); } get even() { const m = this.m; return Math.abs(m[0] - m[3]) + Math.abs(m[1] + m[2]) < 1e-6; }
  static n(v) { return String(Math.round(v * 10) / 10); } static two(x, y) { const a = Pen.n(x), b = Pen.n(y); return a + (b[0] === "-" ? "" : " ") + b; }
  // A point as it lies on the page; it also grows the box around the shape.
  spot(x, y) { const m = this.m, X = m[0] * x + m[2] * y + m[4], Y = m[1] * x + m[3] * y + m[5], b = this.box; if (b) { b[0] = Math.min(b[0], X); b[1] = Math.min(b[1], Y); b[2] = Math.max(b[2], X); b[3] = Math.max(b[3], Y); } else this.box = [X, Y, X, Y]; return [X, Y]; }
  at(x, y) { return Pen.two(...this.spot(x, y)); }
  // `what` says what the whole path is, as long as it is something simple: a line, a box or a circle.
  beginPath() { this.d = ""; this.box = null; this.what = null; } closePath() { this.d += "Z"; this.what = null; }
  moveTo(x, y) { this.what = this.d ? null : { move: [x, y] }; this.d += "M" + this.at(x, y); } lineTo(x, y) { const w = this.what; this.what = w && w.move ? { line: [...w.move, x, y] } : null; this.d += (this.d ? "L" : "M") + this.at(x, y); }
  quadraticCurveTo(a, b, x, y) { this.what = null; this.d += "Q" + this.at(a, b) + " " + this.at(x, y); } bezierCurveTo(a, b, c, d, x, y) { this.what = null; this.d += "C" + this.at(a, b) + " " + this.at(c, d) + " " + this.at(x, y); }
  rect(x, y, w, h) { const only = !this.d, m = this.m; if (!m[1] && !m[2]) { const [X, Y] = this.spot(x, y); this.spot(x + w, y + h); this.d += `M${Pen.two(X, Y)}h${Pen.n(w * m[0])}v${Pen.n(h * m[3])}h${Pen.n(-w * m[0])}Z`; } else this.d += `M${this.at(x, y)}L${this.at(x + w, y)}L${this.at(x + w, y + h)}L${this.at(x, y + h)}Z`; this.what = only ? { rect: [x, y, w, h] } : null; }
  roundRect(x, y, w, h, r) { const all = (Array.isArray(r) ? r : [r]).map(v => Math.min(Math.abs(v), Math.abs(w) / 2, Math.abs(h) / 2)), k = [all[0], all[1] ?? all[0], all[2] ?? all[0], all[3] ?? all[1] ?? all[0]]; if (!Math.max(...k)) return this.rect(x, y, w, h); this.moveTo(x + k[0], y); this.lineTo(x + w - k[1], y); this.quadraticCurveTo(x + w, y, x + w, y + k[1]); this.lineTo(x + w, y + h - k[2]); this.quadraticCurveTo(x + w, y + h, x + w - k[2], y + h); this.lineTo(x + k[3], y + h); this.quadraticCurveTo(x, y + h, x, y + h - k[3]); this.lineTo(x, y + k[0]); this.quadraticCurveTo(x, y, x + k[0], y); this.closePath(); }
  arc(x, y, r, from, to, back) { this.ellipse(x, y, r, r, 0, from, to, back); }
  ellipse(x, y, rx, ry, turn, from, to, back) {
    const whole = Math.abs(to - from) >= TAU - 1e-4; let span = to - from; if (whole) span = back ? -TAU : TAU; else if (back) while (span > 0) span -= TAU; else while (span < 0) span += TAU;
    const only = !this.d, c = Math.cos(turn), q = Math.sin(turn), p = a => [x + Math.cos(a) * rx * c - Math.sin(a) * ry * q, y + Math.cos(a) * rx * q + Math.sin(a) * ry * c];
    if (this.even) {
      // Turned and sized, but not pulled out of shape: two arcs are enough.
      const k = this.size, deg = Pen.n((turn + Math.atan2(this.m[1], this.m[0])) * 360 / TAU), radii = `${Pen.two(rx * k, ry * k)} ${rx === ry ? 0 : deg}`; this.d += (only || whole ? "M" : "L") + this.at(...p(from));
      for (const s of [.5, 1]) this.d += `A${radii} 0 ${span > 0 ? 1 : 0} ${this.at(...p(from + span * s))}`; for (let i = 1; i < 8; i++) this.spot(...p(from + span * i / 8));
    } else {
      const n = Math.max(1, Math.ceil(Math.abs(span) / (TAU / 4) - .001)), s = span / n, k = 4 / 3 * Math.tan(s / 4), e = (u, v) => [x + u * rx * c - v * ry * q, y + u * rx * q + v * ry * c]; this.d += (only || whole ? "M" : "L") + this.at(...p(from));
      for (let i = 0; i < n; i++) { const a = from + i * s, b = a + s, ca = Math.cos(a), sa = Math.sin(a), cb = Math.cos(b), sb = Math.sin(b); this.d += `C${this.at(...e(ca - k * sa, sa + k * ca))} ${this.at(...e(cb + k * sb, sb - k * cb))} ${this.at(...e(cb, sb))}`; }
    }
    this.what = only && whole && rx === ry ? { dot: [x, y, rx] } : null;
  }
  createLinearGradient(...p) { return { p, stops: [], addColorStop(at, c) { this.stops.push([at, c]); } }; } createRadialGradient(...p) { return this.createLinearGradient(...p); }
  // A color as its six digits and how solid it is.
  static color(c) { const m = /^rgba?\(([^)]+)\)$/.exec(c); if (m) { const v = m[1].split(/[ ,/]+/).map(Number); return [hexOf(v.slice(0, 3)), v[3] ?? 1]; } let h = String(c).slice(1); if (h.length < 5) h = [...h].map(x => x + x).join(""); return ["#" + h.slice(0, 6), h.length > 6 ? parseInt(h.slice(6, 8), 16) / 255 : 1]; }
  def(key, make) { let id = this.known.get(key); if (!id) { id = "a" + this.known.size.toString(36); this.known.set(key, id); this.defs.push(make(id)); } return id; }
  paint(what, style, rect) {
    if (!style.stops) { const [h, a] = Pen.color(style), o = a * this.globalAlpha; return `${what}="${h}"` + (o < .995 ? ` ${what}-opacity="${+o.toFixed(2)}"` : ""); }
    const s = style.p, r1 = v => Math.round(v * 10) / 10, stops = () => style.stops.map(([at, c]) => { const [h, a] = Pen.color(c); return `<stop offset="${+at.toFixed(3)}" stop-color="${h}"${a < 1 ? ` stop-opacity="${+a.toFixed(3)}"` : ""}/>`; }).join("");
    // From the top to the foot of a box: one gradient serves all boxes of its colors.
    const own = rect && s.length === 4 && s[0] === s[2] && Math.abs(s[1] - rect[1]) < .01 && Math.abs(s[3] - rect[1] - rect[3]) < .01;
    const id = own ? this.def("box" + JSON.stringify(style.stops), id => `<linearGradient id="${id}" x1="0" y1="0" x2="0" y2="1">${stops()}</linearGradient>`) : (() => {
      const m = this.m.map(v => Math.round(v * 1e3) / 1e3), p = s.map(r1), flat = m.join() === "1,0,0,1,0,0" ? "" : ` gradientTransform="matrix(${m.join(" ")})"`;
      return this.def(JSON.stringify([m, p, style.stops]), id => p.length === 4 ? `<linearGradient id="${id}" gradientUnits="userSpaceOnUse" x1="${p[0]}" y1="${p[1]}" x2="${p[2]}" y2="${p[3]}"${flat}>${stops()}</linearGradient>` : `<radialGradient id="${id}" gradientUnits="userSpaceOnUse" fx="${p[0]}" fy="${p[1]}" fr="${p[2]}" cx="${p[3]}" cy="${p[4]}" r="${p[5]}"${flat}>${stops()}</radialGradient>`); })();
    return `${what}="url(#${id})"` + (this.globalAlpha < 1 ? ` ${what}-opacity="${+this.globalAlpha.toFixed(2)}"` : "");
  }
  // Is any of it to be seen?
  seen(more = 0) { const [x, y, w, h] = this.view, b = this.box; return !!b && b[2] + more >= x && b[0] - more <= x + w && b[3] + more >= y && b[1] - more <= y + h; }
  // A glow: the same line twice, wide and faint, below it.
  glow(d, w) { if (this.shadowBlur) for (const [k, a] of [[1.5, .16], [.7, .26]]) { const [h, o] = Pen.color(this.shadowColor); this.flush(); this.out.push({ d, rest: `fill="none" stroke="${h}" stroke-opacity="${+(o * a * this.globalAlpha).toFixed(2)}" stroke-width="${Pen.n(w + this.shadowBlur * k)}" stroke-linejoin="round" stroke-linecap="round"${this.clipped}` }); } }
  add(d, paint) {
    this.flush(); const rest = paint + this.clipped, last = this.out[this.out.length - 1];
    // The same color once more, and nothing shines through: one shape in several pieces.
    if (last && last.rest === rest && !/opacity|^\w+="url/.test(rest) && last.d.length < 9000) last.d += d; else this.out.push({ d, rest });
  }
  // Tiny things in a row, such as stars, rain or the windows of a city, become a few long lines: a tenth of the length.
  little(rest, x, y, tail, endX = 0, endY = 0) {
    if (this.clipped) return false; if (this.count++ % this.thin) return true; const all = this.tiny ||= new Map(); let o = all.get(rest); if (!o) all.set(rest, o = { rest, d: "", x: 0, y: 0 });
    x = Math.round(x); y = Math.round(y); o.d += `m${Pen.two(x - o.x, y - o.y)}${tail}`; o.x = x + endX; o.y = y + endY; return true;
  }
  flush() { const all = this.tiny; this.tiny = null; if (all) this.out.push(...all.values()); }
  rough(f) { const was = this.globalAlpha; this.globalAlpha = Math.max(.1, Math.round(was * 7) / 7); const r = f(); this.globalAlpha = was; return r; }
  fill(shape) {
    if (shape) { const raw = SHAPES.get(shape); if (!raw) return; const { m } = this, k = this.size; this.box = null; for (const [x, y] of [[-1, -1], [1, 1], [-1, 1], [1, -1]]) this.spot(x, y); if (!this.seen()) return; this.flush(); const id = this.def("shape" + raw, id => `<path id="${id}" d="${raw}"/>`); this.out.push({ use: `<use href="#${id}" transform="matrix(${m.map((v, i) => +v.toFixed(i < 4 && k < 9 ? 3 : 1)).join(" ")})" ${this.paint("fill", this.fillStyle)}${this.clipped}/>` }); return; }
    if (!this.d || !this.seen()) return; const { what, box: b } = this, flat = !this.fillStyle.stops;
    if (flat && what && what.dot) { const r = what.dot[2] * this.size; if (r < 2.6 && this.rough(() => this.little(`fill="none" stroke-width="${Math.max(.8, Math.round(r * 2.5) / 1.25)}" stroke-linecap="round" ${this.paint("stroke", this.fillStyle)}`, (b[0] + b[2]) / 2, (b[1] + b[3]) / 2, "h0"))) return; }
    if (flat && what && what.rect && b[2] - b[0] < 6 && b[3] - b[1] < 8) { const h = Math.round(b[3] - b[1]) || 1; if (this.little(`fill="none" stroke-width="${Pen.n(b[2] - b[0])}" ${this.paint("stroke", this.fillStyle)}`, (b[0] + b[2]) / 2, b[1], "v" + h, 0, h)) return; }
    // A curtain of light is made of hundreds of thin strips. A third of them, three times as wide, looks the same.
    if (!flat && what && what.rect && what.rect[2] < 4) { if (this.strips++ % 3) return; const [x, y, w, h] = what.rect; this.beginPath(); this.rect(x, y, w * 3, h); return this.add(this.d, this.paint("fill", this.fillStyle, [x, y, w * 3, h])); }
    this.glow(this.d, 0); this.add(this.d, this.paint("fill", this.fillStyle, what && what.rect));
  }
  stroke() {
    const w = this.lineWidth * this.size; if (!this.d || !this.seen(w)) return; const { what, box: b } = this, rest = () => `fill="none" ${this.paint("stroke", this.strokeStyle)} stroke-width="${Pen.n(w)}"` + (this.lineCap === "butt" ? "" : ` stroke-linecap="${this.lineCap}"`) + (this.lineJoin === "miter" ? "" : ` stroke-linejoin="${this.lineJoin}"`);
    if (what && what.line && b[2] - b[0] < 30 && b[3] - b[1] < 30 && !this.strokeStyle.stops) { const l = what.line, m = this.m, X = Math.round((l[2] - l[0]) * m[0] + (l[3] - l[1]) * m[2]), Y = Math.round((l[2] - l[0]) * m[1] + (l[3] - l[1]) * m[3]); if (this.rough(() => this.little(rest(), l[0] * m[0] + l[1] * m[2] + m[4], l[0] * m[1] + l[1] * m[3] + m[5], "l" + Pen.two(X, Y), X, Y))) return; }
    // A line that fades from one end to the other, as a shooting star does: three pieces, each a little more solid. Hundreds of gradients would be too long.
    if (what && what.line && this.strokeStyle.stops && this.strokeStyle.stops.length === 2 && !this.clipped) {
      const l = what.line, m = this.m, [a, b] = this.strokeStyle.stops.map(s => Pen.color(s[1])), on = (k, i) => [l[0], l[1]].reduce((s, _, j) => s + (l[j] + (l[j + 2] - l[j]) * k) * m[j * 2 + i], m[4 + i]), was = this.globalAlpha, W = Math.max(.6, Math.round(w * 2) / 2);
      for (let i = 0; i < 3; i++) { const k = (i + .5) / 3, x = on(i / 3, 0), y = on(i / 3, 1), X = Math.round(on((i + 1) / 3, 0) - x), Y = Math.round(on((i + 1) / 3, 1) - y); this.globalAlpha = Math.max(.05, Math.round(was * (a[1] + (b[1] - a[1]) * k) * 8) / 8); if (X || Y) this.little(`fill="none" ${this.paint("stroke", k < .5 ? a[0] : b[0])} stroke-width="${W}"`, x, y, "l" + Pen.two(X, Y), X, Y); } this.globalAlpha = was; return;
    }
    this.glow(this.d, w); this.add(this.d, rest());
  }
  fillRect(x, y, w, h) { const { d, box, what } = this; this.beginPath(); this.rect(x, y, w, h); this.fill(); Object.assign(this, { d, box, what }); }
  fillText(text, x, y) {
    const f = /(?:(\d{3}|bold) )?([\d.]+)px (.+)/.exec(this.font); if (!f || this.fillStyle.stops) return; const size = +f[2], box = this.box; this.box = null; this.spot(x - size, y - size); this.spot(x + size * text.length, y + size); const seen = this.seen(); this.box = box; if (!seen || this.count++ % this.thin) return; this.flush();
    const m = this.m, plain = this.even && !m[1], X = plain ? x * m[0] + m[4] : x, Y = plain ? y * m[3] + m[5] : y, k = plain ? this.size : 1, group = `font-family="${f[3].replace(/["<>&]/g, "")}" font-size="${Pen.n(size * k)}"${f[1] ? ` font-weight="${f[1]}"` : ""}${this.textAlign === "center" ? " text-anchor=\"middle\"" : ""}${this.textBaseline === "middle" ? " dominant-baseline=\"central\"" : ""}${this.clipped}`;
    this.out.push({ group, use: `<text x="${Pen.n(X)}" y="${Pen.n(Y)}"${plain ? "" : ` transform="matrix(${m.map(v => +v.toFixed(3)).join(" ")})"`} ${this.paint("fill", this.fillStyle)}>${text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")}</text>` });
  }
  clip() { const on = this.clipped, d = this.d, id = this.def("clip" + on + d, id => `<clipPath id="${id}"${on}><path d="${d}"/></clipPath>`); this.clipped = ` clip-path="url(#${id})"`; }
  get text() { this.flush(); let open = "", s = ""; for (const o of this.out) { const g = o.group || ""; if (g !== open) { s += (open ? "</g>" : "") + (g ? `<g ${g}>` : ""); open = g; } s += o.use || `<path d="${o.d}" ${o.rest}/>`; } return s + (open ? "</g>" : ""); }
}
// Ready-made shapes, as the line around them.
const SHAPES = new Map([[LEAF, (() => { let d = ""; const put = (x, y) => d += (d ? "L" : "M") + x.toFixed(3) + " " + y.toFixed(3); leafLine({ lineTo: put, closePath() { d += "Z"; } }); return d; })()]]);
/* The landscape of this window, cut to the place x, y, w, h. `W` and `H` are the whole window. At its very foot lie three
   stripes with the colors of the lights: the water in Claude reads them there, and never shows them. */
const STRIPE = .012, MOST = 88000;
let sceneWas = ["", ""];
function claudeScene(W, H, place, theme, day, art) {
  const key = JSON.stringify([W, H, place, theme.id, theme.n, theme.d, day, art]); if (sceneWas[0] !== key) sceneWas = [key, drawClaudeScene(W, H, place, theme, day, art)]; return sceneWas[1];
}
function drawClaudeScene(W, H, place, theme, day, art) {
  const p = palette(theme, day), [x, y, w, h] = place.map(v => Math.round(v * 10) / 10), a = .25 / W, b = .75 / H, l = a * a + b * b, all = `x="${x}" y="${y}" width="${w}" height="${h}"`;
  let land = ""; for (const thin of art ? [1, 2, 3, 5, 9, 40] : []) { const pen = new Pen(x, y, w, h, thin); paintScene(pen, W, H, theme, day); const t = pen.text; land = `<defs>${pen.defs.join("")}</defs>${t}`; if (land.length < MOST) break; land = ""; }
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${x} ${y} ${w} ${h}" preserveAspectRatio="none"><defs><linearGradient id="ground" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="${(a / l).toFixed(1)}" y2="${(b / l).toFixed(1)}"><stop offset="0" stop-color="${p.bg1}"/><stop offset="1" stop-color="${p.bg2}"/></linearGradient></defs>${land}`
    + `<rect ${all} fill="url(#ground)"${land ? ` opacity="${day ? .42 : .36}"` : ""}/>` + [p.first, p.second, p.third].map((c, i) => `<rect x="${(x + w * i / 3).toFixed(1)}" y="${(y + h * (1 - STRIPE)).toFixed(1)}" width="${(w / 3 + .5).toFixed(1)}" height="${(h * STRIPE + .5).toFixed(1)}" fill="${c}"/>`).join("") + "</svg>";
}
/* Colors for Claude. Its surfaces go from the page (the darkest) up to its menus, close together; what is written on
   them has to be easy to read on every one. */
function claudeColors(theme, day) {
  const p = palette(theme, day), [low, , high] = [p.bg1, p.bg2, p.panel].sort((a, b) => light(a) - light(b)), top = day ? high : mix(high, "#ffffff", .03), ground = day ? mix(top, low, Math.min(1, .5)) : mix(top, low, .8);
  const s = day ? [ground, mix(ground, top, .55), top, top] : [ground, mix(ground, top, .45), mix(ground, top, .8), top], read = (c, least) => seen(c, p.text, s, least);
  return { anchors: { "surface-0": s[0], "surface-1": s[1], "surface-2": s[2], "surface-3": s[3], "text-primary": p.text, "text-secondary": read(mix(p.soft, p.text, .5), 6), "text-muted": read(mix(p.faint, p.text, .15), 4.7) },
    roles: { accent: p.accent, danger: p.bad, success: p.ok, warning: p.warn, pro: read(p.second, 4.5) },
    bubble: { back: seen(mix(p.panel, p.first, day ? .2 : .26), p.panel, [p.text], 6), text: p.text, line: mix(p.panel, p.first, .55) } };
}
/* The parcel. `place`: where Claude lies, in the measures of this page. The glass is the same as here: its color, how clear it
   is and how much it frosts. Here the light behind it is turned down as well (`dim`), Claude's glass can only be tinted, so
   both go into one tint. */
function claudeLook(place) {
  const theme = THEME(UI.theme), day = !!UI.day, look = { label: theme.name.slice(0, 60), day, ...claudeColors(theme, day) }; if (!glaze.on) return look;
  const W = innerWidth, H = innerHeight, p = palette(theme, day), { a, dim } = glaze.now || { a: .6, dim: 0 }, k = 1 - .62 * dim, b = 1 / (.5 + .5 * k), through = day ? k * b : 1 - dim, lift = day ? 127.5 * (1 - k) * b : 0, solid = 1 - through * (1 - a), n = v => Math.round(v * 1e4) / 1e4;
  look.glass = { tint: hexOf(rgbOf(p.panel).map(v => (v * a + lift * (1 - a)) / solid)), opacity: n(clampTo(solid, 0, 1)), blur: n(clampTo(((glaze.frost / 100) ** 1.5 * 34 + .4) * (UI.zoom || 1), 0, 64)) };
  look.water = { x: n(place[0] / W), y: n(place[1] / H), w: n(place[2] / W), h: n(place[3] / H), ratio: n(W / H), flow: n(more().still ? 0 : glaze.flow / 60), day: day ? 1 : 0 };
  look.svg = claudeScene(W, H, place, theme, day, !more().noart); return look;
}
