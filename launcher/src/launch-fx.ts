// OVERDOSE launch animation: a full-window electric-blue spin-up from the
// Play click until a few seconds after the game process is up, while its
// window comes to the front. Click anywhere to dismiss it early. Only the
// Overdose preset shows it (overdose.css); other presets keep it hidden.
import { t } from './i18n'
import { el } from './render'
import { state } from './state'
import { esc } from './ui'

const HOLD_MS = 7000
let dismissedFor: number | null = null

export function launchFxMarkup(): string {
  return `<div class="od-launch" id="od-launch" hidden aria-hidden="true">
    <div class="od-launch-core">
      <div class="od-launch-ring"></div>
      <div class="od-launch-ring two"></div>
      <svg class="od-launch-bolt" viewBox="0 0 256 256"><path d="M141 52 L96 138 H126 L113 204 L162 112 H131 Z"/></svg>
    </div>
    <div class="od-launch-text" id="od-launch-text"></div>
  </div>`
}

function launching(now: number): boolean {
  if (state.starting) return true
  const p = state.process
  const start = state.telemetry.startedAt
  return !!p?.active && p.kind === 'play' && !!start && now - start < HOLD_MS && dismissedFor !== start
}

export function drawLaunchFx(now = Date.now()): void {
  const box = el('od-launch')
  if (!box) return
  const show = launching(now)
  if (box.hidden === !show) return
  box.hidden = !show
  if (show) {
    const text = el('od-launch-text')
    if (text) text.innerHTML = esc(t('Starting…'))
  }
}

export function dismissLaunchFx(): void {
  dismissedFor = state.telemetry.startedAt
  const box = el('od-launch')
  if (box) box.hidden = true
}
