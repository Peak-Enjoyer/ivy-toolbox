// The water of IVY Toolbox (ui/glass.js there), for the part of its window that lies behind Claude.
// The picture under it is the landscape; three stripes at its very foot hold the colors of the lights.
import { abs, buffer, clamp, cos, dot, dt, exp, first, floor, fract, length, max, min, mix, normalize, picture, pointers, pow, range, scene, shader, sin, step, time, values, vec2, vec3, vec4, type Buffer } from 'claude-code/shader'

// Where Claude lies in the window (from the top left, in parts of it), the shape of the window, how lively the water is, day or night.
const v = values({ x: [0, 1], y: [0, 1], w: [0, 1], h: [0, 1], ratio: [0.2, 8], flow: [0, 2], day: [0, 1] })

const STRIPE = 0.012

// How waves go on: each place follows its neighbours and remembers where it was. The pointer draws a wake, a click is a drop.
const waves: Buffer = buffer({ scale: 0.19, float: 16 }, p => {
  const c = waves.at(p.cell)
  const around = waves.at(vec2(p.cell + vec2(1, 0))).r + waves.at(vec2(p.cell - vec2(1, 0))).r + waves.at(vec2(p.cell + vec2(0, 1))).r + waves.at(vec2(p.cell - vec2(0, 1))).r
  const span = vec2(v.w * v.ratio, v.h)
  let high = (around * 0.5 - c.g) * 0.986
  for (const f of pointers) {
    const d = vec2((p.uv - f.where.xy) * span)
    const far = length(vec2((f.where.xy - f.where.zw) * span))
    high -= min(0.42, far * 14) * v.flow * exp(-dot(d, d) / 0.000256)
    if (f.down > 0.5 && f.age <= 0) {
      high -= 1.15 * v.flow * exp(-dot(d, d) / 0.001156)
    }
  }
  // Now and then a drop falls by itself, so the water never lies quite still.
  const turn = floor(time / 3.1)
  const e = vec2((p.uv - vec2(fract(sin(turn * 12.9898) * 43758.5453), fract(sin(turn * 78.233) * 24634.6345))) * span)
  high -= step(time - turn * 3.1, dt) * 0.5 * v.flow * exp(-dot(e, e) / 0.0016)
  return first ? vec4(0, 0, 0, 1) : vec4(clamp(high, -2, 2), c.r, 0, 1)
})

const light = (at: vec2, where: vec2, wide: number) => {
  const d = vec2(at - where)
  return exp(-dot(d, d) / (wide * wide))
}

export default shader({
  fps: 60,
  passes: [
    waves,
    picture(p => {
      const e = vec2(1 / waves.size)
      const slope = vec2(
        waves.sample(vec2(p.uv + vec2(e.x, 0))).r - waves.sample(vec2(p.uv - vec2(e.x, 0))).r,
        waves.sample(vec2(p.uv - vec2(0, e.y))).r - waves.sample(vec2(p.uv + vec2(0, e.y))).r,
      )
      // This place in the whole window, from its top left.
      const q = vec2(v.x + p.uv.x * v.w, v.y + (1 - p.uv.y) * v.h)
      const at = vec2(q.x * v.ratio, q.y)
      const t = 30 + time * (0.35 + 0.65 * v.flow)
      const swell = vec2(sin(at.y * 7 + t * 0.55 + sin(at.x * 3 + t * 0.3)), cos(at.x * 6 - t * 0.45 + sin(at.y * 4 - t * 0.25)))
      const bend = vec2(slope * 0.07 + swell * 0.0034 * v.flow)
      const seen = vec2(clamp(p.uv.x + bend.x / v.w, 0.001, 0.999), clamp(p.uv.y - bend.y / v.h, STRIPE + 0.003, 0.999))
      let col = scene.sample(seen).rgb
      const c1 = scene.sample(vec2(1 / 6, STRIPE * 0.5)).rgb
      const c2 = scene.sample(vec2(0.5, STRIPE * 0.5)).rgb
      const c3 = scene.sample(vec2(5 / 6, STRIPE * 0.5)).rgb
      // Lights of the theme drifting in it.
      const m = vec2(at + bend * 2.5)
      const s = t * 0.11
      const k = mix(0.26, 0.3, v.day)
      col = mix(col, c1, light(m, vec2(v.ratio * (0.5 + 0.42 * sin(s * 1.1)), 0.34 + 0.3 * cos(s * 0.9)), 0.46) * k)
      col = mix(col, c2, light(m, vec2(v.ratio * (0.5 + 0.46 * cos(s * 0.8 + 2)), 0.62 + 0.3 * sin(s * 1.2 + 1)), 0.52) * k)
      col = mix(col, c3, light(m, vec2(v.ratio * (0.5 + 0.4 * sin(s * 0.6 + 4)), 0.5 + 0.4 * sin(s * 0.7 + 3)), 0.4) * k * 0.7)
      // Light dancing on the ground, as in a pool.
      const i = vec2((at + bend * 2) * 7 - 250)
      let g = vec2(i)
      let sum = 1
      for (const n of range(4)) {
        const u = t * 0.4 * (1 - 3.5 / (n + 1))
        g = vec2(i + vec2(cos(u - g.x) + sin(u + g.y), sin(u - g.y) + cos(u + g.x)))
        sum += 1 / length(vec2(i.x / (sin(g.x + u) / 0.005), i.y / (cos(g.y + u) / 0.005)))
      }
      const pool = clamp(pow(abs(1.17 - pow(sum / 4, 1.4)), 8), 0, 1)
      col = vec3(col + pool * v.flow * mix(0.085, 0.13, v.day) * mix(vec3(1), c1, 0.45))
      // The sun on the crests.
      const up = normalize(vec3(-slope.x * 3.2 - swell.x * 0.05 * v.flow, -slope.y * 3.2 - swell.y * 0.05 * v.flow, 1))
      const shine = pow(max(dot(up, normalize(vec3(-0.45, -0.62, 0.64))), 0), 26)
      const side = dot(up.xy, vec2(-0.6, -0.8))
      col = vec3(col + shine * 0.7 + side * mix(0.17, 0.22, v.day))
      return vec4(clamp(col, vec3(0), vec3(1)), 1)
    }),
  ],
})
