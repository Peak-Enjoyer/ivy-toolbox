/* The themes: their colors, and the little drawings that drift behind the window.
   The ponies' colors are the ones of their coats, manes, eyes and clothes. All drawings are made here. */
const rgbOf = c => [1, 3, 5].map(i => parseInt(c.substr(i, 2), 16));
const hexOf = v => "#" + v.map(x => Math.max(0, Math.min(255, Math.round(x) || 0)).toString(16).padStart(2, "0")).join("");

/* ---- counting with colors, the way eyes see them */
const linear = v => (v /= 255) <= .04045 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4;
const gamma = v => 255 * (v <= .0031308 ? v * 12.92 : 1.055 * v ** (1 / 2.4) - .055);
const toLab = c => {
  const [r, g, b] = rgbOf(c).map(linear);
  const l = Math.cbrt(.4122214708 * r + .5363325363 * g + .0514459929 * b), m = Math.cbrt(.2119034982 * r + .6806995451 * g + .1073969566 * b), s = Math.cbrt(.0883024619 * r + .2817188376 * g + .6299787005 * b);
  return [.2104542553 * l + .793617785 * m - .0040720468 * s, 1.9779984951 * l - 2.428592205 * m + .4505937099 * s, .0259040371 * l + .7827717662 * m - .808675766 * s];
};
const fromLab = ([L, a, b]) => {
  const l = (L + .3963377774 * a + .2158037573 * b) ** 3, m = (L - .1055613458 * a - .0638541728 * b) ** 3, s = (L - .0894841775 * a - 1.291485548 * b) ** 3;
  return hexOf([4.0767416621 * l - 3.3077115913 * m + .2309699292 * s, -1.2684380046 * l + 2.6097574011 * m - .3413193965 * s, -.0041960863 * l - .7034186147 * m + 1.707614701 * s].map(v => gamma(Math.max(0, v))));
};
const mix = (a, b, t) => { const x = toLab(a), y = toLab(b); return fromLab(x.map((v, i) => v + (y[i] - v) * t)); };
const light = c => { const [r, g, b] = rgbOf(c).map(linear); return .2126 * r + .7152 * g + .0722 * b; };
const contrast = (a, b) => { const x = light(a), y = light(b); return (Math.max(x, y) + .05) / (Math.min(x, y) + .05); };
// Moves a color toward another one until it can be told from everything it stands on.
const seen = (c, toward, on, least) => { for (let t = 0; t <= 1; t += .04) { const x = mix(c, toward, t); if (on.every(o => contrast(x, o) >= least)) return x; } return toward; };
const inkOn = (c, dark) => { const d = mix(dark, "#000000", .35); return contrast("#ffffff", c) >= 4.5 || contrast("#ffffff", c) > contrast(d, c) ? "#ffffff" : d; };

/* ---- the themes
   menu from, menu to, page from, page to, panel, text, first, second and third color */
