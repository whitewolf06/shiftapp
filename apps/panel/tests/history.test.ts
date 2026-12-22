import { expect, it } from 'vitest'
import { archive, compare, mergeRecent } from '../src/history'
import { axis, curve, reading } from '../src/timeline'

const rows = Array.from({ length: 8 }, (_, i) => ({
  shiftapp_utc: new Date(1000 + i * 1000).toISOString(), game: i < 4 ? '0' : '1', cpu_pct: i < 4 ? '55' : '34',
}))

it('compares equal windows and retains unknown group usage', () => {
  const result = compare(rows, 4)
  expect(result?.n).toBe(4)
  expect(result?.metrics[1]).toMatchObject({ before: 55, after: 34 })
  expect(result?.metrics[0]?.before).toBeNull()
  expect(result?.ram).toEqual([null, null])
  expect(compare(rows.map(r => ({ ...r, group_ws_mib: r.game === '0' ? '900' : '800' })), 4)?.ram).toEqual([900, 800])
  expect(compare(rows.slice(0, 6), 1)).toBeUndefined()
})
it('breaks lines on missed samples', () => {
  const points = [{ at: 0, value: 10 }, { at: 1000, value: null }, { at: 2000, value: 80 }, { at: 5000, value: 35 }]
  const result = curve(points, n => n / 50)
  expect(result.dots).toHaveLength(3)
  expect(result.line).toBe('')
  expect(curve([{ at: 0, value: 0 }, { at: 1000, value: 90 }], n => n / 10).line).toBe('M0.000 100.00L100.000 10.00')
})
it('checks window bounds and file identities', () => {
  const id = '00000000000000000001'
  const data = { files: [id], file: id, start: 0, count: rows.length, marks: [2], rows }
  expect(archive(data)).toBe(true)
  expect(archive({ ...data, marks: [9] })).toBe(false)
  expect(archive({ ...data, file: '../etc' })).toBe(false)
  expect(archive({ ...data, events: [{ kind: 'cpu', at: 200, utc: rows[0]!.shiftapp_utc, value: 97 }] })).toBe(false)
  expect(archive({ ...data, session: 2, first: 1 })).toBe(false)
})

it('keeps the live tail aligned across eviction and recording restarts', () => {
  const first = { rows: rows.slice(0, 6), file: null, files: [], start: 0, count: 6, session: 1, first: 0, marks: [] }
  const next = { ...first, first: 2, count: 8, start: 6, rows: rows.slice(6) }
  expect(mergeRecent(first, next).rows).toEqual(rows.slice(2))
  expect(() => mergeRecent(first, { ...next, session: 2 })).toThrow()
  expect(mergeRecent(first, { ...first, session: 2, rows: rows.slice(0, 1), count: 1 }).rows).toHaveLength(1)
})

it('uses elapsed time and percentages for both kinds of memory', () => {
  const scale = axis(rows.map((row, i) => ({ ...row, elapsed_ms: String((i < 4 ? i : i + 10) * 1000) })))
  expect(scale.nearest(0.7)).toBe(4)
  expect(scale.games[0]?.left).toBeCloseTo(1400 / 17)
  const row = { ...rows[0]!, ram_available_mib: '125', ram_total_mib: '500', vram_used_mib: '100', vram_total_mib: '500' }
  expect(reading(row, 'ram')).toBe(75)
  expect(reading(row, 'vram')).toBe(20)
  expect(reading({ ...row, ram_total_mib: '0' }, 'ram')).toBeNull()
})
