import type { Row } from '../src/history'
import { expect, it } from 'vitest'
import { frames, sourceCurve } from '../src/diagnosticSources'

const row = (ms: number, fields: Partial<Row> = {}): Row => ({
  shiftapp_utc: new Date(ms + 1000).toISOString(), game: '0', elapsed_ms: String(ms), ...fields,
})
const id = '1234abcd5678'
const sample = `${id}~web-api-1~web~8.21~216~0`

it('ties a branch to the original root across changing children and rejects a reused PID', () => {
  const list = frames([
    row(0, { branches: '123~app #1 → worker #2~20~160~2~1-9' }),
    row(1000, { branches: '234~app #1 → node #3 [demo]~10~170~3~1-9' }),
    row(2000, { branches: '345~app #1 → worker #4~60~175~2~1-99' }),
    row(3000, { branches: '348~node #5~30~180~1' }),
  ], false)
  expect(sourceCurve(list, '1-9', false).map(p => p.value)).toEqual([20, 10, null, null])
  expect(list[1]?.sources[0]?.title).toBe('demo · node')
  expect(list[3]?.sources[0]?.cpu).toBe(30)
})

it('keeps the last Docker reading briefly but plots it only once at the actual sample time', () => {
  const list = frames([
    row(1000, { docker: sample, docker_elapsed_ms: '820' }),
    row(2000),
    row(3000, { docker: `${id}~web-api-1~web~~220~0` }),
    row(4000, { docker: `${id}~web-api-1~web~0~219~1` }),
    row(5000, { docker: 'unavailable' }),
    row(6000, { docker: 'empty' }),
  ], true)
  expect(list[0]).toBe(list[1])
  expect(list[1]?.sources[0]).toMatchObject({ title: 'web · api-1', cpu: 8.21, memory: 216 })
  expect(list[3]?.sources[0]?.paused).toBe(true)
  expect(list[4]?.note).toContain('не ответил')
  expect(list[5]?.note).toContain('не было')
  expect(sourceCurve(list, id, true).map(p => [p.at, p.value])).toEqual([[820, 8.21], [3000, null], [4000, 0], [5000, null], [6000, null]])
})

it('does not reuse data across an outage, a gap, or a mode switch', () => {
  const list = frames([
    row(0, { docker: sample }), row(1000, { game: '1' }), row(2000, { docker: sample }),
    row(7000), row(8000, { docker: `bad|${sample}|partial` }),
  ], true)
  expect(list[1]?.sources).toEqual([])
  expect(list[3]?.sources).toEqual([])
  expect(list[4]?.sources).toHaveLength(1)
  expect(list[4]?.note).toContain('часть')
})
