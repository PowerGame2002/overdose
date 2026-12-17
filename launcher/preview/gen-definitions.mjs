// Generate preview/fixtures/definitions.json from the Rust source of truth:
// crates/larp-game/src/settings.rs `SETTINGS`, mapped the way
// launcher/src-tauri/src/settings.rs `definitions()` maps it.
// Usage: node launcher/preview/gen-definitions.mjs
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const rustPath = join(here, '../../crates/larp-game/src/settings.rs')
const outPath = join(here, 'fixtures/definitions.json')

// Strip line comments (outside strings) so they don't confuse the splitter.
function stripComments(src) {
  let out = ''
  let inStr = false
  for (let i = 0; i < src.length; i++) {
    const ch = src[i]
    if (inStr) {
      out += ch
      if (ch === '\\') { out += src[++i]; continue }
      if (ch === '"') inStr = false
      continue
    }
    if (ch === '"') { inStr = true; out += ch; continue }
    if (ch === '/' && src[i + 1] === '/') {
      while (i < src.length && src[i] !== '\n') i++
      out += '\n'
      continue
    }
    out += ch
  }
  return out
}

const src = stripComments(readFileSync(rustPath, 'utf8'))

/** Split `body` at top-level commas (respecting brackets and strings). */
function splitTop(body) {
  const parts = []
  let depth = 0, inStr = false, cur = ''
  for (let i = 0; i < body.length; i++) {
    const ch = body[i]
    if (inStr) {
      cur += ch
      if (ch === '\\') { cur += body[++i]; continue }
      if (ch === '"') inStr = false
      continue
    }
    if (ch === '"') { inStr = true; cur += ch; continue }
    if ('([{'.includes(ch)) depth++
    if (')]}'.includes(ch)) depth--
    if (ch === ',' && depth === 0) { if (cur.trim()) parts.push(cur.trim()); cur = ''; continue }
    cur += ch
  }
  if (cur.trim()) parts.push(cur.trim())
  return parts
}

/** Return the text between the bracket at `open` and its match. */
function balanced(text, open) {
  const pairs = { '[': ']', '(': ')', '{': '}' }
  const close = pairs[text[open]]
  let depth = 0, inStr = false
  for (let i = open; i < text.length; i++) {
    const ch = text[i]
    if (inStr) { if (ch === '\\') i++; else if (ch === '"') inStr = false; continue }
    if (ch === '"') { inStr = true; continue }
    if (ch === text[open]) depth++
    else if (ch === close && --depth === 0) return text.slice(open + 1, i)
  }
  throw new Error('unbalanced')
}

const unquote = s => JSON.parse(s.trim())

function parseChoices(expr) {
  expr = expr.trim()
  const named = expr.match(/^[A-Z_]+$/)
  if (named) {
    const at = src.indexOf(`const ${expr}: &[Choice] =`)
    if (at < 0) throw new Error(`unknown choices const ${expr}`)
    const rest = src.slice(at)
    const eq = rest.indexOf('=') + 1
    return parseChoices(rest.slice(eq, rest.indexOf(';\n')))
  }
  if (expr.startsWith('numbers!')) {
    return balanced(expr, expr.indexOf('[')).split(',').map(s => s.trim()).filter(Boolean)
  }
  if (expr.startsWith('&[')) {
    return [...expr.matchAll(/c\(\s*("(?:[^"\\]|\\.)*")/g)].map(m => unquote(m[1]))
  }
  throw new Error(`cannot parse choices: ${expr.slice(0, 60)}`)
}

// Target::layer_default(), copied from crates/larp-game/src/settings.rs.
const LAYER_DEFAULTS = {
  Upscaler: 'DLSS where the card has it, else FSR',
  UpscalerScale: null,
  Sharpening: '0.2',
  RayReconstruction: 'off',
  NeuralRendering: 'off',
  NeuralRenderingScale: '100%',
  Sharpener: 'rcas',
  Reflex: 'on',
  FrameWarp: 'off',
  FrameWarpReach: '1.9',
  FrameGeneration: 'off',
  FrameGenerator: 'DLSS where the card has it, else FSR',
  TextureDetail: 'full',
  FirstPerson: 'off',
  FirstPersonFov: 'game',
  ScreenEffect: 'on',
  DisplayMode: 'borderless',
  Hdr: 'off',
  HdrPaperWhite: '150',
  RainFix: 'launcher',
  PerfAlerts: 'auto',
  DrawScale: '100%',
  CrowdDensity: '100%',
  TrafficDensity: '100%',
  PanelScale: '100%',
}

function targetInfo(expr) {
  expr = expr.trim()
  if (expr.startsWith('field(') || expr.startsWith('Target::Field')) return { defaultDetail: null, launchOnly: false }
  const name = expr.replace(/^Target::/, '').match(/^[A-Za-z]+/)[0]
  if (name === 'OutputSize') return { defaultDetail: null, launchOnly: true }
  if (!(name in LAYER_DEFAULTS)) throw new Error(`unknown target ${name}`)
  return { defaultDetail: LAYER_DEFAULTS[name], launchOnly: false }
}

const start = src.indexOf('pub const SETTINGS: &[Setting] = &[')
const body = balanced(src, src.indexOf('[', src.indexOf('= &[', start) + 2))
const defs = []
for (const item of splitTop(body)) {
  if (item.startsWith('Setting')) {
    const fields = {}
    for (const part of splitTop(balanced(item, item.indexOf('{')))) {
      const colon = part.indexOf(':')
      fields[part.slice(0, colon).trim()] = part.slice(colon + 1).trim()
    }
    const target = targetInfo(fields.target)
    defs.push({
      key: unquote(fields.key),
      label: unquote(fields.label),
      description: unquote(fields.about),
      choices: parseChoices(fields.choices),
      defaultDetail: target.defaultDetail,
      advanced: fields.page.trim() === 'Page::Untested',
      launchOnly: target.launchOnly,
    })
  } else if (item.startsWith('untested(')) {
    const args = splitTop(balanced(item, item.indexOf('(')))
    defs.push({
      key: unquote(args[0]),
      label: unquote(args[1]),
      description: unquote(args[2]),
      choices: parseChoices(args[5]),
      defaultDetail: null,
      advanced: true,
      launchOnly: false,
    })
  } else {
    throw new Error(`unexpected SETTINGS item: ${item.slice(0, 60)}`)
  }
}

mkdirSync(dirname(outPath), { recursive: true })
writeFileSync(outPath, JSON.stringify(defs, null, 2) + '\n')
console.log(`wrote ${defs.length} definitions to ${outPath}`)
