// `claude plugin test <this folder's parent>`
import { expect, test } from 'claude-code/testing'

const LOOK = {
  label: 'Trixie', day: false,
  anchors: { 'surface-0': '#1e163f', 'surface-1': '#261d4e', 'surface-2': '#2d235a', 'surface-3': '#312761', 'text-primary': '#d8eefb', 'text-secondary': '#bbcde2', 'text-muted': '#a2b1cd' },
  roles: { accent: '#6cb2ea', danger: '#fe8080', success: '#58d68a', warning: '#ffcf70', pro: '#a18bdd' },
  bubble: { back: '#3d457f', text: '#d8eefb', line: '#506ea8' },
  glass: { tint: '#080611', opacity: 0.53, blur: 6 },
  water: { x: 0.15, y: 0.06, w: 0.55, h: 0.74, ratio: 1.7, flow: 0.13, day: 0 },
  svg: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" preserveAspectRatio="none"><rect width="10" height="10" fill="#1e163f"/></svg>',
}
const BACKDROP = { plugin: 'ivy-look', component: 'Backdrop', requestId: 'backdrop', props: { scene: 'ivy-water', plugin: 'ivy-look', glass: { blur: 6, tint: '#080611', opacity: 0.53 } } } as const

test('Claude dresses when it is inside, and undresses when it leaves or IVY Toolbox falls silent', async ($, on) => {
  let now = { inside: true, rev: '1', beat: 1_000_000 }
  let clock = 1_000_000
  const told: string[] = []
  let worn: unknown
  let tick = () => {}
  on('fs.read', (_, e) => {
    const name = e.path.split(/[\\/]/).pop()
    return { value: JSON.stringify(name === 'where.json' ? { folder: 'C:/look' } : name === 'now.json' ? now : LOOK) }
  })
  on('clock.now', () => ({ value: clock }))
  on('theme.set', (_, e) => {
    told.push('set')
    worn = e
    return { value: { isDrawn: true, requestId: 'backdrop' } }
  })
  on('theme.clear', () => {
    told.push('clear')
    return { value: { isDrawn: false, reason: 'cleared' } }
  })
  on('session.start', (_, e) => ({ cwd: e.cwd }))
  void tick

  await $.session.start({ cwd: '/', surface: 'desktop', isInteractive: true })
  expect(told).toEqual(['set'])
  expect(JSON.stringify(worn)).toContain('"overrideColorScheme":"dark"')
  expect(JSON.stringify(worn)).toContain('"tint":"#080611"')

  const ui = await $.ui.mount({ ...BACKDROP, surface: 'desktop' })
  expect(await ui.find({ type: 'Shader' })).toBeDefined()
  expect(await ui.find({ type: 'Svg' })).toBeDefined()
  await ui.unmount()

  // Started again after it was pulled out: nothing is set.
  now = { inside: false, rev: '1', beat: 1_000_000 }
  await $.session.start({ cwd: '/', surface: 'desktop', isInteractive: true })
  expect(told).toEqual(['set', 'clear'])

  // IVY Toolbox crashed while Claude was inside: its last word is old.
  now = { inside: true, rev: '2', beat: 1_000_000 }
  clock = 1_060_000
  await $.session.start({ cwd: '/', surface: 'desktop', isInteractive: true })
  expect(told).toEqual(['set', 'clear'])
})
