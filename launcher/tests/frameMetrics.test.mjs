import assert from 'node:assert/strict'
import test from 'node:test'
import { createLiveTelemetry, frameMetricDetails, frameMetricTitle, updateFrameMetrics } from '../src/frameMetrics.ts'

const session = () => ({ startedAt: 0, fps: null, frameMs: null })
const report = (n, us) =>
  'INFO times between presents over ' + n + ' frames: median 10.0, longest 95.0; total interval ' + us + ' us'
const lastSecond = '60.0 fps, 16.7 ms/frame (13.1 ms preparing)'

test('the one-second line cannot overwrite the matching window', () => {
  const stats = session()
  assert.ok(updateFrameMetrics(stats, report(100, 5000000)))
  assert.equal(updateFrameMetrics(stats, lastSecond), false)
  assert.deepEqual([stats.fps, stats.frameMs], [20, 50])
  assert.ok(updateFrameMetrics(stats, report(301, 5000000)))
  assert.deepEqual([stats.fps, stats.frameMs], [60.2, 5000 / 301])
})

test('a fresh session can still read an old runtime', () => {
  const stats = session()
  assert.equal(updateFrameMetrics(stats, 'times between presents over 50 frames: median 21.0'), false)
  assert.ok(updateFrameMetrics(stats, lastSecond))
  assert.deepEqual([stats.fps, stats.frameMs], [60, 16.7])
  assert.ok(updateFrameMetrics(stats, report(150, 5000000)))
  assert.deepEqual([stats.fps, stats.frameMs], [30, 1000 / 30])
})

test('a cap or invalid count cannot change either reading', () => {
  const stats = session()
  for (const line of ['cap 60 fps', report(0, 5000000), report(50, 0), report(3, '9007199254740992')]) {
    assert.equal(updateFrameMetrics(stats, line), false)
  }
  assert.deepEqual(stats, session())
})

const fullWindow =
  'INFO times between presents over 240 frames: shortest 14.8 ms, median 16.6, 95th percentile 19.4, ' +
  '99th 27.1, longest 41.2; change from one to the next: median 0.2 ms, 95th percentile 3.4, largest 18.0; ' +
  'total interval 4000000 us'
const fullSecond =
  '60.0 fps, 16.7 ms/frame (13.1 ms preparing: copies 0.4 ms 8.0 MB; 15.8 ms on the GPU; ' +
  '0.2 ms copying back 1.0 MB), 42 draws/frame'

test('the runtime distribution exposes percentiles without losing exact FPS', () => {
  const stats = session()
  assert.ok(updateFrameMetrics(stats, fullWindow))
  assert.deepEqual(
    [stats.fps, stats.frameMs, stats.frameSamples, stats.shortestMs, stats.p50Ms, stats.p95Ms, stats.p99Ms, stats.longestMs],
    [60, 4000 / 240, 240, 14.8, 16.6, 19.4, 27.1, 41.2],
  )
  assert.ok(updateFrameMetrics(stats, fullSecond))
  assert.deepEqual([stats.fps, stats.frameMs, stats.cpuMs, stats.gpuMs], [60, 4000 / 240, 13.1, 15.8])
  assert.equal(frameMetricDetails(stats), 'CPU 13.1 ms · GPU 15.8 ms · P95 19.4 ms · P99 27.1 ms')
  assert.equal(frameMetricTitle(stats), 'P50 16.6 ms · Max 41.2 ms · n=240')
})

test('CPU and GPU timings also parse before the first full window', () => {
  const stats = session()
  assert.ok(updateFrameMetrics(stats, fullSecond))
  assert.deepEqual([stats.fps, stats.frameMs, stats.cpuMs, stats.gpuMs], [60, 16.7, 13.1, 15.8])
  assert.ok(updateFrameMetrics(stats, fullWindow))
  assert.deepEqual([stats.fps, stats.frameMs, stats.cpuMs, stats.gpuMs], [60, 4000 / 240, 13.1, 15.8])
})

test('invalid distributions are atomic and a new session drops every old field', () => {
  const stats = session()
  assert.ok(updateFrameMetrics(stats, fullWindow))
  assert.ok(updateFrameMetrics(stats, fullSecond))
  const before = { ...stats }
  const malformed = fullWindow.replace('95th percentile 19.4', '95th percentile NaN')
  const inverted = fullWindow.replace('99th 27.1', '99th 18.0')
  assert.equal(updateFrameMetrics(stats, malformed), false)
  assert.equal(updateFrameMetrics(stats, inverted), false)
  assert.deepEqual(stats, before)
  const fresh = createLiveTelemetry(1234)
  assert.deepEqual(fresh, { startedAt: 1234, fps: null, frameMs: null })
  assert.equal(frameMetricDetails(fresh), '')
  assert.equal(frameMetricTitle(fresh), '')
})
