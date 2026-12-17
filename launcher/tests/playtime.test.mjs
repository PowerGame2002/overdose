import assert from 'node:assert/strict'
import test from 'node:test'

const store = new Map()
globalThis.localStorage = {
  getItem: key => store.get(key) ?? null,
  setItem: (key, value) => store.set(key, String(value)),
  removeItem: key => store.delete(key),
}
const { playSessionStarted, playSessionEnded, playSessionTick, recoverPlaytime, playtimeSummary } = await import('../src/playtime-core.ts')

const at = (h, m = 0, day = 16) => new Date(2026, 11, day, h, m).getTime()

test('a session past midnight counts on both days and in the total', () => {
  store.clear()
  playSessionStarted(at(23, 30))
  playSessionEnded(at(0, 45, 17))
  const today = playtimeSummary(at(12, 0, 17))
  assert.equal(today.today, 45 * 60_000)
  assert.equal(today.total, 75 * 60_000)
  assert.equal(today.last, 75 * 60_000)
  assert.equal(today.sessions, 1)
  assert.equal(playtimeSummary(at(12, 0, 16)).today, 30 * 60_000)
})

test('a launcher that closes mid-game keeps the time up to its last checkpoint', () => {
  store.clear()
  playSessionStarted(at(10))
  playSessionTick(at(10, 20))
  recoverPlaytime()
  const summary = playtimeSummary(at(12))
  assert.equal(summary.sessions, 1)
  // The last checkpoint plus at most one checkpoint interval.
  assert.equal(summary.total, 20 * 60_000)
})
