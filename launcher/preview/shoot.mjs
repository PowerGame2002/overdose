#!/usr/bin/env node
// Screenshot every main launcher tab in headless Chromium, against the
// mocked preview build (preview/vite.preview.config.ts).
//
//   node launcher/preview/shoot.mjs [--lang hu] [--only play,settings-graphics] [--scale 2]
//                                   [--theme paper] [--update] [--keep-server]
//
// Writes launcher/preview/out/<name>.png (with --lang xx: out/<lang>/<name>.png).
// No npm dependencies: drives Chrome over the DevTools Protocol with Node's
// global WebSocket and fetch (Node 22+).
import { spawn } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const launcherDir = join(here, '..')

const args = process.argv.slice(2)
const flag = name => args.includes(`--${name}`)
const option = (name, fallback) => {
  const i = args.indexOf(`--${name}`)
  return i >= 0 && args[i + 1] ? args[i + 1] : fallback
}

const lang = option('lang', 'en')
const only = option('only', null)?.split(',')
const scale = Number(option('scale', '1'))
const PORT = 1430
const DEBUG_PORT = Number(option('debug-port', '9339'))
const CHROME = option('chrome', process.env.CHROME_PATH ||
  '/Users/erik/Library/Caches/ms-playwright/chromium_headless_shell-1252/chrome-headless-shell-mac-x64/chrome-headless-shell')
// src-tauri/tauri.conf.json: the launcher window is 1040x700.
const WIDTH = Number(option('width', '1040'))
const HEIGHT = Number(option('height', '700'))
const theme = option('theme', null)
const variant = [lang !== 'en' && lang, theme].filter(Boolean).join('-')
const outDir = variant ? join(here, 'out', variant) : join(here, 'out')

// [name, main tab, settings section]
const SHOTS = [
  ['play', 'Play'],
  ['settings-graphics', 'Settings', 'graphics'],
  ['settings-upscaling', 'Settings', 'upscaling'],
  ['settings-quality', 'Settings', 'quality'],
  ['settings-effects', 'Settings', 'effects'],
  ['settings-keybinds', 'Settings', 'keybinds'],
  ['settings-controller', 'Settings', 'controller'],
  ['settings-game', 'Settings', 'game'],
  ['settings-folders', 'Settings', 'folders'],
  ['settings-advanced', 'Settings', 'advanced'],
  ['settings-experimental', 'Settings', 'experimental'],
  ['saves', 'Saves'],
  ['mods', 'Mods'],
  ['performance', 'Performance'],
  ['system', 'System'],
  ['logs', 'Logs'],
]

const sleep = ms => new Promise(resolve => setTimeout(resolve, ms))

async function waitFor(check, what, timeout = 20000) {
  const end = Date.now() + timeout
  while (Date.now() < end) {
    try { if (await check()) return } catch { /* not yet */ }
    await sleep(150)
  }
  throw new Error(`timed out waiting for ${what}`)
}

const children = []
function cleanup() {
  for (const child of children) if (child.exitCode === null) child.kill('SIGTERM')
}
process.on('exit', cleanup)
process.on('SIGINT', () => { cleanup(); process.exit(130) })

async function startVite() {
  const url = `http://127.0.0.1:${PORT}/`
  try {
    await fetch(url)
    console.log(`[shoot] reusing server already on ${url}`)
    return url
  } catch { /* start one */ }
  const vite = spawn(join(launcherDir, 'node_modules/.bin/vite'),
    ['--config', join(here, 'vite.preview.config.ts')],
    { cwd: launcherDir, stdio: ['ignore', 'pipe', 'pipe'] })
  if (!flag('keep-server')) children.push(vite)
  let log = ''
  vite.stdout.on('data', d => { log += d })
  vite.stderr.on('data', d => { log += d })
  vite.on('exit', code => { if (code) console.error(`[shoot] vite exited ${code}\n${log}`) })
  await waitFor(async () => (await fetch(url)).ok, 'vite dev server').catch(error => {
    console.error(log)
    throw error
  })
  return url
}

class Cdp {
  constructor(ws) {
    this.ws = ws
    this.id = 0
    this.pending = new Map()
    this.listeners = []
    ws.addEventListener('message', ({ data }) => {
      const msg = JSON.parse(data)
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id)
        this.pending.delete(msg.id)
        msg.error ? reject(new Error(`${msg.error.message} ${msg.error.data ?? ''}`)) : resolve(msg.result)
      } else if (msg.method) {
        for (const fn of this.listeners) fn(msg)
      }
    })
  }
  static async connect(url) {
    const ws = new WebSocket(url)
    await new Promise((resolve, reject) => {
      ws.addEventListener('open', resolve, { once: true })
      ws.addEventListener('error', reject, { once: true })
    })
    return new Cdp(ws)
  }
  send(method, params = {}) {
    const id = ++this.id
    this.ws.send(JSON.stringify({ id, method, params }))
    return new Promise((resolve, reject) => this.pending.set(id, { resolve, reject }))
  }
  on(fn) { this.listeners.push(fn) }
  async eval(expression) {
    const { result, exceptionDetails } = await this.send('Runtime.evaluate', {
      expression, awaitPromise: true, returnByValue: true,
    })
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text)
    return result.value
  }
}

