import type { Row } from '../src/history'
import { describe, expect, it } from 'vitest'
import { coincident, contrast, peak, rolling, stats } from '../src/frameStats'
import { archive } from '../src/history'

function sample(i: number, game = '0'): Row {
  return {
    shiftapp_utc: new Date(i * 1000).toISOString(),
    elapsed_ms: String(i * 1000), game, foreground_pid: '123', foreground_creation: '901',
    frame_state: 'live', frame_us: Array.from({ length: 100 }, () => 10000).join('|'),
    frame_peak_ms: '10', frame_ago_ms: '25', cpu_pct: '25',
  }
}

describe('frame pacing', () => {
  it('keeps old DXGI submissions apart from displayed frames and missing samples', () => {
    const shown = { ...sample(2), frame_state: 'displayed', frame_us: '16000|16000|120000', frame_peak_ms: '120' }
    expect(rolling([sample(1), shown], 1)).toEqual(stats([shown]))
    expect(stats([shown]).slow).toBe(1)
    expect(rolling([shown, { ...shown, frame_state: 'lost' }], 1).fps).toBeNull()
    const mixed = Array.from({ length: 7 }, (_, i) => ({ ...sample(i, i < 3 ? '1' : '0'), frame_state: i < 3 ? 'live' : 'displayed' }))
    expect(contrast(mixed, 4)).toBeUndefined()
  })

  it('weights intervals and averages the slowest 1% instead of the per-row lows', () => {
    const a = sample(1)
    const b = { ...sample(2), frame_us: '50000|150000' }
    const values = stats([a, b])
    expect(values.low).toBe(10)
    expect(values.fps).toBe(85)
    expect(values.slow).toBe(2)
    expect(stats([b]).low).toBeNull()
  })

  it('breaks rolling windows on missing data, PID reuse, mode changes and gaps', () => {
    const a = sample(1)
    const b = sample(2)
    expect(rolling([a, b], 1).count).toBe(200)
    for (const prev of [{ ...a, foreground_creation: '777' }, { ...a, frame_state: 'lost' }, sample(1, '1')])
      expect(rolling([prev, b], 1).count).toBe(100)
    expect(rolling([a, sample(5)], 1).count).toBe(100)
  })

  it('accepts an old recording without treating a missing stream as zero', () => {
    const old = { shiftapp_utc: sample(1).shiftapp_utc, game: '1' }
    expect(archive({ start: 0, count: 1, files: [], file: null, marks: [], rows: [old] })).toBe(true)
    expect(peak(old)).toBeNull()
    expect(stats([{ ...sample(1), frame_us: '0|NaN' }]).fps).toBeNull()
  })

  it('matches a multi-second stall with load inside that interval', () => {
    const first = { ...sample(1), cpu_pct: '98', branches: '111~rustc.exe #55~71~80~~pid', docker: 'aaaaaaaaaaaa~db~app~12~33~0' }
    const last = { ...sample(3), frame_peak_ms: '2200' }
    const hit = coincident([first, sample(2), last], 2)
    expect(hit?.cpu).toBe(98)
    expect(hit?.process?.title).toBe('rustc.exe #55')
    expect(hit?.docker?.title).toContain('db')
    expect(hit?.ended).toBe('1970-01-01T00:00:02.975Z')
    expect(coincident([first], 0)).toBeUndefined()
  })

  it('compares equal windows in either direction for one application', () => {
    const rows = Array.from({ length: 7 }, (_, i) => sample(i, i < 3 ? '1' : '0'))
    expect(contrast(rows, 4)).toMatchObject({ n: 3, toGame: false })
    rows[3]!.foreground_pid = '2'
    expect(contrast(rows, 4)).toBeUndefined()
  })
})
