// Claude wears the theme and the liquid glass of IVY Toolbox, only while it lies in the window of that program.
// IVY Toolbox writes two files: a small one that says whether Claude lies in its window right now, and a big one with the
// landscape, the colors and the glass. This only reads them. It reads nothing of the conversation and sends nothing.
import type { EngineInterface, Register, ThemeSetArgs } from 'claude-code'

import { makeColors } from './make-colors.js'

type Hex = `#${string}`
type Mode = { 'surface-0': Hex; 'surface-1': Hex; 'surface-2': Hex; 'surface-3': Hex; 'text-primary': Hex; 'text-secondary': Hex; 'text-muted': Hex }
type Look = {
  label: string
  day: boolean
  anchors: Mode
  roles: { accent: Hex; danger: Hex; success: Hex; warning: Hex; pro: Hex }
  bubble: { back: Hex; text: Hex; line: Hex }
  // Only with liquid glass switched on
  glass?: { tint: Hex; opacity: number; blur: number }
  water?: { x: number; y: number; w: number; h: number; ratio: number; flow: number; day: number }
  svg?: string
}

const NAME = 'ivy-look'
const SCENE = 'ivy-water'
// IVY Toolbox says every ten seconds that it is still there. Silent for longer, it was closed or has crashed.
const SILENT = 35_000

export const themeOf = (look: Look): ThemeSetArgs => {
  const mode = look.day ? 'light' : 'dark'
  const { theme } = makeColors({ label: look.label, only: mode, roles: look.roles, [mode]: { gray: { anchors: look.anchors } } })
  return {
    colors: theme,
    overrideColorScheme: mode,
    ...(look.glass !== undefined && look.svg !== undefined ? { backdrop: { scene: SCENE, glass: look.glass } } : {}),
  }
}

let folder = ''
let worn = ''
// A look that could not be put on is not tried again and again.
let refused = ''
let look: Look | undefined
let busy = false

const check = async ($: EngineInterface) => {
  if (busy || folder === '') {
    return
  }
  busy = true
  try {
    let now = { inside: false, rev: '', beat: 0 }
    try {
      now = JSON.parse(await $.fs.read(`${folder}/now.json`))
    } catch {
      // No such file, or just being written: as if Claude were not there.
    }
    const there = now.inside && (await $.clock.now()) - now.beat < SILENT
    if (!there) {
      if (worn !== '') {
        worn = ''
        refused = ''
        look = undefined
        await $.theme.clear()
      }
      return
    }
    if (worn === now.rev || refused === now.rev) {
      return
    }
    refused = now.rev
    const next: Look = JSON.parse(await $.fs.read(`${folder}/look.json`))
    const plain = themeOf(next)
    // The water asks for the new landscape as soon as the theme stands.
    look = next
    const { bubble } = next
    try {
      await $.theme.set({
        ...plain,
        style: { UserMessage: { backgroundColor: bubble.back, color: bubble.text, radius: 18, borderColor: bubble.line, borderWidth: 1 } },
      })
    } catch {
      await $.theme.set(plain)
    }
    worn = now.rev
    refused = ''
    $.ui.invalidate('ui.render')
  } catch (error) {
    $.ui.log(`${NAME}: ${String(error)}`)
  } finally {
    busy = false
  }
}

export const register: Register = on => {
  on('session.start', async ($, e, next) => {
    try {
      folder = JSON.parse(await $.fs.read(`${$.plugin.root}/where.json`)).folder
    } catch {
      return next(e)
    }
    await check($)
    $.clock.every(300, () => check($))
    return next(e)
  })

  on('ui.render', { component: 'Backdrop' }, ($, e, next) => {
    if ((e.surface !== 'desktop' && e.surface !== 'mobile') || e.props.scene !== SCENE || look?.svg === undefined || look.water === undefined) {
      return next(e)
    }
    const { Shader, Svg } = $.ui.resolve(e)
    return (
      <Shader module="./water.ts" values={look.water}>
        <Svg source={look.svg} alt="The landscape of the theme, under moving water" />
      </Shader>
    )
  })
}