async function startChrome() {
  if (!existsSync(CHROME)) throw new Error(`Chrome not found: ${CHROME} (use --chrome or CHROME_PATH)`)
  const profile = mkdtempSync(join(tmpdir(), 'vodka-preview-'))
  const chrome = spawn(CHROME, [
    '--headless', `--remote-debugging-port=${DEBUG_PORT}`, `--user-data-dir=${profile}`,
    '--no-first-run', '--no-default-browser-check', '--hide-scrollbars', '--mute-audio',
    '--font-render-hinting=none', `--window-size=${WIDTH},${HEIGHT}`, 'about:blank',
  ], { stdio: 'ignore' })
  children.push(chrome)
  process.on('exit', () => rmSync(profile, { recursive: true, force: true }))
  let target
  await waitFor(async () => {
    const list = await (await fetch(`http://127.0.0.1:${DEBUG_PORT}/json/list`)).json()
    target = list.find(t => t.type === 'page')
    return target
  }, 'Chrome DevTools')
  return Cdp.connect(target.webSocketDebuggerUrl)
}

const problems = []
function watchConsole(cdp) {
  cdp.on(({ method, params }) => {
    if (method === 'Runtime.consoleAPICalled' && ['error', 'warning', 'assert'].includes(params.type)) {
      const text = params.args.map(a => a.value ?? a.description ?? '').join(' ')
      problems.push(`console.${params.type}: ${text}`)
      console.log(`[page ${params.type}] ${text}`)
    } else if (method === 'Runtime.exceptionThrown') {
      const d = params.exceptionDetails
      const text = d.exception?.description ?? d.text
      problems.push(`exception: ${text}`)
      console.log(`[page exception] ${text}`)
    } else if (method === 'Log.entryAdded' && params.entry.level === 'error') {
      problems.push(`log: ${params.entry.text} ${params.entry.url ?? ''}`)
      console.log(`[page log error] ${params.entry.text} ${params.entry.url ?? ''}`)
    }
  })
}

// Wait until async mocks have settled: no "Detecting…"/loading placeholders.
async function settle(cdp) {
  await waitFor(() => cdp.eval(`(() => {
    const pane = document.getElementById('pane')
    if (!pane || !pane.children.length) return false
    const text = document.body.innerText
    return !/Detecting…|Detecting\\.\\.\\.|Loading…|Checking…/.test(text)
  })()`), 'UI to settle', 6000).catch(() => console.log('[shoot] note: page still shows a loading placeholder'))
  await cdp.eval('document.fonts.ready.then(() => true)')
  await sleep(350)
}

async function show(cdp, tab, section) {
  await cdp.eval(`(() => {
    const nav = [...document.querySelectorAll('[data-tab="${tab}"]')]
    const button = nav.find(b => b.getAttribute('role') === 'tab') ?? nav[0]
    if (!button) throw new Error('no nav button for ${tab}')
    button.click()
    return true
  })()`)
  if (section) {
    await waitFor(() => cdp.eval(`!!document.querySelector('[data-settings-tab="${section}"]')`), `settings section ${section}`)
    await cdp.eval(`document.querySelector('[data-settings-tab="${section}"]').click(), true`)
  }
  await cdp.eval(`(() => { for (const el of document.querySelectorAll('#pane, #canvas, .canvas, main')) el.scrollTop = 0; return true })()`)
  await settle(cdp)
}

async function main() {
  const base = await startVite()
  const cdp = await startChrome()
  watchConsole(cdp)
  await cdp.send('Runtime.enable')
  await cdp.send('Log.enable')
  await cdp.send('Page.enable')
  await cdp.send('Emulation.setDeviceMetricsOverride', { width: WIDTH, height: HEIGHT, deviceScaleFactor: scale, mobile: false })

  const params = new URLSearchParams({ lang })
  if (flag('update')) params.set('update', '1')
  if (theme) params.set('theme', theme)
  const url = `${base}?${params}`
  console.log(`[shoot] ${url} at ${WIDTH}x${HEIGHT} @${scale}x`)
  await cdp.send('Page.navigate', { url })
  await waitFor(() => cdp.eval(`!!document.querySelector('[data-tab="Play"]')`), 'launcher shell')
  await settle(cdp)

  mkdirSync(outDir, { recursive: true })
  const shots = only ? SHOTS.filter(([name]) => only.includes(name)) : SHOTS
  if (!shots.length) throw new Error(`--only matched nothing; names: ${SHOTS.map(s => s[0]).join(', ')}`)
  for (const [name, tab, section] of shots) {
    await show(cdp, tab, section)
    const { data } = await cdp.send('Page.captureScreenshot', { format: 'png' })
    const file = join(outDir, `${name}.png`)
    writeFileSync(file, Buffer.from(data, 'base64'))
    console.log(`[shoot] ${file}`)
  }

  if (problems.length) console.log(`[shoot] ${problems.length} console problem(s) reported above`)
  cleanup()
  if (flag('keep-server')) console.log(`[shoot] vite still running on ${base}`)
  process.exit(0)
}

main().catch(error => {
  console.error(`[shoot] ${error.stack ?? error}`)
  cleanup()
  process.exit(1)
})
