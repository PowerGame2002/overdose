// Pure bookkeeping for the Performance page: parses one session CSV written by
// larp-gpu's overlay::perf_log (one line per second) and summarizes it.
// No DOM here, so it can be tested in Node.

export type PerfSample = {
  t: number
  fps: number
  low1: number
  shown: number
  gpu: number | null
  cpu: number | null
  pcCpu: number | null
  vramMb: number | null
  vramBudgetMb: number | null
  ramMb: number | null
}

export type PerfSummary = {
  seconds: number
  avgFps: number
  low1Fps: number
  avgShownFps: number
  avgGpu: number | null
  avgCpu: number | null
  peakVramMb: number | null
  vramBudgetMb: number | null
  peakRamMb: number | null
}

const COLUMNS = ['t_s', 'fps', 'low1_fps', 'shown_fps', 'gpu_pct', 'cpu_pct', 'pc_cpu_pct', 'vram_mb', 'vram_budget_mb', 'ram_mb'] as const

function num(text: string | undefined): number | null {
  if (text === undefined || text.trim() === '') return null
  const value = Number(text)
  return Number.isFinite(value) ? value : null
}

/** Parses a session CSV; lines that do not fit the header are skipped. */
export function parsePerfCsv(text: string): PerfSample[] {
  const lines = text.split(/\r?\n/).filter(line => line.trim() !== '')
  if (!lines.length) return []
  const header = lines[0].split(',').map(name => name.trim())
  const index = Object.fromEntries(COLUMNS.map(name => [name, header.indexOf(name)])) as Record<(typeof COLUMNS)[number], number>
  if (index.t_s < 0 || index.fps < 0) return []
  const samples: PerfSample[] = []
  for (const line of lines.slice(1)) {
    const cells = line.split(',')
    // A line the game is still writing (read mid-session) is incomplete: skip it.
    if (cells.length !== header.length) continue
    const at = (name: (typeof COLUMNS)[number]) => (index[name] < 0 ? null : num(cells[index[name]]))
    const t = at('t_s')
    const fps = at('fps')
    if (t === null || fps === null) continue
    samples.push({
      t,
      fps,
      low1: at('low1_fps') ?? fps,
      shown: at('shown_fps') ?? fps,
      gpu: at('gpu_pct'),
      cpu: at('cpu_pct'),
      pcCpu: at('pc_cpu_pct'),
      vramMb: at('vram_mb'),
      vramBudgetMb: at('vram_budget_mb'),
      ramMb: at('ram_mb'),
    })
  }
  return samples
}

function mean(values: (number | null)[]): number | null {
  const known = values.filter((v): v is number => v !== null)
  return known.length ? known.reduce((a, b) => a + b, 0) / known.length : null
}

// A loop, not Math.max(...values): a day-long session has ~86k seconds,
// past what spreading into arguments allows.
function peak(values: (number | null)[]): number | null {
  let best: number | null = null
  for (const v of values) if (v !== null && (best === null || v > best)) best = v
  return best
}

function lowest(values: number[]): number {
  let best = Infinity
  for (const v of values) if (v < best) best = v
  return best
}

/**
 * Seconds with no frame of the title's (loading, a paused or minimised
 * window) say nothing about how fast it ran: the frame figures leave them out.
 */
export function rendered(sample: PerfSample): boolean {
  return sample.fps > 0
}

/**
 * The session's 1% low: the mean of the slowest 1% of seconds by their own
 * 1% low figure (at least one second), so a single hitch shows.
 */
function sessionLow1(samples: PerfSample[]): number {
  const lows = samples.map(s => s.low1).sort((a, b) => a - b)
  const count = Math.max(1, Math.round(lows.length / 100))
  return lows.slice(0, count).reduce((a, b) => a + b, 0) / count
}

export function summarizePerf(samples: PerfSample[]): PerfSummary | null {
  if (!samples.length) return null
  const frames = samples.filter(rendered)
  return {
    seconds: samples[samples.length - 1].t - samples[0].t,
    avgFps: mean(frames.map(s => s.fps)) ?? 0,
    low1Fps: frames.length ? sessionLow1(frames) : 0,
    avgShownFps: mean(frames.map(s => s.shown)) ?? 0,
    avgGpu: mean(samples.map(s => s.gpu)),
    avgCpu: mean(samples.map(s => s.cpu ?? s.pcCpu)),
    peakVramMb: peak(samples.map(s => s.vramMb)),
    vramBudgetMb: peak(samples.map(s => s.vramBudgetMb)),
    peakRamMb: peak(samples.map(s => s.ramMb)),
  }
}

/**
 * At most `buckets` samples for drawing: each bucket keeps its mean, except
 * the 1% low, which keeps its worst second so short drops stay visible.
 */
export function downsamplePerf(samples: PerfSample[], buckets: number): PerfSample[] {
  if (samples.length <= buckets || buckets < 2) return samples
  const out: PerfSample[] = []
  const size = samples.length / buckets
  for (let b = 0; b < buckets; b++) {
    const part = samples.slice(Math.floor(b * size), Math.floor((b + 1) * size))
    if (!part.length) continue
    // Frameless seconds would pull a bucket towards 0; a bucket of only
    // those stays at 0, which the page draws as a gap.
    const frames = part.filter(rendered)
    out.push({
      t: part[0].t,
      fps: mean(frames.map(s => s.fps)) ?? 0,
      low1: frames.length ? lowest(frames.map(s => s.low1)) : 0,
      shown: mean(frames.map(s => s.shown)) ?? 0,
      gpu: mean(part.map(s => s.gpu)),
      cpu: mean(part.map(s => s.cpu)),
      pcCpu: mean(part.map(s => s.pcCpu)),
      vramMb: peak(part.map(s => s.vramMb)),
      vramBudgetMb: peak(part.map(s => s.vramBudgetMb)),
      ramMb: peak(part.map(s => s.ramMb)),
    })
  }
  return out
}

/** `session-<unix seconds>.csv` -> its start in milliseconds. */
export function sessionStartMs(name: string): number | null {
  const match = /^session-(\d+)\.csv$/.exec(name)
  return match ? Number(match[1]) * 1000 : null
}

export type PerfRange = 'full' | 'first' | 'middle' | 'last'

/** The part of a session a range names: the first, middle or last 60 seconds. */
export function perfRange(samples: PerfSample[], range: PerfRange, seconds = 60): PerfSample[] {
  if (range === 'full' || samples.length < 2) return samples
  const t0 = samples[0].t
  const t1 = samples[samples.length - 1].t
  if (t1 - t0 <= seconds) return samples
  const [from, to] =
    range === 'first' ? [t0, t0 + seconds]
    : range === 'last' ? [t1 - seconds, t1]
    : [(t0 + t1) / 2 - seconds / 2, (t0 + t1) / 2 + seconds / 2]
  return samples.filter(s => s.t >= from && s.t <= to)
}

/**
 * What held the frame rate back, as keys the page words: gpu, cpu or
 * balanced, plus vram. The game's CPU share is of the whole PC, so a game
 * held back by one busy thread shows little of it: an idle graphics card is
 * the sign instead. Without a GPU figure no claim is made.
 */
export function perfVerdict(summary: PerfSummary): string[] {
  const gpu = summary.avgGpu
  const keys = gpu === null ? [] : [gpu >= 90 ? 'gpu' : gpu < 75 ? 'cpu' : 'balanced']
  if (summary.peakVramMb !== null && summary.vramBudgetMb && summary.peakVramMb >= summary.vramBudgetMb * 0.95) keys.push('vram')
  return keys
}
