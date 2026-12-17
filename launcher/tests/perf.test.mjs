import assert from 'node:assert/strict'
import test from 'node:test'

const { parsePerfCsv, summarizePerf, downsamplePerf, sessionStartMs } = await import('../src/perf-core.ts')

const HEADER = 't_s,fps,low1_fps,shown_fps,gpu_pct,cpu_pct,pc_cpu_pct,vram_mb,vram_budget_mb,ram_mb'

test('parses the game CSV and leaves unknown figures null', () => {
  const samples = parsePerfCsv(`${HEADER}\r\n0.0,60.0,50.0,120.0,90.5,,40.0,5000,7680,12000\n1.0,58.0,48.0,116.0,,,,,,\n\nbroken\n`)
  assert.equal(samples.length, 2)
  assert.deepEqual(samples[0], { t: 0, fps: 60, low1: 50, shown: 120, gpu: 90.5, cpu: null, pcCpu: 40, vramMb: 5000, vramBudgetMb: 7680, ramMb: 12000 })
  assert.equal(samples[1].gpu, null)
  assert.equal(samples[1].vramMb, null)
})

test('an empty or foreign file has no samples', () => {
  assert.deepEqual(parsePerfCsv(''), [])
  assert.deepEqual(parsePerfCsv('a,b\n1,2\n'), [])
  assert.equal(summarizePerf([]), null)
})

test('summary: averages, peaks, the PC CPU fallback and the 1% low of the worst seconds', () => {
  const lines = [HEADER]
  for (let t = 0; t < 200; t++) lines.push(`${t},${t === 50 ? 20 : 60},${t === 50 ? 10 : 50},120,80,,30,${4000 + t},7680,${10000 + t}`)
  const s = summarizePerf(parsePerfCsv(lines.join('\n')))
  assert.equal(s.seconds, 199)
  assert.ok(Math.abs(s.avgFps - (199 * 60 + 20) / 200) < 1e-9)
  assert.equal(s.low1Fps, (10 + 50) / 2)
  assert.equal(s.avgGpu, 80)
  assert.equal(s.avgCpu, 30)
  assert.equal(s.peakVramMb, 4199)
  assert.equal(s.vramBudgetMb, 7680)
  assert.equal(s.peakRamMb, 10199)
})

test('downsampling keeps the worst 1% low of each bucket', () => {
  const lines = [HEADER]
  for (let t = 0; t < 1000; t++) lines.push(`${t},60,${t === 777 ? 5 : 50},120,,,,,,`)
  const samples = parsePerfCsv(lines.join('\n'))
  const few = downsamplePerf(samples, 100)
  assert.equal(few.length, 100)
  assert.equal(Math.min(...few.map(s => s.low1)), 5)
  assert.equal(few[0].fps, 60)
  assert.equal(downsamplePerf(samples.slice(0, 10), 100).length, 10)
})

test('session file names carry their start time', () => {
  assert.equal(sessionStartMs('session-1766000000.csv'), 1766000000000)
  assert.equal(sessionStartMs('notes.txt'), null)
})

test('ranges pick the first, middle and last minute; short sessions stay whole', async () => {
  const { perfRange } = await import('../src/perf-core.ts')
  const lines = [HEADER]
  for (let t = 0; t <= 600; t++) lines.push(`${t},60,50,120,,,,,,`)
  const samples = parsePerfCsv(lines.join('\n'))
  const span = part => [part[0].t, part[part.length - 1].t]
  assert.deepEqual(span(perfRange(samples, 'first')), [0, 60])
  assert.deepEqual(span(perfRange(samples, 'middle')), [270, 330])
  assert.deepEqual(span(perfRange(samples, 'last')), [540, 600])
  assert.equal(perfRange(samples, 'full').length, 601)
  assert.equal(perfRange(samples.slice(0, 30), 'last').length, 30)
})

test('the verdict names the busy part and a nearly full VRAM', async () => {
  const { perfVerdict } = await import('../src/perf-core.ts')
  const base = { seconds: 1, avgFps: 60, low1Fps: 50, avgShownFps: 60, peakRamMb: null }
  assert.deepEqual(perfVerdict({ ...base, avgGpu: 97, avgCpu: 40, peakVramMb: 7500, vramBudgetMb: 7680 }), ['gpu', 'vram'])
  assert.deepEqual(perfVerdict({ ...base, avgGpu: 60, avgCpu: 90, peakVramMb: 4000, vramBudgetMb: 7680 }), ['cpu'])
  assert.deepEqual(perfVerdict({ ...base, avgGpu: 82, avgCpu: 50, peakVramMb: null, vramBudgetMb: null }), ['balanced'])
  assert.deepEqual(perfVerdict({ ...base, avgGpu: 70, avgCpu: 12, peakVramMb: null, vramBudgetMb: null }), ['cpu'])
  assert.deepEqual(perfVerdict({ ...base, avgGpu: null, avgCpu: 50, peakVramMb: null, vramBudgetMb: null }), [])
})

test('seconds without frames and a half-written last line stay out of the frame figures', () => {
  const text = `${HEADER}\n0.0,0.0,0.0,0.0,99.0,,,,,\n1.0,60.0,50.0,120.0,90.0,,,,,\n2.0,0.0,0.0,0.0,10.0,,,,,\n3.0,40.0,30.0,80.0,95.0,,,,,\n4.0,12`
  const samples = parsePerfCsv(text)
  assert.equal(samples.length, 4)
  const s = summarizePerf(samples)
  assert.equal(s.avgFps, 50)
  assert.equal(s.low1Fps, 30)
  assert.equal(s.avgShownFps, 100)
  assert.equal(s.seconds, 3)
  const few = downsamplePerf(samples, 2)
  assert.deepEqual(few.map(p => p.fps), [60, 40])
  assert.deepEqual(few.map(p => p.low1), [50, 30])
})

test('a day-long session summarizes without overflowing the call stack', () => {
  const lines = [HEADER]
  for (let t = 0; t < 300_000; t++) lines.push(`${t},60,50,120,90,40,30,5000,7680,${10000 + (t % 7)}`)
  const s = summarizePerf(parsePerfCsv(lines.join('\n')))
  assert.equal(s.peakRamMb, 10006)
  assert.equal(s.avgFps, 60)
})
