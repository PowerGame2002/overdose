// Performance page: one play session at a time (the game writes one CSV per
// session, see src-tauri/src/perf_log.rs): summary tiles, a one-line verdict
// and four single-metric charts (frame rate, GPU, CPU, VRAM), each with its
// own axis. A range picker narrows everything to part of the session.
import { invoke } from '@tauri-apps/api/core'
import { backendText } from '../backend-text'
import { getLanguage, t } from '../i18n'
import {
  downsamplePerf, parsePerfCsv, perfRange, perfVerdict, sessionStartMs, summarizePerf,
  type PerfRange, type PerfSample, type PerfSummary,
} from '../perf-core'
import { el } from '../render'
import { state } from '../state'
import { esc } from '../ui'
import { type Page } from '../views'
import './performance.css'

type Session = { name: string; started: number; bytes: number }

type Extra = { label: string; value: (s: PerfSample) => number | null }

type ChartSpec = {
  id: string
  title: string
  color: string
  unit: (v: number) => string
  value: (s: PerfSample) => number | null
  /** The headline in the corner: the range's average or peak. */
  headline: (summary: PerfSummary) => number | null
  max?: number
  /** A dashed reference line (the VRAM budget). */
  reference?: { label: string; value: (s: PerfSample) => number | null }
  /** More figures for the tooltip. */
  extras?: Extra[]
}

const perf = {
  sessions: null as Session[] | null,
  selected: null as string | null,
  all: [] as PerfSample[],
  range: 'full' as PerfRange,
  loading: false,
  error: '',
}

const gb = (v: number) => t('{0} GB', (v / 1024).toFixed(1))
const pct = (v: number) => `${Math.round(v)}%`
const fpsText = (v: number) => t('{0} FPS', Math.round(v))

const RANGES: [PerfRange, string][] = [['full', 'Full'], ['first', 'First 60 s'], ['middle', 'Middle'], ['last', 'Last 60 s']]

function samples(): PerfSample[] {
  return perfRange(perf.all, perf.range)
}

function charts(): ChartSpec[] {
  return [
    {
      id: 'fps',
      title: t('Frame rate'),
      color: 'var(--viz-fps)',
      unit: fpsText,
      value: s => (s.fps > 0 ? s.fps : null),
      headline: s => s.avgFps,
      extras: [
        { label: t('On screen (with frame generation)'), value: s => (s.fps > 0 ? s.shown : null) },
        { label: t('1% low'), value: s => (s.fps > 0 ? s.low1 : null) },
      ],
    },
    {
      id: 'gpu',
      title: t('GPU utilization'),
      color: 'var(--viz-gpu)',
      unit: pct,
      value: s => s.gpu,
      headline: s => s.avgGpu,
      max: 100,
    },
    {
      id: 'cpu',
      title: t('CPU utilization'),
      color: 'var(--viz-cpu)',
      unit: pct,
      value: s => s.cpu ?? s.pcCpu,
      headline: s => s.avgCpu,
      max: 100,
    },
    {
      id: 'vram',
      title: t('VRAM usage'),
      color: 'var(--viz-vram)',
      unit: gb,
      value: s => s.vramMb,
      headline: s => s.peakVramMb,
      reference: { label: t('VRAM budget'), value: s => s.vramBudgetMb },
      extras: [{ label: t('RAM'), value: s => s.ramMb }],
    },
  ]
}