const THEMES = [
  ["ponies", "My Little Pony"],
  { id: "trixie", name: "Trixie", about: "The Great and Powerful, with cape, hat and stars", motif: "magic",
    n: "#4a3596 #2b1d5e #191237 #241a4e #2c215c #d8eefb #6cb2ea #9c82da #faf99d", d: "#7b5ace #6e4386 #e6f4fd #b8e0f9 #f6fbff #2b1d4a #7b5ace #338fcc #faf99d" },
  { id: "twilight", name: "Twilight Sparkle", about: "Lavender coat, midnight mane, one pink stripe", motif: "sparkle",
    n: "#243870 #132248 #0f1736 #1a2350 #212d60 #f1e2f8 #cc9cdf #ea428b #8d5da4", d: "#243870 #132248 #f3e7f8 #e0c3eb #fcf8fe #1a2350 #652d87 #ea428b #cc9cdf" },
  { id: "pinkie", name: "Pinkie Pie", about: "Pink on pink, balloons and confetti", motif: "party",
    n: "#bb1c76 #7d1150 #2e0b21 #451230 #4e1737 #fdeaf2 #eb458b #7ed0f2 #faf5ab", d: "#f5b7d0 #e89cbf #fdeef4 #fbd8e6 #fffafc #55102f #eb458b #196e91 #7ed0f2" },
  { id: "rainbow", name: "Rainbow Dash", about: "Sky blue, clouds and all six stripes", motif: "clouds",
    n: "#1b6fa3 #0f3f63 #0a1d2e #11304a #173a58 #e6f7fe #9bdbf5 #ec4141 #fde85f", d: "#9bdbf5 #8cc7e7 #e9f8fe #c9ecfa #fafdff #123347 #1b98d1 #ec4141 #fde85f" },
  { id: "fluttershy", name: "Fluttershy", about: "Butter yellow, soft pink and teal eyes", motif: "meadow",
    n: "#02534d #033a36 #07201e #0c302d #113e3a #fbf8d2 #f3b5cf #faf5ab #02aca4", d: "#f3b5cf #eba5c4 #fdfce4 #faf5ab #fffef5 #0c4541 #02aca4 #e581b1 #e9d461" },
  { id: "rarity", name: "Rarity", about: "White, royal purple and sapphires", motif: "gems",
    n: "#4a1767 #2e0d43 #160925 #231238 #2d1a47 #eaeef0 #7dd1f5 #5e50a0 #b8e1f0", d: "#5e50a0 #4a1767 #f1f3f5 #dfe4e8 #fcfdfd #2c1042 #5e50a0 #3977b8 #7dd1f5" },
  { id: "applejack", name: "Applejack", about: "Orange, straw and red apples", motif: "apples",
    n: "#6d4520 #452a11 #1f1309 #30200f #3b2713 #fdf6d6 #faba62 #ec3f41 #6bb944", d: "#faba62 #ef9c54 #fefae2 #fbecb8 #fffdf5 #43250b #ef6f2f #287916 #ec3f41" },
  { id: "luna", name: "Princess Luna", about: "The night sky and a quiet moon", motif: "night",
    n: "#282d5a #12162c #0b0f20 #161b39 #1e2450 #e3e6fb #9990f2 #67e6d0 #844fde", d: "#363e7a #282d5a #e9eafa #c9c5f7 #f9f9ff #12162c #4b37ca #0c6182 #00b6a3" },
  { id: "celestia", name: "Princess Celestia", about: "White, gold and the colors of the dawn", motif: "sun",
    n: "#5f2f7a #3e1d52 #1e1028 #2f1b3e #3a234b #fef7fb #ffe398 #f2c4fd #8cdee4", d: "#aedefc #f2c4fd #fef9fc #fbe6f1 #ffffff #47265c #9e5db5 #e9bf6e #48baa9" },
  { id: "cadance", name: "Princess Cadance", about: "Pink, violet, gold and hearts", motif: "hearts",
    n: "#732da2 #46186b #230d32 #351748 #421f57 #ffe6f2 #fa99ca #fae37d #75e8ee", d: "#ffcbe4 #c697f4 #fff3f9 #fad9ea #fffbfd #4a1a66 #d03092 #8034ba #e4c137" },
  { id: "starlight", name: "Starlight Glimmer", about: "Lilac and purple with a line of mint", motif: "ribbons",
    n: "#69328f #371650 #1b0c28 #2a163c #351d4a #fbe9fd #9be9d8 #f2c7f8 #8640b4", d: "#69328f #562875 #fbeefd #f2c7f8 #fffbff #3a1654 #8640b4 #08bab7 #9be9d8" },
  { id: "sunset", name: "Sunset Shimmer", about: "Gold and flaming red", motif: "embers",
    n: "#a11137 #610c25 #220a0c #3a1210 #491a14 #fff3c4 #ffca54 #e1464a #7ff3cf", d: "#ffca54 #f1ae48 #fff8e4 #ffeeaa #fffdf5 #571020 #e1464a #128574 #e19d00" },
  { id: "vinyl", name: "DJ Pon-3", about: "Electric blue, cyan and loud music", motif: "beat",
    n: "#1f3e7d #122449 #090e1b #101a30 #17233f #ffffe8 #05ece6 #3167cc #cb4db6", d: "#3167cc #1f3e7d #fdfdee #f0ebdc #fffffb #16264a #3167cc #cb4db6 #05ece6" },

  ["special", "Made for you"],
  { id: "spin", name: "Purple Spin", about: "Your Spin purple preset, turning light and all", motif: "spin", pic: "ivy:tunnel",
    n: "#2c0b57 #14052b #0b0416 #190831 #220d42 #f0e4ff #9742ff #cfa8ff #7300ff", d: "#7300ff #4e00b3 #f8f2ff #e4d0ff #ffffff #2a0a52 #7300ff #9742ff #cfa8ff" },
  { id: "ivy", name: "Ivy & Butterflies", about: "The loop from your water cooler, grown around the window", motif: "ivy", pic: "ivy:ivy",
    n: "#10382c #0a231b #071714 #0d2a22 #123429 #e9f8ea #7ddc84 #ff9bdc #8fdcff", d: "#2c7339 #1c532b #f3fbf1 #d6efd4 #fbfffa #143a22 #2f8a3c #d9489f #2f8fc4" },

  ["claude", "Claude"],
  { id: "claude", name: "Clay", about: "Warm orange, like your claude preset", motif: "spark", pic: "ivy:claude-surf",
    n: "#8a4027 #542817 #1d1411 #2e1f19 #392821 #faf0e6 #e08560 #f0b08c #e8d5b7", d: "#b4552f #8f4024 #fbf7ef #f0e6d6 #fffefa #3d2a20 #c15f3c #6d7842 #e8b08a" },
  { id: "ivory", name: "Claude Ivory", about: "Cream paper, ink and a little terracotta", motif: "pages", pic: "ivy:claude-coder",
    n: "#3b3833 #282622 #1a1917 #24221f #2e2b27 #f5f0e6 #d97757 #c9b99a #8fa3b8", d: "#ebe4d3 #ddd3bd #faf9f5 #f0eee6 #ffffff #1f1e1b #c9623f #5f7285 #c8b68f" },
  { id: "clcode", name: "Claude Code", about: "A terminal late at night", motif: "code", pic: "ivy:claude-coder",
    n: "#26201d #171311 #0d0b0a #16120f #1d1815 #f3ece6 #e07a4f #7fc8a0 #f2c078", d: "#3a2f2a #251d19 #f8f5f1 #ebe3db #ffffff #241c18 #c85f36 #2f7d57 #d99a3f" },
  { id: "thinking", name: "Claude Thinking", about: "One spark after another until it connects", motif: "spark", pic: "ivy:claude-spark",
    n: "#4b2f5e #2a1a3a #140d1e #21162f #2b1e3c #f8eefb #f08a62 #b79cf0 #ffd9a0", d: "#6b4685 #4b2f5e #fbf7fc #eee2f3 #ffffff #2e1c3c #cc5c36 #7c5bc4 #ffc27a" },
  { id: "opus", name: "Opus", about: "A concert hall: deep red, black and gold", motif: "beat", pic: "ivy:claude-spark",
    n: "#5c1a22 #330d13 #160709 #240d11 #301419 #fbeee6 #e2674a #e0b25c #a8404c", d: "#7c2430 #571720 #fdf8f4 #f3e3da #ffffff #3a1218 #b8432f #8f6a12 #e0b25c" },
  { id: "sonnet", name: "Sonnet", about: "Roses, an evening and a letter", motif: "petals", pic: "ivy:claude-ivy",
    n: "#34406e #1f2747 #10142a #1b2140 #242b50 #f3eefb #f0907c #a9b8f5 #f2c5b5", d: "#4c5c96 #36447a #f8f8fd #e4e6f6 #ffffff #1f2747 #c8543f #4f5fae #f2b5a5" },
  { id: "haiku", name: "Haiku", about: "Bamboo, still water, very little else", motif: "leaves", pic: "ivy:claude-diver",
    n: "#2c4a40 #1a2f28 #0e1a16 #172822 #20342d #eef6ee #e8946a #9ccfae #dcd9a6", d: "#dfe8d6 #c9d8c0 #fbfcf7 #edf2e6 #ffffff #20342b #b9572f #3d7a5c #b6c98e" },
  { id: "fable", name: "Fable", about: "Lanterns over a forest from a storybook", motif: "embers", pic: "ivy:claude-ivy",
    n: "#1f4752 #122c34 #0a181d #12262d #1a323a #f6efdc #f0a35a #8fd0c0 #e8806a", d: "#2b6170 #1c4653 #fbf9f0 #e9eadb #fffefa #15333c #b85c1c #24776a #f0b56a" },
  { id: "clnight", name: "Claude at Night", about: "Slate blue dark, and one warm light left on", motif: "night", pic: "ivy:claude-spark",
    n: "#2b3038 #1b1f25 #101317 #191d23 #22272e #eef0f2 #e58a66 #93a9c4 #f0cfa0", d: "#3d4550 #2a3038 #f6f7f8 #e3e7eb #ffffff #1f242a #bf5a36 #48648a #eec28c" },

  ["pastel", "Pastel"],
  { id: "cotton", name: "Cotton Candy", about: "Pink that melts into sky blue", motif: "bubbles",
    d: "#ffcbe6 #c3e4ff #fff7fc #ebf5ff #ffffff #4b3a5e #d9629f #4f9fdd #ffc8e4", n: "#5d4569 #3d4a6b #211c2c #2a2f44 #352c45 #fdeffa #ffb3da #a8d8ff #d9b8ff" },
  { id: "lavender", name: "Lavender Milk", about: "Soft lilac and cream", motif: "petals",
    d: "#d9ccf5 #c7b7ee #faf8ff #ece5fb #ffffff #3e3460 #8468d1 #cf83c1 #c7b7ee", n: "#4c4373 #342d54 #1d1a2e #2a2543 #332d50 #f1ecff #c7b7ee #f0b6de #a9c7ff" },
  { id: "mint", name: "Mint Cream", about: "Fresh, light green", motif: "bubbles",
    d: "#bdebd5 #a5dfc6 #f6fdfa #dcf5ea #ffffff #1f4a3c #2c9473 #4a9dc4 #bdebd5", n: "#2d5c4c #1e4035 #11221d #1a342b #214036 #e8fbf3 #a5e8cc #ffd6a5 #9fd8ef" },
  { id: "peach", name: "Peach Sorbet", about: "Apricot and rose", motif: "petals",
    d: "#ffd3bd #ffbfae #fffaf6 #ffe8dc #ffffff #5a3426 #df6c50 #cf7a98 #ffd3bd", n: "#6d4537 #4a2e25 #241713 #36231d #432c25 #fff0e8 #ffb59a #ffcf9e #f5a3bd" },
  { id: "sky", name: "Baby Blue", about: "A clear morning", motif: "clouds",
    d: "#c2dffa #aed0f5 #f6faff #dfeefd #ffffff #22405f #3a7ecb #8f7dda #ffffff", n: "#304f71 #213850 #121d29 #1c2c3f #24384f #eaf4ff #a9d2fb #cbbcff #ffd9e8" },
  { id: "butter", name: "Buttercream", about: "Vanilla and honey", motif: "bubbles",
    d: "#fdeebb #f9e09c #fffef7 #fdf4d6 #ffffff #54431a #ad7f14 #d97f57 #fbdc85", n: "#5f5229 #40371b #201b0f #322b18 #3d3520 #fff8df #f7dc8f #ffb892 #c5e1a5" },
  { id: "sakura", name: "Cherry Blossom", about: "Petals in the wind", motif: "petals",
    d: "#fbd3dc #f4bccb #fffafb #fde6eb #ffffff #5b2c3a #d3607f #7e9f63 #f4a9bd", n: "#5d3541 #3f232c #21151a #321f26 #3e2831 #ffeef2 #f7b1c3 #cfe0b4 #ffd9b8" },
  { id: "macaron", name: "Macarons", about: "A little of every pastel", motif: "bubbles",
    d: "#f9d0dd #cfe8c9 #fffcf9 #efeafc #ffffff #4a3f52 #b9608b #5f9157 #f2c879", n: "#564257 #3c4f44 #1f1b22 #2a2a33 #35313d #faf2f7 #f5bcd0 #bfe0b6 #f5d692" },

  ["colors", "Classic"],
  { id: "graphite", name: "Graphite", about: "The look until now, and paper by day", motif: "none", pic: "ivy:hex",
    n: "#1b1c1f #17181b #141517 #141517 #1c1d20 #f1f1ee #f1f1ee #a9abb1 #7d8087", d: "#e9e9e6 #e1e1dd #f8f8f6 #f1f1ee #ffffff #1d1e21 #2a2b2f #6b6e76 #b9bbc1" },
  { id: "black", name: "Pure Black", about: "For OLED monitors and dark rooms", motif: "none", pic: "ivy:blackhole",
    n: "#000000 #000000 #000000 #000000 #0c0c0e #f4f4f4 #4da3ff #9cc9ff #5c5c66", d: "#ffffff #f4f4f4 #ffffff #ffffff #ffffff #0a0a0a #0058d0 #3a3a3a #a0a0a0" },
  { id: "midnight", name: "Midnight Blue", about: "Deep blue with a little gold", motif: "night", pic: "ivy:galaxy",
    n: "#17274a #0d1730 #091021 #101a33 #16223f #e5edff #5b8def #8fb4ff #ffd166", d: "#1f3a6e #16294f #f3f7fd #dfe8f8 #ffffff #14213d #2f62c9 #a87400 #8fb4ff" },
  { id: "ocean", name: "Ocean", about: "Teal water and bubbles", motif: "bubbles", pic: "ivy:water",
    n: "#0c4a58 #072f3a #051a21 #0a2a34 #0f3742 #e0f7fa #3fd0d8 #6ee7b7 #f9c784", d: "#0f6f7c #0b525c #f3fbfc #d2eff2 #ffffff #0b3a43 #0f8b9a #c0682a #7fd6de" },
  { id: "forest", name: "Forest", about: "Moss, bark and falling leaves", motif: "leaves", pic: "ivy:ridges",
    n: "#24432f #172c1f #0e1812 #16261b #1d3124 #eaf5ec #7fcf8f #d9c27a #b98b5e", d: "#3c6b49 #2a4f35 #f6faf4 #dfeddc #ffffff #1d3325 #3c8451 #98690f #b9d8a8" },
  { id: "ember", name: "Ember", about: "Glowing coals", motif: "embers", pic: "ivy:fire",
    n: "#612216 #35110b #170b09 #281310 #341a15 #ffece3 #ff7a45 #ffb547 #ff4d5e", d: "#b9421f #8f2f17 #fff9f5 #fde4d8 #ffffff #4b1c10 #d4502c #a36a00 #ffb547" },
  { id: "rose", name: "Rosé", about: "Wine red and dusty pink", motif: "petals",
    n: "#50283a #311823 #1a1014 #2a1921 #35212b #fbeaf0 #f28ca9 #e9b872 #b48ead", d: "#8f3c57 #6f2b42 #fdf7f9 #f6e1e7 #ffffff #42182a #b8446a #96671a #e8a9bb" },
  { id: "mocha", name: "Mocha", about: "Coffee, milk and caramel", motif: "none", pic: "ivy:lava",
    n: "#4f3d31 #33271f #1b1612 #2a211b #352a22 #f5ebe0 #d4a373 #e6ccb2 #a3b18a", d: "#77583f #5a4231 #fbf8f3 #eee3d6 #fffefb #3a2a1f #9a6a3f #5f7a45 #d4a373" },
  { id: "glacier", name: "Glacier", about: "Cool grey-blue and snow", motif: "snow", pic: "ivy:frost",
    n: "#2f4059 #1f2b3c #141b26 #1f2937 #273445 #e6eef7 #88c0d0 #b5a4d8 #e5e9f0", d: "#4c6a8c #38516d #f7f9fc #e2e9f2 #ffffff #223246 #3d7ea6 #7a62ad #c5d6e8" },
  { id: "neon", name: "Neon City", about: "Pink, cyan and very late", motif: "beat", pic: "ivy:synth",
    n: "#210d38 #0d0618 #090410 #150a24 #1d1030 #f7eaff #ff2bd6 #00e5ff #ffe600", d: "#7a1fa8 #4d0f73 #fdf7ff #efdcfb #ffffff #2b0b40 #c4139f #007f99 #ffe600" },

  ["places", "Places"],
  { id: "aurora", name: "Northern Lights", about: "Green and violet curtains over the snow", motif: "snow", pic: "ivy:aurora",
    n: "#14424a #0b262e #07131b #0e222c #152e39 #e6fbf6 #4fe3a8 #b48cff #6fd6ff", d: "#1d6b70 #124a50 #f4fcfa #d9f1ec #ffffff #0f343b #0f8a66 #7a4fd0 #7fe0c4" },
  { id: "galaxy", name: "Galaxy", about: "Dust, a ringed planet and a lot of room", motif: "sparkle", pic: "ivy:galaxy",
    n: "#33215f #1c1139 #0c0719 #180f2c #22173c #f0eaff #a877ff #ff77c8 #62c8ff", d: "#4a3190 #30206a #f8f6ff #e5defa #ffffff #24174a #7040d8 #c23a8c #7fb8ff" },
  { id: "synthwave", name: "Synthwave", about: "A striped sun and a road made of light", motif: "sparkle", pic: "ivy:synth",
    n: "#47136b #260a3f #11051f #1f0b36 #2a1246 #ffeafc #ff4fa8 #35e0ff #ffc04a", d: "#7a24a8 #511478 #fff7fd #f8dff2 #ffffff #350f52 #d01f80 #0a7f9c #ffb04a" },
  { id: "reef", name: "Coral Reef", about: "Warm water, coral and small fish", motif: "bubbles", pic: "ivy:water",
    n: "#0b4f6c #07324a #04182a #08273e #0e334d #e4f8ff #ff8b6e #4fd8d0 #ffd166", d: "#0f7c9c #0a5c78 #f2fcfe #cdeef4 #ffffff #083a4e #d6492c #087f88 #ffc24d" },
  { id: "autumn", name: "Autumn", about: "Red maples and dry leaves", motif: "leaves", pic: "ivy:liquid",
    n: "#6b331a #3f1d10 #1c0f0a #2e1a11 #392217 #fdefe0 #f08a3c #e0524a #e8c15a", d: "#9c4a1f #743313 #fdf8f1 #f6e3cf #ffffff #44210f #bd5414 #a8322c #e8b04a" },
  { id: "lagoon", name: "Tropical Evening", about: "Palms, warm sea and the last sun", motif: "sparkle", pic: "ivy:ripples",
    n: "#8a2f5a #4a1a44 #1e0c24 #351638 #421f45 #ffeee6 #ff8a5c #ff6fa0 #ffd37a", d: "#d9577a #a53a68 #fff8f3 #ffe2d6 #ffffff #4a1a3c #cf4a52 #b0407e #ffb870" },
  { id: "rainy", name: "Rainy City", about: "Wet windows and lights below", motif: "rain", pic: "ivy:coolant",
    n: "#2b3f55 #1a2838 #0d151f #16222f #1f2d3c #e6eef6 #6fb4e8 #f2b66a #9fb2c8", d: "#46627f #314a63 #f5f8fb #dbe5ee #ffffff #1b2b3b #2c6fa8 #a0620f #9cc0dd" },
  { id: "dunes", name: "Desert", about: "Sand, rock and a wide sky", motif: "sand", pic: "ivy:lava",
    n: "#6e3f2c #43251b #1d110d #302018 #3b281f #fcefdf #f0a35e #d96c5a #7fc4c0", d: "#c98a52 #a86a38 #fefaf3 #f7e6cd #ffffff #4a2c18 #b55a1e #1f7a78 #f0c070" },
  { id: "pumpkin", name: "Pumpkin Night", about: "A big moon and glowing grins", motif: "embers", pic: "ivy:fire",
    n: "#3f2359 #241236 #0f0818 #1d1029 #281838 #fdeede #ff8f2e #a6e05a #b27cf0", d: "#5b3480 #3e205c #fdf9f4 #f6e6d6 #ffffff #2c1642 #c85a08 #4f7a14 #ffb04a" },
  { id: "cabin", name: "Winter Cabin", about: "Deep snow and one lit window", motif: "snow", pic: "ivy:snow",
    n: "#274463 #162a41 #0b1522 #142335 #1d2f45 #eef5fd #ffc06a #8fc4f0 #e07a6a", d: "#3f688f #2b4c6e #f7fbff #dce9f5 #ffffff #18304a #a35f0c #2c6fa8 #ffcf8a" },

  ["moods", "Made for the sync presets"],
  { id: "storm", name: "Thunderstorm", about: "Heavy clouds and lightning over the city", motif: "rain", pic: "ivy:ripples",
    n: "#333a6b #1a1e3d #0c0f1f #1b2038 #232a49 #eef0ff #8f9bff #f4f1a8 #7d63c8", d: "#5a629e #3d4378 #f5f6fc #dfe3f3 #ffffff #1c2140 #4a55c4 #8a7a10 #7d63c8" },
  { id: "lava", name: "Lava Lamp", about: "Warm wax that rises, sinks and melts together", motif: "wax", pic: "ivy:lava",
    n: "#7a1560 #420a3c #1a0524 #34103a #421848 #ffeef0 #ff6a2f #ffb000 #c93ad8", d: "#a8208a #74125e #fff7f8 #fbe0ea #ffffff #43103c #d6420c #a3189a #ffb347" },
  { id: "hyper", name: "Hyperspace", about: "Every star a streak of light", motif: "shooting", pic: "ivy:warp",
    n: "#16264f #0a1330 #02040a #081022 #101b36 #eef5ff #8fc0ff #ffffff #2f6bff", d: "#2f4f9a #1c3470 #f6f9ff #dce7fb #ffffff #0f1d42 #1f55d0 #4a6ab0 #8fc0ff" },
  { id: "hole", name: "Black Hole", about: "Glowing dust on its last round", motif: "embers", pic: "ivy:blackhole",
    n: "#3a1a0c #1c0c06 #060304 #120806 #1f110b #fff0e4 #ff8a2a #ffb347 #a83a10", d: "#8a3d12 #5c270b #fffaf5 #fbe6d6 #ffffff #35170a #c4520a #8f5a06 #ffb347" },
  { id: "matrix", name: "Code Rain", about: "Green characters, falling all night", motif: "code", pic: "ivy:code",
    n: "#0c3a20 #061f11 #020805 #06140c #0b2014 #e4ffee #2bff7a #b6ffce #00a844", d: "#1c6b3e #114a29 #f4fcf7 #d9f3e3 #ffffff #0c3019 #0a8a42 #3f6a4e #6fe09a" },
  { id: "reactor", name: "Reactor", about: "A blue core that hums and breathes", motif: "spin", pic: "ivy:reactor",
    n: "#0b3a66 #06203c #030b16 #07182b #0c2440 #e6f7ff #22ddff #6aa8ff #0057ff", d: "#125f9e #0b4272 #f3fafe #d5ebf8 #ffffff #0a2c4a #0579a8 #2a5ccc #45d6f5" },
  { id: "heart", name: "Heartbeat", about: "Two beats and a pause", motif: "hearts", pic: "ivy:pulse",
    n: "#7a1028 #440815 #1a0509 #310b13 #3e121b #ffecef #ff5a72 #ffb3bd #c01636", d: "#b01c3c #7c1028 #fff7f8 #fbdfe4 #ffffff #44101c #cc1f42 #a0405a #ff9aa8" },
];
const THEME = id => id === "own" ? ownTheme() : THEMES.find(t => t.id === id) || THEMES.find(t => t.id === "trixie");

