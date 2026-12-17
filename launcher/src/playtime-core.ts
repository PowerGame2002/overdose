// Play time bookkeeping without UI: today, all time and the last session,
// kept in the launcher's own storage. A session is recorded when the game
// closes; while it runs a checkpoint is written every half minute, so a
// launcher that closes or crashes mid-session still counts the time up to its
// last checkpoint.

let changed: () => void = () => {}

/** Called after every stored change, to redraw the card. */
export function onPlaytimeChange(callback: () => void): void {
  changed = callback
}

const storageKey = 'overdose.playtime.v1'
const CHECKPOINT_MS = 30_000
const DAYS_KEPT = 120

interface Playtime {
  totalMs: number
  sessions: number
  days: Record<string, number>
  lastMs: number
  open: { start: number; seen: number } | null
}

function empty(): Playtime {
  return { totalMs: 0, sessions: 0, days: {}, lastMs: 0, open: null }
}

function load(): Playtime {
  try {
    const raw = JSON.parse(localStorage.getItem(storageKey) ?? 'null')
    if (raw && typeof raw.totalMs === 'number' && raw.days && typeof raw.days === 'object') return { ...empty(), ...raw }
  } catch { /* fall through */ }
  return empty()
}

function save(data: Playtime): void {
  try { localStorage.setItem(storageKey, JSON.stringify(data)) } catch { /* session only */ }
}

function dayKey(ms: number): string {
  const d = new Date(ms)
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
}

// Split [start, end) across local days so a session past midnight counts on both.
function addSpan(data: Playtime, start: number, end: number): void {
  let from = start
  while (from < end) {
    const next = new Date(from)
    next.setHours(24, 0, 0, 0)
    const until = Math.min(end, next.getTime())
    const key = dayKey(from)
    data.days[key] = (data.days[key] ?? 0) + (until - from)
    from = until
  }
  const keys = Object.keys(data.days).sort()
  for (const key of keys.slice(0, Math.max(0, keys.length - DAYS_KEPT))) delete data.days[key]
}

function close(data: Playtime, end: number): void {
  const open = data.open
  if (!open) return
  const stop = Math.max(open.start, Math.min(end, open.seen + CHECKPOINT_MS))
  const span = stop - open.start
  if (span > 0) {
    addSpan(data, open.start, stop)
    data.totalMs += span
    data.sessions += 1
    data.lastMs = span
  }
  data.open = null
}

/** A session left open by a launcher that closed mid-game ends at its last checkpoint. */
export function recoverPlaytime(): void {
  const data = load()
  if (!data.open) return
  close(data, data.open.seen)
  save(data)
}

export function playSessionStarted(start: number): void {
  const data = load()
  close(data, data.open?.seen ?? start)
  data.open = { start, seen: start }
  save(data)
  changed()
}

let lastCheckpoint = 0

export function playSessionTick(now = Date.now()): void {
  if (now - lastCheckpoint < CHECKPOINT_MS) return
  lastCheckpoint = now
  const data = load()
  if (!data.open) return
  data.open.seen = now
  save(data)
  changed()
}

export function playSessionEnded(end = Date.now()): void {
  const data = load()
  if (!data.open) return
  data.open.seen = end
  close(data, end)
  save(data)
  changed()
}

export function playtimeSummary(now = Date.now(), playing = false): { today: number; total: number; last: number; sessions: number } {
  const data = load()
  let today = data.days[dayKey(now)] ?? 0
  let total = data.totalMs
  if (data.open && playing) {
    const live = Math.max(0, now - data.open.start)
    total += live
    today += Math.max(0, now - Math.max(data.open.start, new Date(now).setHours(0, 0, 0, 0)))
  }
  return { today, total, last: data.lastMs, sessions: data.sessions }
}