function formatWhen(ms: number): string {
  try {
    return new Intl.DateTimeFormat(getLanguage(), { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' }).format(new Date(ms))
  } catch {
    return new Date(ms).toLocaleString()
  }
}

function formatDuration(seconds: number): string {
  const minutes = Math.max(1, Math.round(seconds / 60))
  const hours = Math.floor(minutes / 60)
  return hours ? t('{0} h {1} min', hours, minutes % 60) : t('{0} min', minutes)
}

const VERDICTS: Record<string, string> = {
  gpu: 'The graphics card did most of the work. For more FPS, lower the graphics settings.',
  cpu: 'The graphics card was not fully used, so the processor most likely held the game back. Lowering the graphics settings helps little here.',
  balanced: 'Balanced CPU and GPU load across the recorded session.',
  vram: 'Video memory was nearly full, which can cause stutter.',
}

function renderTiles(summary: PerfSummary): string {
  const tile = (label: string, value: string, hero = false) =>
    `<div class="perf-tile"><span class="perf-tile-label">${esc(label)}</span><strong class="perf-tile-value${hero ? ' is-hero' : ''}">${esc(value)}</strong></div>`
  const load = [summary.avgGpu, summary.avgCpu].map(v => (v === null ? '–' : pct(v))).join(' / ')
  return `<div class="perf-tiles">${[
    tile(t('Average FPS'), summary.avgFps.toFixed(1), true),
    tile(t('1% low'), summary.low1Fps.toFixed(1)),
    tile(t('VRAM peak'), summary.peakVramMb === null ? '–' : gb(summary.peakVramMb)),
    tile(t('GPU / CPU'), load),
    tile(t('RAM peak'), summary.peakRamMb === null ? '–' : gb(summary.peakRamMb)),
  ].join('')}</div>`
}

// The picker row: shown even when a session cannot be read or has no
// measurements, so another one can still be picked.
function renderFilters(summary: PerfSummary | null): string {
  const sessions = perf.sessions ?? []
  const options = sessions
    .map((s, i) => {
      const when = formatWhen(sessionStartMs(s.name) ?? s.started * 1000)
      const label = i === 0 ? t('{0} (latest)', when) : when
      return `<option value="${esc(s.name)}"${s.name === perf.selected ? ' selected' : ''}>${esc(label)}</option>`
    })
    .join('')
  const chips = RANGES.map(([id, label]) =>
    `<button type="button" class="perf-chip" data-range="${id}" aria-pressed="${perf.range === id}">${esc(t(label))}</button>`).join('')
  return `<div class="perf-filters">
      <label class="perf-picker"><span class="sr-only">${esc(t('Play session'))}</span><select id="perf-session" aria-label="${esc(t('Play session'))}">${options}</select></label>
      <button type="button" class="perf-icon-btn" id="perf-refresh" title="${esc(t('Refresh'))}" aria-label="${esc(t('Refresh'))}">
        <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M13 8a5 5 0 1 1-1.5-3.6"/><path d="M13 2.8v2.6h-2.6"/></svg>
      </button>
      ${summary ? `<span class="perf-meta">${esc(t('Length: {0}', formatDuration(summary.seconds)))}</span>` : ''}
      ${summary ? `<div class="perf-chips" role="group" aria-label="${esc(t('Range'))}">${chips}</div>` : ''}
    </div>`
}

function renderRecap(summary: PerfSummary): string {
  const verdict = perfVerdict(summary).map(key => t(VERDICTS[key])).join(' ')
  return `<section class="perf-recap">
    ${renderFilters(summary)}
    ${renderTiles(summary)}
    ${verdict ? `<p class="perf-verdict">${esc(verdict)}</p>` : ''}
  </section>`
}

function renderChartShell(spec: ChartSpec, summary: PerfSummary): string {
  const head = spec.headline(summary)
  return `<section class="perf-card" style="--series:${spec.color}" aria-labelledby="perf-${spec.id}-title">
    <header class="perf-card-head">
      <h3 id="perf-${spec.id}-title">${esc(spec.title)}</h3>
      <strong class="perf-card-value">${head === null ? '–' : esc(spec.unit(head))}</strong>
    </header>
    <div class="perf-chart" id="perf-chart-${spec.id}"></div>
    <footer class="perf-card-foot" id="perf-foot-${spec.id}"></footer>
  </section>`
}

function renderBody(): string {
  if (perf.sessions === null) return `<div class="perf-empty">${esc(t('Loading…'))}</div>`
  if (!perf.sessions.length) {
    return `<div class="perf-empty"><strong>${esc(t('No measured play yet'))}</strong><span>${esc(t('Start the game and play for a while: every second of play is recorded here, with frame rate, load and memory.'))}</span></div>`
  }
  const summary = perf.error ? null : summarizePerf(samples())
  if (!summary) {
    const message = perf.error ? backendText(perf.error) : perf.loading ? t('Loading…') : t('This session has no measurements.')
    return `<section class="perf-recap">${renderFilters(null)}</section><div class="perf-empty">${esc(message)}</div>`
  }
  return `<div class="perf-body${perf.loading ? ' is-loading' : ''}">${renderRecap(summary)}<div class="perf-grid-cards">${charts().map(spec => renderChartShell(spec, summary)).join('')}</div></div>`
}

// ---------------------------------------------------------------------------
// Charts (SVG, drawn at the container's real width so strokes stay crisp)
// ---------------------------------------------------------------------------

const HEIGHT = 150
const PAD = { top: 8, right: 2, bottom: 4, left: 2 }

function niceMax(value: number): number {
  if (value <= 0) return 1
  const step = 10 ** Math.floor(Math.log10(value))
  for (const m of [1, 1.2, 1.5, 2, 2.5, 3, 4, 5, 6, 8, 10]) if (m * step >= value) return m * step
  return 10 * step
}

function clock(seconds: number): string {
  const s = Math.round(seconds)
  const h = Math.floor(s / 3600)
  const m = Math.floor((s % 3600) / 60)
  const sec = s % 60
  return h ? `${h}:${String(m).padStart(2, '0')}:${String(sec).padStart(2, '0')}` : `${m}:${String(sec).padStart(2, '0')}`
}

function linePath(points: [number, number][]): string {
  return points.map(([px, py], i) => `${i ? 'L' : 'M'}${px.toFixed(1)} ${py.toFixed(1)}`).join('')
}

function drawChart(box: HTMLElement, foot: HTMLElement | null, spec: ChartSpec, all: PerfSample[]): void {
  const width = Math.max(200, Math.floor(box.clientWidth))
  const data = downsamplePerf(all, Math.max(2, Math.floor(width / 3)))
  const known = data.map(spec.value).filter((v): v is number => v !== null)
  if (!data.length || !known.length) {
    box.innerHTML = `<div class="perf-chart-empty">${esc(t('Not measured'))}</div>`
    if (foot) foot.textContent = ''
    return
  }
  const refs = spec.reference ? data.map(spec.reference.value).filter((v): v is number => v !== null) : []
  const t0 = data[0].t
  const t1 = Math.max(t0 + 1, data[data.length - 1].t)
  const top = spec.max ?? niceMax(Math.max(1, ...known, ...refs) * 1.1)
  const x = (t: number) => PAD.left + ((t - t0) / (t1 - t0)) * (width - PAD.left - PAD.right)
  const y = (v: number) => PAD.top + (1 - Math.min(v, top) / top) * (HEIGHT - PAD.top - PAD.bottom)
  const base = HEIGHT - PAD.bottom

  // Gaps (unknown seconds) split the line into runs.
  const runs: [number, number][][] = [[]]
  for (const p of data) {
    const v = spec.value(p)
    if (v === null) { if (runs[runs.length - 1].length) runs.push([]); continue }
    runs[runs.length - 1].push([x(p.t), y(v)])
  }
  const live = runs.filter(run => run.length)
  const gradient = `perf-fill-${spec.id}`
  const area = live.map(run => `<path class="perf-area" fill="url(#${gradient})" d="${linePath(run)}L${run[run.length - 1][0].toFixed(1)} ${base}L${run[0][0].toFixed(1)} ${base}Z"/>`).join('')
  const line = live.map(run => `<path class="perf-line" d="${linePath(run)}"/>`).join('')
  const grid = [0.5, 1].map(f => `<line class="perf-grid" x1="0" x2="${width}" y1="${y(f * top)}" y2="${y(f * top)}"/>`).join('')
  const reference = refs.length
    ? `<line class="perf-ref" x1="0" x2="${width}" y1="${y(Math.max(...refs))}" y2="${y(Math.max(...refs))}"/>`
    : ''

  box.innerHTML = `<svg class="perf-svg" style="width:${width}px;height:${HEIGHT}px" width="${width}" height="${HEIGHT}" viewBox="0 0 ${width} ${HEIGHT}" role="group" aria-label="${esc(spec.title)}">
      <defs><linearGradient id="${gradient}" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" style="stop-color:${spec.color};stop-opacity:0.32"/><stop offset="1" style="stop-color:${spec.color};stop-opacity:0"/>
      </linearGradient></defs>
      ${grid}${reference}${area}${line}
      <line class="perf-crosshair" y1="${PAD.top}" y2="${base}" x1="0" x2="0" visibility="hidden"/>
      <circle class="perf-dot" r="4" cx="0" cy="0" visibility="hidden"/>
      <rect class="perf-hit" x="0" y="0" width="${width}" height="${HEIGHT}" tabindex="0" aria-label="${esc(t('{0}: move with the arrow keys', spec.title))}"/>
    </svg><div class="perf-tip" aria-live="polite" hidden></div>`

  if (foot) {
    const minText = t('min {0}', spec.unit(Math.min(...known)))
    const maxText = t('max {0}', spec.unit(Math.max(...known)))
    const refText = refs.length && spec.reference ? ` · ${spec.reference.label}: ${spec.unit(Math.max(...refs))}` : ''
    foot.innerHTML = `<span>${esc(minText)}</span><span>${esc(clock(t1 - t0))}${esc(refText)}</span><span>${esc(maxText)}</span>`
  }

  const svg = box.querySelector('svg')!
  const hair = box.querySelector<SVGLineElement>('.perf-crosshair')!
  const dot = box.querySelector<SVGCircleElement>('.perf-dot')!
  const tip = box.querySelector<HTMLDivElement>('.perf-tip')!
  const rows: Extra[] = [{ label: spec.title, value: spec.value }, ...(spec.extras ?? [])]
  if (spec.reference) rows.push(spec.reference)
  const show = (index: number) => {
    const p = data[Math.max(0, Math.min(data.length - 1, index))]
    const px = x(p.t)
    const v = spec.value(p)
    hair.setAttribute('x1', String(px))
    hair.setAttribute('x2', String(px))
    hair.setAttribute('visibility', 'visible')
    if (v !== null) {
      dot.setAttribute('cx', String(px))
      dot.setAttribute('cy', String(y(v)))
      dot.setAttribute('visibility', 'visible')
    } else dot.setAttribute('visibility', 'hidden')
    tip.replaceChildren()
    const head = document.createElement('div')
    head.className = 'perf-tip-time'
    head.textContent = clock(p.t - perf.all[0].t)
    tip.append(head)
    for (const row of rows) {
      const value = row.value(p)
      if (value === null) continue
      const line = document.createElement('div')
      line.className = 'perf-tip-row'
      const strong = document.createElement('strong')
      strong.textContent = spec.unit(value)
      const label = document.createElement('span')
      label.textContent = row.label
      line.append(strong, label)
      tip.append(line)
    }
    tip.hidden = false
    const left = px + 12 + tip.offsetWidth > width ? px - 12 - tip.offsetWidth : px + 12
    tip.style.left = `${Math.max(0, left)}px`
  }
  const hide = () => {
    hair.setAttribute('visibility', 'hidden')
    dot.setAttribute('visibility', 'hidden')
    tip.hidden = true
  }
  let focused = data.length - 1
  svg.addEventListener('pointermove', event => {
    const rect = svg.getBoundingClientRect()
    const tAt = t0 + ((event.clientX - rect.left - PAD.left) / (width - PAD.left - PAD.right)) * (t1 - t0)
    let best = 0
    for (let i = 1; i < data.length; i++) if (Math.abs(data[i].t - tAt) < Math.abs(data[best].t - tAt)) best = i
    focused = best
    show(best)
  })
  svg.addEventListener('pointerleave', hide)
  const hit = box.querySelector<SVGRectElement>('.perf-hit')!
  hit.addEventListener('focus', () => show(focused))
  hit.addEventListener('blur', hide)
  hit.addEventListener('keydown', event => {
    const step = event.key === 'ArrowLeft' ? -1 : event.key === 'ArrowRight' ? 1 : 0
    if (!step) return
    event.preventDefault()
    focused = Math.max(0, Math.min(data.length - 1, focused + step * Math.max(1, Math.round(data.length / 50))))
    show(focused)
  })
}

function drawCharts(): void {
  if (state.tab !== 'Performance' || !perf.all.length) return
  const part = samples()
  for (const spec of charts()) {
    const box = el(`perf-chart-${spec.id}`)
    if (box) drawChart(box, el(`perf-foot-${spec.id}`), spec, part)
  }
}

// ---------------------------------------------------------------------------
// Data
// ---------------------------------------------------------------------------

function redraw(): void {
  if (state.tab !== 'Performance') return
  const root = el('perf-root')
  if (!root) return
  root.innerHTML = renderBody()
  wire()
  drawCharts()
}

async function loadSession(name: string): Promise<void> {
  perf.selected = name
  perf.loading = true
  perf.error = ''
  redraw()
  try {
    const text = await invoke<string>('read_perf_session', { name })
    if (perf.selected !== name) return
    perf.all = parsePerfCsv(text ?? '')
  } catch (error) {
    perf.all = []
    perf.error = String((error as { message?: string })?.message ?? error)
  } finally {
    if (perf.selected === name) {
      perf.loading = false
      redraw()
    }
  }
}

let lastRefresh = 0

export async function refreshPerformance(): Promise<void> {
  lastRefresh = Date.now()
  try {
    perf.sessions = (await invoke<Session[]>('list_perf_sessions')) ?? []
  } catch {
    perf.sessions = []
  }
  const keep = perf.sessions.find(s => s.name === perf.selected)
  const next = keep?.name ?? perf.sessions[0]?.name ?? null
  if (next) await loadSession(next)
  else {
    perf.selected = null
    perf.all = []
    redraw()
  }
}

let resizeObserver: ResizeObserver | null = null

function wire(): void {
  el<HTMLSelectElement>('perf-session')?.addEventListener('change', event => {
    perf.range = 'full'
    void loadSession((event.target as HTMLSelectElement).value)
  })
  el('perf-refresh')?.addEventListener('click', () => void refreshPerformance())
  for (const chip of document.querySelectorAll<HTMLButtonElement>('.perf-chip[data-range]')) {
    chip.addEventListener('click', () => {
      perf.range = chip.dataset.range as PerfRange
      redraw()
      document.querySelector<HTMLButtonElement>(`.perf-chip[data-range="${perf.range}"]`)?.focus()
    })
  }
}

export const performancePage: Page = {
  render: () => `<div class="perf-page" id="perf-root">${renderBody()}</div>`,
  mounted() {
    wire()
    drawCharts()
    const root = el('perf-root')
    resizeObserver?.disconnect()
    if (root && typeof ResizeObserver !== 'undefined') {
      let last = root.clientWidth
      resizeObserver = new ResizeObserver(() => {
        if (Math.abs(root.clientWidth - last) < 8) return
        last = root.clientWidth
        drawCharts()
      })
      resizeObserver.observe(root)
    }
    // The shell re-renders the pane for unrelated reasons too: fetch again
    // only when the tab is opened anew or the list is stale.
    if (perf.sessions === null || Date.now() - lastRefresh > 5000) void refreshPerformance()
  },
}