// A theme out of two or three colors of one's own.
const OWN = { base: "#6a3df0", first: "#ff7ac6", second: "#5ad1ff", motif: "sparkle" };
function ownTheme() {
  const o = { ...OWN, ...((UI.more || {}).own || {}) }, b = o.base;
  return { id: "own", name: "My own", about: "Three colors of your choice", motif: o.motif,
    n: [mix(b, "#000000", .42), mix(b, "#000000", .62), mix(b, "#07070b", .82), mix(b, "#07070b", .72), mix(b, "#07070b", .66), mix(b, "#ffffff", .92), o.first, o.second, b].join(" "),
    d: [mix(b, "#ffffff", .12), mix(b, "#000000", .18), mix(b, "#ffffff", .94), mix(b, "#ffffff", .84), mix(b, "#ffffff", .98), mix(b, "#000000", .74), o.first, o.second, b].join(" ") };
}

/* Everything the window needs, worked out from the nine colors. Text always stays readable. */
const paletteCache = {};
function palette(theme, day) {
  const text9 = day ? theme.d : theme.n, key = text9 + theme.n;
  if (paletteCache[key]) return paletteCache[key];
  let [m1, m2, b1, b2, panel, text, a, b, c] = text9.split(" "); const on = [panel, b1, b2];
  const raise = mix(panel, text, day ? .07 : .1), all = [...on, raise];
  const menuInk = [mix("#ffffff", m1, .04), text, mix(text, "#000000", .5)].reduce((x, y) => Math.min(contrast(x, m1), contrast(x, m2)) >= Math.min(contrast(y, m1), contrast(y, m2), 7) ? x : y);
  const away = light(menuInk) > .5 ? "#000000" : "#ffffff";
  [m1, m2] = [m1, m2].map(m => seen(m, away, [menuInk], 4.8));
  // The chosen line in the menu: a little lighter, or darker where light would swallow the writing.
  const soft9 = mix(menuInk, m1, .2), sel = day && light(m1) > .4 ? mix(m1, "#ffffff", .5) : [mix(m1, menuInk, .17), mix(m1, menuInk, .12), mix(m1, "#000000", .22), mix(m1, away, .3)].find(x => contrast(menuInk, x) >= 4.8 && contrast(soft9, x) >= 3.8) || mix(m1, away, .35);
  let accent = seen(a, text, all, 3.05); const base = day ? text : b1;
  for (let i = 1; i < 12 && contrast(inkOn(accent, base), accent) < 4.5; i++) accent = mix(seen(a, text, all, 3.05), text, i * .03);
  const p = {
    day, menu1: m1, menu2: m2, bg1: b1, bg2: b2, panel, text, raise,
    field: day ? mix(panel, b2, .35) : mix(panel, b1, .72), line: mix(panel, text, day ? .15 : .17), line2: mix(panel, text, .42),
    soft: seen(mix(text, panel, .3), text, all, 4.6), faint: seen(mix(text, panel, .46), text, all, 4.5),
    accent, onaccent: inkOn(accent, base), knob: contrast("#ffffff", accent) >= 2 ? "#ffffff" : inkOn(accent, base), second: b, third: c, first: a, link: seen(a, text, all, 4.5),
    ok: seen(day ? "#1f9d57" : "#58d68a", text, all, 3.2), warn: seen(day ? "#b06a00" : "#ffcf70", text, all, 4.5), bad: seen(day ? "#d23a45" : "#ff7b7b", text, all, 4.5),
    ink: menuInk, inksoft: seen(soft9, menuInk, [m1, m2, sel], 4.5), menusel: sel, menuicon: [c, b, a].find(x => contrast(x, sel) >= 3) || menuInk,
    menuline: mix(m1, menuInk, .2), shade: day ? "rgba(40,30,60,.13)" : "rgba(0,0,0,.34)",
  };
  return paletteCache[key] = p;
}
// Lights are always shown in a dark room, by day too: the colors of the night with the walls turned down.
function applyColors(theme, day, to = document.documentElement) {
  const p = palette(theme, day), q = palette(theme, false), put = (k, v) => to.style.setProperty("--" + k, v);
  for (const k of ["menu1", "menu2", "bg1", "bg2", "panel", "text", "raise", "field", "line", "line2", "soft", "faint", "accent", "onaccent", "first", "second", "third", "link", "ok", "warn", "bad", "ink", "inksoft", "menusel", "menuicon", "menuline", "shade", "knob"]) put(k, p[k]);
  const room = mix(q.bg1, "#050507", .45);
  put("room", room); put("room2", mix(room, q.bg2, .5)); put("roomscreen", mix(room, "#000000", .4));
  for (const k of ["panel", "text", "raise", "field", "line", "line2", "soft", "faint", "accent", "onaccent", "warn", "ok"]) put("r-" + k, q[k]);
  to.style.colorScheme = day ? "light" : "dark"; to.dataset.day = day ? "1" : "";
  return p;
}

