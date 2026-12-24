import type { Row } from './history'
import { frames } from './diagnosticSources'
import { load, timestamp } from './history'

export function peak(r: Row) {
  const n = Number(r.frame_peak_ms)
  return (r.frame_state === 'displayed' || r.frame_state === 'live') && Number.isFinite(n) && n > 0 ? n : null
}

const decoded = new WeakMap<Row, number[]>()
function intervals(r: Row) {
  if (!peak(r) || !r.frame_us)
    return []
  let data = decoded.get(r)
  if (!data) {
    const values = r.frame_us.split('|', 2049).map(Number)
    data = values.length <= 2048 && values.every(v => Number.isSafeInteger(v) && v > 0 && v <= 86_400_000_000) ? values : []
    decoded.set(r, data)
  }
  return data
}

function same(a: Row, b: Row) {
  return (a.frame_state === 'live') === (b.frame_state === 'live')
    && !!a.foreground_pid && !!a.foreground_creation
    && a.foreground_pid === b.foreground_pid && a.foreground_creation === b.foreground_creation
}

export function stats(samples: Row[]) {
  const source = samples.find(r => peak(r) !== null)?.frame_state
  const us = samples.filter(r => r.frame_state === source).flatMap(intervals).sort((a, b) => b - a)
  const meanFps = (values: number[]) => values.length * 1e6 / values.reduce((sum, v) => sum + v, 0)
  return {
    fps: us.length ? meanFps(us) : null,
    low: us.length >= 100 ? meanFps(us.slice(0, Math.ceil(us.length / 100))) : null,
    count: us.length,
    slow: us.filter(v => v >= 50000).length,
  }
}

export function rolling(rows: Row[], i: number) {
  const sample = rows[i]!
  if (!peak(sample))
    return stats([])
  let start = i
  while (start > 0 && i - start < 9) {
    const prev = rows[start - 1]!
    if (!same(sample, prev) || prev.game !== sample.game || !peak(prev) || timestamp(rows[start]!) - timestamp(prev) > 2500)
      break
    start--
  }
  return stats(rows.slice(start, i + 1))
}

// Compare consecutive pairs of equally sized windows for the same process.
// Exclude the row straddling the transition in either direction.
export function contrast(rows: Row[], cursor: number) {
  const edges = rows.flatMap((r, i) => i && r.game !== rows[i - 1]!.game ? [i] : [])
  const edge = edges.sort((a, b) => Math.abs(a - cursor) - Math.abs(b - cursor))[0]
  if (!edge)
    return
  const origin = rows[edge]!
  if (!peak(origin))
    return
  const before: Row[] = []
  const after: Row[] = []
  for (let n = 1; n <= 15; n++) {
    const left = rows[edge - n]
    const right = rows[edge + n]
    if (!left || !right || left.game === origin.game || right.game !== origin.game
      || !same(left, origin) || !same(right, origin) || !peak(left) || !peak(right)
      || Math.abs(timestamp(origin) - timestamp(left) - 1000 * n) > 600
      || Math.abs(timestamp(right) - timestamp(origin) - 1000 * n) > 600)
      break
    before.push(left)
    after.push(right)
  }
  if (before.length < 3)
    return
  return { source: origin.frame_state, n: before.length, app: origin.foreground_exe, toGame: origin.game === '1', before: stats(before), after: stats(after) }
}

export function coincident(rows: Row[], i: number) {
  const r = rows[i]!
  const duration = peak(r)
  if (duration === null || duration < 50)
    return
  const age = Number(r.frame_ago_ms)
  const offset = Number.isFinite(age) && age >= 0 && age <= 60000 ? age : 0
  const end = timestamp(r) - offset
  const from = end - duration
  let start = i
  while (start > 0 && timestamp(rows[start - 1]!) > from && same(r, rows[start - 1]!))
    start--
  const span = rows.slice(start, i + 1)
  const max = (key: 'cpu_pct' | 'gpu_pct' | 'disk_c_busy_pct') => {
    const values = span.map(s => load(s[key])).filter(v => v !== null)
    return values.length ? Math.max(...values) : null
  }
  function leader(docker: boolean) {
    const list = frames(rows.slice(Math.max(start - 4, 0), i + 1), docker).slice(-span.length)
    return list.flatMap(f => f.sources.map(s => ({ ...s, at: f.at })))
      .filter(s => s.cpu !== null && s.cpu > 0)
      .sort((a, b) => b.cpu! - a.cpu!)[0]
  }
  return {
    ended: new Date(Date.parse(r.shiftapp_utc) - offset).toISOString(),
    cpu: max('cpu_pct'), gpu: max('gpu_pct'), disk: max('disk_c_busy_pct'),
    process: leader(false), docker: leader(true), count: span.length,
  }
}
