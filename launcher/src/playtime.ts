// The play time card in the rail (see playtime-core.ts for the bookkeeping).
import { t } from './i18n'
import { playtimeSummary as summary, onPlaytimeChange } from './playtime-core'
import { el } from './render'
import { state } from './state'
import { esc } from './ui'

export { playSessionEnded, playSessionStarted, playSessionTick, recoverPlaytime } from './playtime-core'

export function playtimeSummary(now = Date.now()) {
  return summary(now, !!state.process?.active && state.process.kind === 'play')
}

export function formatPlaytime(ms: number): string {
  const minutes = Math.floor(ms / 60_000)
  const hours = Math.floor(minutes / 60)
  if (hours === 0) return t('{0} min', minutes)
  return t('{0} h {1} min', hours, minutes % 60)
}

export function renderPlaytime(): string {
  const { today, total, last, sessions } = playtimeSummary()
  if (!sessions && !total) {
    return `<div class="playtime-head">${esc(t('Playtime'))}</div><div class="playtime-empty">${esc(t('No play yet'))}</div>`
  }
  const row = (label: string, value: string) =>
    `<div class="playtime-row"><span>${esc(label)}</span><strong>${esc(value)}</strong></div>`
  return `<div class="playtime-head">${esc(t('Playtime'))}</div>` +
    row(t('Today'), formatPlaytime(today)) +
    row(t('Total'), formatPlaytime(total)) +
    (last ? row(t('Last session'), formatPlaytime(last)) : '')
}

export function drawPlaytime(): void {
  const box = el('rail-playtime')
  if (!box) return
  const html = renderPlaytime()
  if (box.innerHTML !== html) box.innerHTML = html
}

onPlaytimeChange(drawPlaytime)