/* ---- little drawings, each around its middle, about as big as `s` */
const TAU = Math.PI * 2;
const poly = (g, n, r, r2, turn = -Math.PI / 2) => { g.beginPath(); for (let i = 0; i < n * 2; i++) { const a = turn + i * Math.PI / n, d = i % 2 ? r2 : r; g.lineTo(Math.cos(a) * d, Math.sin(a) * d); } g.closePath(); };
const leafLine = p => { for (let i = 0; i <= 120; i++) { const a = -Math.PI + i / 120 * TAU, b = Math.abs(a), r = (.27 + .33 * Math.abs(Math.cos(a * 2.5)) ** .55) * (1 - .32 * (b / Math.PI) ** 2) * (b > 2.75 ? .45 : 1); p.lineTo(Math.sin(a) * r, -.42 - Math.cos(a) * r); } p.closePath(); return p; }, LEAF = leafLine(new Path2D());
const DRAW = {
  dot(g, s) { g.beginPath(); g.arc(0, 0, s / 2, 0, TAU); g.fill(); },
  star5(g, s) { g.lineJoin = "round"; g.lineWidth = s * .16; poly(g, 5, s * .46, s * .22); g.fill(); g.stroke(); },
  star4(g, s) { g.beginPath(); const r = s / 2, k = r * .13; g.moveTo(0, -r); g.quadraticCurveTo(k, -k, r, 0); g.quadraticCurveTo(k, k, 0, r); g.quadraticCurveTo(-k, k, -r, 0); g.quadraticCurveTo(-k, -k, 0, -r); g.fill(); },
  ring(g, s) { g.lineWidth = Math.max(1, s * .055); g.beginPath(); g.arc(0, 0, s / 2, 0, TAU); g.stroke(); g.beginPath(); g.arc(0, 0, s * .33, 3.6, 4.6); g.stroke(); },
  confetti(g, s) { g.beginPath(); g.roundRect(-s * .5, -s * .2, s, s * .4, s * .12); g.fill(); },
  curl(g, s) { g.lineWidth = s * .16; g.lineCap = "round"; g.beginPath(); for (let i = 0; i <= 16; i++) g.lineTo(Math.sin(i * .8) * s * .22, (i / 16 - .5) * s * 1.5); g.stroke(); },
  balloon(g, s) { const a = g.globalAlpha; g.beginPath(); g.ellipse(0, 0, s * .4, s * .5, 0, 0, TAU); g.fill(); g.beginPath(); g.moveTo(-s * .07, s * .57); g.lineTo(0, s * .47); g.lineTo(s * .07, s * .57); g.fill();
    g.lineWidth = Math.max(1, s * .025); g.beginPath(); g.moveTo(0, s * .57); g.bezierCurveTo(s * .14, s * .8, -s * .14, s, 0, s * 1.3); g.stroke(); g.globalAlpha = a * .55; g.fillStyle = "#ffffff"; g.beginPath(); g.ellipse(-s * .15, -s * .2, s * .07, s * .13, .5, 0, TAU); g.fill(); },
  cloud(g, s) { for (const [x, y, r] of [[-.33, .06, .13], [-.17, -.03, .18], [.05, -.1, .23], [.25, 0, .17], [.38, .08, .1]]) { g.beginPath(); g.arc(x * s, y * s, r * s, 0, TAU); g.fill(); } g.beginPath(); g.roundRect(-s * .44, s * .02, s * .9, s * .17, s * .085); g.fill(); },
  butterfly(g, s, t) { const col = g.fillStyle, open = .3 + .7 * (Math.sin(t * 9) * .5 + .5), r = s * .5, a = g.globalAlpha;
    for (const m of [-1, 1]) { g.save(); g.scale(m * open, 1); g.fillStyle = col;
      g.beginPath(); g.ellipse(r * .55, -r * .36, r * .58, r * .35, -.65, 0, TAU); g.fill(); g.beginPath(); g.ellipse(r * .42, r * .36, r * .4, r * .27, .75, 0, TAU); g.fill();
      g.globalAlpha = a * .4; g.fillStyle = "#ffffff"; g.beginPath(); g.ellipse(r * .55, -r * .36, r * .34, r * .17, -.65, 0, TAU); g.fill(); g.beginPath(); g.ellipse(r * .42, r * .36, r * .2, r * .12, .75, 0, TAU); g.fill();
      g.globalAlpha = a * .5; g.strokeStyle = "#101018"; g.lineWidth = r * .07; g.beginPath(); g.ellipse(r * .55, -r * .36, r * .58, r * .35, -.65, 0, TAU); g.stroke(); g.beginPath(); g.ellipse(r * .42, r * .36, r * .4, r * .27, .75, 0, TAU); g.stroke(); g.globalAlpha = a; g.restore(); }
    g.fillStyle = "#15151d"; g.beginPath(); g.ellipse(0, 0, r * .07, r * .42, 0, 0, TAU); g.fill(); g.strokeStyle = "#15151d"; g.lineWidth = r * .04; g.beginPath(); g.moveTo(0, -r * .36); g.quadraticCurveTo(-r * .06, -r * .62, -r * .22, -r * .72); g.moveTo(0, -r * .36); g.quadraticCurveTo(r * .06, -r * .62, r * .22, -r * .72); g.stroke(); },
  flower(g, s) { const c = g.fillStyle; for (let i = 0; i < 5; i++) { const a = i / 5 * TAU; g.beginPath(); g.arc(Math.cos(a) * s * .25, Math.sin(a) * s * .25, s * .19, 0, TAU); g.fill(); } g.fillStyle = c === "#faf5ab" ? "#f3b5cf" : "#ffe57a"; g.beginPath(); g.arc(0, 0, s * .14, 0, TAU); g.fill(); },
  gem(g, s) { const a = g.globalAlpha, w = s * .5, h = s * .5; g.beginPath(); g.moveTo(0, h); g.lineTo(-w, -h * .3); g.lineTo(-w * .55, -h); g.lineTo(w * .55, -h); g.lineTo(w, -h * .3); g.closePath(); g.fill();
    g.fillStyle = "#ffffff"; g.globalAlpha = a * .4; g.beginPath(); g.moveTo(-w * .55, -h); g.lineTo(0, -h * .3); g.lineTo(-w, -h * .3); g.fill(); g.beginPath(); g.moveTo(0, h); g.lineTo(0, -h * .3); g.lineTo(w * .55, -h); g.lineTo(w, -h * .3); g.globalAlpha = a * .18; g.fill(); },
  apple(g, s) { const a = g.globalAlpha; g.beginPath(); g.moveTo(0, -s * .24); g.bezierCurveTo(s * .16, -s * .42, s * .5, -s * .34, s * .46, 0); g.bezierCurveTo(s * .42, s * .34, s * .2, s * .5, 0, s * .42); g.bezierCurveTo(-s * .2, s * .5, -s * .42, s * .34, -s * .46, 0); g.bezierCurveTo(-s * .5, -s * .34, -s * .16, -s * .42, 0, -s * .24); g.fill();
    g.fillStyle = "#6bb944"; g.beginPath(); g.ellipse(s * .15, -s * .44, s * .15, s * .07, -.5, 0, TAU); g.fill(); g.globalAlpha = a * .45; g.fillStyle = "#ffffff"; g.beginPath(); g.ellipse(-s * .24, -s * .08, s * .06, s * .13, .4, 0, TAU); g.fill(); },
  heart(g, s) { g.beginPath(); g.moveTo(0, s * .42); g.bezierCurveTo(-s * .72, -s * .08, -s * .36, -s * .56, 0, -s * .2); g.bezierCurveTo(s * .36, -s * .56, s * .72, -s * .08, 0, s * .42); g.fill(); },
  note(g, s) { g.beginPath(); g.ellipse(-s * .22, s * .34, s * .17, s * .12, -.4, 0, TAU); g.fill(); g.beginPath(); g.ellipse(s * .3, s * .24, s * .17, s * .12, -.4, 0, TAU); g.fill(); g.fillRect(-s * .1, -s * .38, s * .07, s * .72); g.fillRect(s * .42, -s * .48, s * .07, s * .72); g.beginPath(); g.moveTo(-s * .1, -s * .38); g.lineTo(s * .49, -s * .5); g.lineTo(s * .49, -s * .32); g.lineTo(-s * .1, -s * .2); g.fill(); },
  petal(g, s) { g.beginPath(); g.moveTo(0, -s * .5); g.bezierCurveTo(s * .42, -s * .28, s * .34, s * .3, 0, s * .5); g.bezierCurveTo(-s * .34, s * .3, -s * .42, -s * .28, 0, -s * .5); g.fill(); },
  moon(g, s) { g.beginPath(); g.arc(0, 0, s * .5, .65, 4.95); g.quadraticCurveTo(-s * .12, s * .02, s * .4, s * .3); g.fill(); },
  flake(g, s) { g.lineWidth = Math.max(1, s * .08); g.lineCap = "round"; g.beginPath(); for (let i = 0; i < 6; i++) { const a = i / 6 * TAU, x = Math.cos(a), y = Math.sin(a); g.moveTo(0, 0); g.lineTo(x * s * .5, y * s * .5); for (const m of [-.6, .6]) { g.moveTo(x * s * .3, y * s * .3); g.lineTo(x * s * .3 + Math.cos(a + m) * s * .16, y * s * .3 + Math.sin(a + m) * s * .16); } } g.stroke(); },
  leaf(g, s) { g.save(); g.scale(s, s); g.translate(0, .45); g.fill(LEAF); g.globalAlpha *= .5; g.strokeStyle = "#ffffff"; g.lineWidth = .035; g.lineCap = "round"; g.beginPath(); for (const v of [0, 1.25, -1.25]) { g.moveTo(0, -.3); g.lineTo(Math.sin(v) * .4, -.42 - Math.cos(v) * .42); } g.stroke(); g.restore(); },
  page(g, s) { const a = g.globalAlpha; g.beginPath(); g.roundRect(-s * .36, -s * .48, s * .72, s * .96, s * .06); g.fill(); g.globalAlpha = a * .5; g.fillStyle = "#1f1e1b"; for (let i = 0; i < 5; i++) g.fillRect(-s * .24, -s * .3 + i * s * .14, s * (i % 2 ? .36 : .48), s * .035); },
  code(g, s) { g.font = `600 ${s}px Consolas, monospace`; g.textAlign = "center"; g.textBaseline = "middle"; g.fillText(["{ }", "</>", "fn", "=>", "//", "[ ]"][Math.round(s * 10) % 6], 0, 0); },
  drop(g, s) { g.lineWidth = 1.5; g.lineCap = "round"; g.beginPath(); g.moveTo(s * .1, -s * .5); g.lineTo(-s * .1, s * .5); g.stroke(); },
  bar(g, s, t) { const h = s * (.35 + .65 * Math.abs(Math.sin(t * 2.2))); g.beginPath(); g.roundRect(-s * .11, -h, s * .22, h, s * .08); g.fill(); },
};

