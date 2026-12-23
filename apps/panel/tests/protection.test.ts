import { expect, it } from 'vitest'
import { validGuard, validTrace } from '../src/guard'

const sample = { cpu: 96, free_mib: 1800, lag_ms: 538, disk: null }
const settings = { mode: 'ask', hotkey: true, telemetry: true }
const row = {
  game: false, at_ms: 5000, end_ms: null, cause: 'combined', stage: 'pending', outcome: 'active',
  failed: 0, limited: 0, signals: [true, true, false, true], sample, points: 1,
}
const guard = { active: 'combined', sample, settings, key_registered: false, log_error: false, incidents: [row] }
it('distinguishes a key conflict from malformed protection settings', () => {
  expect(validGuard(guard)).toBe(true)
  for (const mode of ['off', 'ask', 'auto'])
    expect(validGuard({ ...guard, settings: { ...settings, mode } })).toBe(true)
  for (const patch of [{ mode: 'kill' }, { telemetry: 1 }, { hotkey: null }])
    expect(validGuard({ ...guard, settings: { ...settings, ...patch } })).toBe(false)
  for (const patch of [{ stage: 'constructor' }, { points: 14 }, { signals: [true, 1, false, false] }])
    expect(validGuard({ ...guard, incidents: [{ ...row, ...patch }] })).toBe(false)
})
it('validates all points, including missing sensors', () => {
  const point = { at_ms: 2, sample }
  expect(validTrace(Array.from({ length: 13 }, () => point))).toBe(true)
  expect(validTrace(Array.from({ length: 14 }, () => point))).toBe(false)
  expect(validTrace([{ ...point, sample: { ...sample, lag_ms: -1 } }])).toBe(false)
  expect(validTrace([{ ...point, sample: { ...sample, lag_ms: null } }])).toBe(true)
})
