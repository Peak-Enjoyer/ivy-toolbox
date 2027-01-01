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