/* What drifts where: drawing, how many in a usual window, size from and to, how it moves, how visible */
const MOTIF = {
  none: [], sparkle: [["star4", 22, 9, 30, "shine", .75], ["dot", 60, 1.5, 3.5, "shine", .7], ["star4", 2, 14, 20, "shoot", .8]],
  magic: [["star5", 13, 13, 30, "float", .7], ["star4", 16, 8, 22, "shine", .8], ["dot", 46, 1.5, 3.5, "shine", .7]],
  party: [["balloon", 6, 34, 62, "rise", .6], ["confetti", 34, 7, 13, "fall", .7], ["curl", 8, 14, 24, "fall", .6]],
  clouds: [["cloud", 9, 70, 190, "drift", .3], ["star4", 6, 8, 14, "shine", .6]],
  meadow: [["butterfly", 5, 24, 40, "flutter", .85], ["flower", 14, 10, 22, "sway", .55], ["dot", 24, 2, 4, "shine", .5]],
  gems: [["gem", 15, 13, 32, "float", .5], ["star4", 18, 8, 24, "shine", .85]],
  apples: [["apple", 11, 17, 32, "fall", .55], ["leaf", 12, 14, 24, "fall", .5]],
  night: [["moon", 1, 74, 74, "moon", .5], ["dot", 95, 1.2, 3.2, "shine", .8], ["star4", 12, 8, 20, "shine", .8], ["star4", 1, 16, 18, "shoot", .8]],
  sun: [["cloud", 5, 90, 200, "drift", .22], ["star4", 16, 9, 24, "shine", .7], ["dot", 30, 2, 4, "float", .6]],
  hearts: [["heart", 20, 9, 26, "rise", .5], ["star4", 14, 8, 20, "shine", .7]],
  ribbons: [["star4", 20, 9, 24, "shine", .75], ["dot", 34, 1.5, 4, "float", .6]],
  embers: [["dot", 54, 2, 5.5, "rise", .75], ["star4", 9, 8, 16, "rise", .6]],
  beat: [["note", 11, 17, 34, "rise", .5], ["bar", 26, 20, 74, "beat", .4]],
  bubbles: [["ring", 20, 12, 54, "rise", .5], ["dot", 16, 3, 8, "rise", .4]],
  petals: [["petal", 26, 11, 22, "fall", .55]], snow: [["flake", 14, 11, 24, "fall", .45], ["dot", 44, 2, 5, "fall", .5]],
  leaves: [["leaf", 16, 18, 36, "fall", .5]], spark: [["star4", 18, 10, 30, "shine", .5], ["dot", 26, 2, 5, "rise", .5]],
  pages: [["page", 9, 20, 40, "float", .3], ["dot", 24, 1.5, 3.5, "float", .5]], code: [["code", 26, 11, 19, "rise", .4], ["dot", 20, 1.5, 3, "shine", .5]], rain: [["drop", 60, 10, 24, "rain", .45]], sand: [["dot", 50, 1.2, 3.4, "float", .6], ["star4", 5, 8, 14, "shine", .5]],
  spin: [["dot", 30, 1.5, 4, "float", .7]], wax: [["dot", 9, 26, 68, "rise", .26], ["dot", 16, 6, 18, "rise", .4]], shooting: [["dot", 80, 1.2, 3, "shine", .8], ["star4", 8, 12, 24, "shoot", .85]], ivy: [["butterfly", 4, 26, 46, "flutter", .95], ["dot", 26, 2, 5, "float", .5]],
};
const MOTIF_NAMES = [["none", "Nothing"], ["sparkle", "Sparkles"], ["magic", "Magic stars"], ["night", "Night sky"], ["party", "Balloons and confetti"], ["clouds", "Clouds"], ["meadow", "Butterflies and flowers"], ["ivy", "Ivy and butterflies"], ["gems", "Gems"], ["hearts", "Hearts"], ["petals", "Petals"], ["leaves", "Leaves"], ["bubbles", "Bubbles"], ["snow", "Snow"], ["rain", "Rain"], ["code", "Code"], ["pages", "Pages"], ["embers", "Embers"], ["beat", "Music"], ["spin", "Turning light"]];

