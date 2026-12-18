import { expect, it } from 'vitest'
import { archive, compare, path } from '../src/history'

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
  expect(path([rows[0]!, rows[7]!], 'cpu_pct')).toBe('M0 45M1 66')
  expect(path(rows, 'gpu_pct')).toBe('')
})
it('checks window bounds and file identities', () => {
  const id = '00000000000000000001'
  const data = { files: [id], file: id, start: 0, count: rows.length, marks: [2], rows }
  expect(archive(data)).toBe(true)
  expect(archive({ ...data, marks: [9] })).toBe(false)
  expect(archive({ ...data, file: '../etc' })).toBe(false)
})
