import { expect, it } from 'vitest'
import { driveNumber, driveValue, validDrive } from '../src/drive'
import { archive, compare } from '../src/history'
import { incidentTitle, reading } from '../src/timeline'

const rows = Array.from({ length: 8 }, (_, i) => ({
  shiftapp_utc: new Date(i * 1000).toISOString(), game: i < 4 ? '0' : '1', disk_c_busy_pct: i < 4 ? '98' : '0',
}))
it('distinguishes missing disk data from zero load and submillisecond latency', () => {
  expect(validDrive({})).toBe(true)
  expect(validDrive({ disk_c_busy_pct: 0, disk_c_queue: 0.04, disk_c_read_ms: null, disk_c_write_ms: 250, disk_c_age_ms: 3000 })).toBe(true)
  for (const invalid of [{ disk_c_age_ms: 3001 }, { disk_c_busy_pct: 101 }, { disk_c_write_ms: '1' }, { disk_c_queue: -1 }, { disk_c_read_ms: Infinity }])
    expect(validDrive(invalid)).toBe(false)
  expect(driveNumber(driveValue('0'), ' мс')).toBe('0 мс')
  expect(driveNumber(driveValue('0.001'), ' мс')).toBe('< 0,01 мс')
  for (const missing of [null, '', ' ', 'NaN', -1])
    expect(driveNumber(driveValue(missing), ' мс')).toBe('—')
  expect(reading(rows[4]!, 'disk')).toBe(0)
  expect(reading({ ...rows[4]!, disk_c_busy_pct: '101' }, 'disk')).toBeNull()
})

it('keeps latency in milliseconds and disk activity in percent across modes', () => {
  const events = (['disk', 'disk_latency'] as const).map((kind, at) => ({
    kind, at, utc: rows[at]!.shiftapp_utc, value: at ? 125.5 : 98,
  }))
  const data = { files: [], file: null, start: 0, count: rows.length, marks: [], rows, events, has_disk: true }
  expect(archive(data)).toBe(true)
  expect(archive({ ...data, has_disk: 'yes' })).toBe(false)
  expect(events.map(incidentTitle)).toEqual(['Диск C: 98%', 'Задержка C: · 125,5 мс'])
  expect(compare(rows, 4)?.metrics.at(-1)).toEqual({ label: 'Диск C:', before: 98, after: 0 })
  expect(compare(rows.map((r, i) => i ? r : { ...r, disk_c_busy_pct: '' }), 4)?.metrics.at(-1)?.before).toBeNull()
  expect(compare(rows.map(({ shiftapp_utc, game }) => ({ shiftapp_utc, game })), 4)?.metrics).toHaveLength(4)
})