/* One surface with drawings on it. `edge` is where the menu ends: left of it, the menu's colors count. */
class Deco {
  constructor(cv, opt = {}) { this.cv = cv; this.opt = opt; this.g = cv.getContext("2d"); this.list = []; }
  set(theme, day, edge = 0) {
    const p = palette(theme, day);
    this.motif = theme.motif; this.edge = edge; this.day = day; this.theme = theme;
    const tell = (list, on, least) => { const l = list.filter(c => on.every(o => contrast(c, o) >= least)); return l.length ? l : [list.reduce((a, b) => contrast(a, on[0]) > contrast(b, on[0]) ? a : b)]; };
    const own = theme.motif === "apples" ? ["#ec3f41"] : theme.motif === "clouds" ? ["#ffffff"] : null, set = [p.first, p.second, p.third, ...(theme.id === "rainbow" ? ["#ef7135", "#5fbb4e"] : theme.id === "pinkie" ? ["#faf5ab", "#7ed0f2"] : [])];
    this.menuColors = own || tell(set, [p.menu1, p.menu2], 1.6); this.pageColors = own || tell(set, [p.bg1], day ? 1.35 : 1.6); this.p = p;
    this.build();
  }
  build() {
    const g = this.cv, d = Math.min(window.devicePixelRatio || 1, 2), W = this.opt.w || g.clientWidth, H = this.opt.h || g.clientHeight;
    this.W = W; this.H = H; this.d = d; g.width = Math.max(1, W * d); g.height = Math.max(1, H * d);
    // Always the same places for the same theme, so nothing jumps when the window opens again.
    let seed = 7; for (const c of this.theme.id) seed = seed * 31 + c.charCodeAt(0) >>> 0;
    const r = () => (seed = seed * 1664525 + 1013904223 >>> 0) / 4294967296, area = Math.max(this.opt.least || .25, Math.min(1.8, W * H / 1.02e6)) * (this.opt.dense || 1), z = this.opt.size || 1;
    this.list = (MOTIF[this.motif] || []).flatMap(([k, n, lo, hi, how, a]) => Array.from({ length: n === 1 ? 1 : Math.max(1, Math.round(n * area)) }, (_, i) => ({ k, how, a, i, x: r(), y: r(), s: (lo + (hi - lo) * r() ** 1.6) * z, q: r(), v: .5 + r(), c: Math.floor(r() * 8) })));
    this.still = null; this.stamps = new Map();
    if (this.motif === "ivy") this.grow(r);
  }
  // The ivy itself stands still: drawn once, copied after that.
  grow(r) {
    const c = this.still = document.createElement("canvas"), { W, H, d } = this; c.width = W * d; c.height = H * d;
    const g = c.getContext("2d"), z = this.opt.size || 1, big = this.opt.big || 1; g.scale(d, d);
    const vine = (x, y, from, len, bend, size, quiet = 1) => {
      const pts = [], q = r() * 6; for (let i = 0; i < len / 6; i++) { const a = from + bend * i + Math.sin(i * .11 + q) * .42; pts.push([x, y, a]); x += Math.cos(a) * 6; y += Math.sin(a) * 6; }
      g.globalAlpha = quiet;
      g.strokeStyle = this.day ? "#7a6a33" : "#4a4a20"; g.lineWidth = 2.4 * z; g.lineCap = "round"; g.beginPath(); pts.forEach(p => g.lineTo(p[0], p[1])); g.stroke();
      const step = Math.max(2, Math.round(size * .36 / 6));
      for (let i = 1, k = 0; i < pts.length; i += step, k++) {
        const [px, py, pa] = pts[i], s = size * (.7 + .5 * r()) * (1 - .35 * i / pts.length), green = this.day ? mix("#3f9b45", "#8ccf6a", r()) : mix("#1c6b2f", "#58b24a", r());
        g.save(); g.translate(px, py); g.rotate(pa + Math.PI / 2 + (k % 2 ? 1 : -1) * (1 + .5 * r())); g.scale(s, s);
        g.shadowColor = "rgba(0,0,0,.35)"; g.shadowBlur = 5 * d; g.shadowOffsetY = 2 * d; g.fillStyle = green; g.fill(LEAF); g.shadowColor = "transparent";
        const f = g.createLinearGradient(-.5, 0, .5, 0); f.addColorStop(0, "rgba(0,0,0,.28)"); f.addColorStop(1, "rgba(255,255,255,.12)"); g.fillStyle = f; g.fill(LEAF);
        g.strokeStyle = mix(green, "#ffffff", .35); g.lineWidth = .026; g.lineCap = "round"; g.beginPath(); for (const v of [0, 1.25, -1.25, 2.3, -2.3]) { g.moveTo(0, -.42); g.lineTo(Math.sin(v) * .42, -.42 - Math.cos(v) * .42); } g.stroke(); g.restore();
      }
    };
    const s = 34 * z * big;
    if (this.opt.frame) { vine(W + 2, H + 8, -Math.PI / 2, H * 1.2, 0, s); vine(W + 4, -2, Math.PI, W * .56, 0, s * .86); vine(W * .5, H + 4, 0, W * .5, 0, s * .7); vine(-4, H + 8, -Math.PI / 2, H * 1.2, 0, s * .62, .8); return; }
    // In the window: along the outer edges, where nothing is written.
    vine(-2, H + 10, -Math.PI / 2, H * .62, 0, s * .6, .75); vine(this.edge + 260 * z, -4, 0, W, 0, s * .56); vine(W + 3, -6, Math.PI / 2, H * .8, 0, s * .72); vine(W + 8, H + 4, Math.PI, (W - this.edge) * .7, 0, s * .8); vine(this.edge + 3, H + 6, -Math.PI / 2, H * .3, 0, s * .62);
  }
  draw(t) {
    const { g, W, H, d } = this; g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, this.cv.width, this.cv.height); g.setTransform(d, 0, 0, d, 0, 0);
    if (this.theme.motif === "ribbons" || this.motif === "sun") this.waves(t);
    if (this.theme.id === "rainbow") this.stripes();
    if (this.motif === "spin") this.turning(t);
    if (this.still && this.still.width && this.still.height) { g.setTransform(1, 0, 0, 1, 0, 0); g.drawImage(this.still, 0, 0); g.setTransform(d, 0, 0, d, 0, 0); }
    for (const o of this.list) {
      let x = o.x * W, y = o.y * H, a = o.a, turn = 0, tt = t + o.q * 40; const m = o.s + 10, wrap = (v, n) => ((v % n) + n) % n;
      switch (o.how) {
        case "shine": a *= .3 + .7 * (Math.sin(tt * (.5 + o.v * .7)) * .5 + .5); break;
        case "float": x += Math.sin(tt * .16 * o.v) * 22; y += Math.cos(tt * .13 * o.v) * 18; turn = Math.sin(tt * .2 * o.v) * .5 + o.q * 6; a *= .65 + .35 * Math.sin(tt * .6); break;
        case "sway": turn = Math.sin(tt * .8) * .25 + o.q * 6; break;
        case "fall": y = wrap(y + t * 15 * o.v, H + m * 2) - m; x += Math.sin(tt * .5 * o.v) * 24; turn = tt * .5 * (o.i % 2 ? 1 : -1) * o.v; break;
        case "rain": y = wrap(y + t * 210 * o.v, H + m * 2) - m; x = wrap(x - t * 42 * o.v, W + m); break;
        case "rise": y = H + m * 1.4 - wrap((1 - o.y) * H + t * 13 * o.v, H + m * 2.8); x += Math.sin(tt * .45) * 14; turn = Math.sin(tt * .5) * .12; a *= Math.min(1, (y + m) / 140 + .15); break;
        case "drift": x = wrap(x + t * 5 * o.v, W + o.s * 2) - o.s; break;
        case "beat": x = (o.i + .5) / this.list.filter(p => p.how === "beat").length * W; y = H + 2; tt = t * .8 + Math.sin(o.i * 1.7) * 3; break;
        case "moon": { const z = this.opt.size || 1; x = this.edge ? W - 96 * z : W * .66; y = Math.min(96 * z, H * .42); } turn = -.3; break;
        case "shoot": { const k = (tt * .11) % 1; if (k > .09) continue; const u = k / .09; x = o.x * W * .7 + u * 330 + W * .15; y = o.y * H * .4 + u * 130; a *= Math.sin(u * Math.PI); const c = this.pick(o, x); g.globalAlpha = a * .8; const f = g.createLinearGradient(x, y, x - 90, y - 35); f.addColorStop(0, c); f.addColorStop(1, c + "00"); g.strokeStyle = f; g.lineWidth = 2; g.beginPath(); g.moveTo(x, y); g.lineTo(x - 90, y - 35); g.stroke(); break; }
        case "flutter": { const w = tt * .13 * o.v; { const from = this.edge || (this.opt.frame ? W * .5 : 0); x = from + (W - from) * (.5 + .46 * Math.sin(w * 1.3 + o.q * 6)); } y = H * (.5 + .42 * Math.sin(w * 1.9 + o.q * 9)) + Math.sin(tt * 2.2) * 9; turn = .5 * Math.cos(w * 1.3 + o.q * 6); break; }
      }
      const c = o.k === "butterfly" ? [this.p.second, this.p.third][o.i % 2] : o.k === "moon" ? this.day ? this.p.second : "#e8ecff" : o.k === "leaf" ? ["#6bb944", "#8f9f3a", "#3f8f4a", "#c98a35"][this.motif === "apples" ? 0 : o.c % 4] : this.pick(o, x);
      // Under writing they keep quiet: in the menu, and on the left of the big picture.
      if (x < this.edge || this.opt.frame && x < W * .5) a *= o.k === "butterfly" ? .8 : .5;
      g.globalAlpha = Math.max(0, Math.min(1, a * (this.opt.alpha || 1)));
      g.save(); g.translate(x, y); if (turn) g.rotate(turn);
      if (o.k === "dot" || o.k === "butterfly" || o.k === "bar") { g.fillStyle = g.strokeStyle = c; DRAW[o.k](g, o.s, tt); }
      else { const p = this.stamp(o, c); if (p.width && p.height) g.drawImage(p, -p.half, -p.half, p.half * 2, p.half * 2); }
      g.restore();
    }
    g.globalAlpha = 1;
  }
  // Each drawing is painted once and stamped after that: quicker, and see-through as a whole.
  stamp(o, c) {
    const key = o.k + o.s + c; let p = this.stamps.get(key); if (p) return p;
    p = document.createElement("canvas"); p.half = o.s * (o.k === "balloon" ? 1.4 : o.k === "curl" ? 1 : .75) + 2; p.width = p.height = Math.ceil(p.half * 2 * this.d);
    const g = p.getContext("2d"); g.scale(this.d, this.d); g.translate(p.half, p.half); g.fillStyle = g.strokeStyle = c; DRAW[o.k](g, o.s, 0); this.stamps.set(key, p); return p;
  }
  pick(o, x) { const l = x < this.edge ? this.menuColors : this.pageColors; return l[o.c % l.length]; }
  waves(t) { const { g, W, H } = this, list = this.motif === "sun" ? ["#8cdee4", "#80a4ee", "#e599f2", "#50cda5"] : [this.p.second, this.p.third, this.p.first]; g.save(); g.beginPath(); g.rect(this.edge, 0, W, H); g.clip();
    list.forEach((c, k) => { g.globalAlpha = (this.day ? .28 : .16) * (this.opt.alpha || 1); g.strokeStyle = c; g.lineWidth = H * .045 + 10; g.lineCap = "round"; g.beginPath(); for (let x = -40; x <= W + 40; x += 24) g.lineTo(x, H * (.62 + k * .09) + Math.sin(x / 210 + t * .12 + k * .7) * H * .1 + Math.sin(x / 90 - t * .09) * 9); g.stroke(); }); g.restore(); g.globalAlpha = 1; }
  stripes() { const { g, W, H } = this, list = ["#ec4141", "#ef7135", "#fdf28a", "#5fbb4e", "#1b98d1", "#632e86"], w = Math.min(15, H * .03 + 3); g.globalAlpha = (this.day ? .5 : .42) * (this.opt.alpha || 1); g.lineWidth = w + .5; g.save(); g.beginPath(); g.rect(this.edge, 0, W, H); g.clip();
    list.forEach((c, i) => { g.strokeStyle = c; g.beginPath(); g.arc(W * .72, H * 1.25, Math.max(0, H * .95 - i * w), Math.PI, TAU); g.stroke(); }); g.restore(); g.globalAlpha = 1; }
  turning(t) { const { g, W, H, p } = this, z = this.opt.size || 1;
    for (const [x, y, r, v] of this.edge ? [[this.edge * .5, H - 60, 118, 1], [W - 120, H * .24, 170, -.7], [W * .55, H * .94, 230, .5]] : [[W * .66, H * .52, H * .37, 1], [W * .93, H * 1.1, H * .62, -.6]]) {
      g.save(); g.translate(x, y); g.lineWidth = Math.max(3, r * .09 * z); g.lineCap = "round"; g.globalAlpha = .09; g.strokeStyle = p.first; g.beginPath(); g.arc(0, 0, r, 0, TAU); g.stroke(); g.rotate(t * .55 * v);
      for (let i = 0; i < 22; i++) { g.globalAlpha = .5 * (1 - i / 22) ** 2; g.strokeStyle = i < 3 ? p.second : i < 12 ? p.first : p.third; g.beginPath(); const s = -Math.sign(v) * i * .13; g.arc(0, 0, r, Math.min(s, s - Math.sign(v) * .14), Math.max(s, s - Math.sign(v) * .14)); g.stroke(); }
      g.globalAlpha = .9; g.fillStyle = "#ffffff"; g.beginPath(); g.arc(r, 0, r * .05 * z + 1.5, 0, TAU); g.fill(); g.restore(); } }
}

/* A small window in the colors of a theme, one half by day and one by night */
function themePicture(cv, theme) {
  const d = Math.min(window.devicePixelRatio || 1, 2), W = cv.clientWidth || 260, H = cv.clientHeight || 118; cv.width = W * d; cv.height = H * d;
  const g = cv.getContext("2d"), w = W / 2;
  [true, false].forEach((day, k) => {
    const p = palette(theme, day), x0 = k * w, menu = w * .27, layer = document.createElement("canvas"), deco = new Deco(layer, { w, h: H, dense: 1.1, least: .22, size: .5, alpha: 1 });
    g.setTransform(d, 0, 0, d, 0, 0); g.save(); g.beginPath(); g.rect(x0, 0, w, H); g.clip(); g.translate(x0, 0);
    let f = g.createLinearGradient(0, 0, w, H); f.addColorStop(0, p.bg1); f.addColorStop(1, p.bg2); g.fillStyle = f; g.fillRect(0, 0, w, H);
    f = g.createLinearGradient(0, 0, 0, H); f.addColorStop(0, p.menu1); f.addColorStop(1, p.menu2); g.fillStyle = f; g.fillRect(0, 0, menu, H);
    const pw0 = w - menu, art = document.createElement("canvas"); art.width = pw0 * d; art.height = H * d; const ag = art.getContext("2d"); ag.scale(d, d); paintScene(ag, pw0, H * .78, theme, day);
    g.drawImage(art, menu, 0, pw0, H); deco.set(theme, day, menu); deco.draw(12); g.drawImage(layer, 0, 0, w, H);
    const box = (x, y, a, b, r, c) => { g.fillStyle = c; g.beginPath(); g.roundRect(x, y, a, b, r); g.fill(); };
    box(5, 9, menu - 10, 9, 3, p.menusel); for (let i = 1; i < 5; i++) { g.globalAlpha = .75; box(9, 12 + i * 13, (menu - 18) * (.9 - (i % 3) * .16), 3, 1.5, p.ink); g.globalAlpha = 1; } box(9, 12, (menu - 18) * .8, 3, 1.5, p.menuicon);
    const x = menu + 9, pw = w - menu - 18; if (H > 110) g.translate(0, H - 90); box(x, 22, pw, 62, 6, p.panel);
    box(x + 8, 31, pw * .46, 5, 2.5, p.text); box(x + 8, 41, pw * .66, 3, 1.5, p.soft); box(x + 8, 52, pw - 16, 3, 1.5, p.line); box(x + 8, 52, (pw - 16) * .62, 3, 1.5, p.accent);
    g.fillStyle = p.accent; g.beginPath(); g.arc(x + 8 + (pw - 16) * .62, 53.5, 4, 0, TAU); g.fill();
    if (H > 90) { box(x + 8, 64, 30, 11, 4, p.accent); [p.first, p.second, p.third].forEach((c, i) => { g.fillStyle = c; g.beginPath(); g.arc(x + 50 + i * 12, 69.5, 4, 0, TAU); g.fill(); }); }
    g.restore();
  });
}
