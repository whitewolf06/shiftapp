import type { Container, DockerItem } from '../src/client'
import { describe, expect, it } from 'vitest'
import { available, bounds, matches, problem, samePlan, suggested, toChoice, toItem } from '../src/docker'

const base: Container = {
  id: 'a'.repeat(64), started: '2026-12-16T00:00:00Z', name: 'api', running: true,
  paused: false, nano: 0, period: 0, quota: 0,
}
const item: DockerItem = { id: base.id, started: base.started, mode: 'cpu', milli: 500 }

describe('docker selection', () => {
  it('does not apply a previous selection to a new instance or a paused container', () => {
    expect(available({ ...base, paused: true })).toBe(false)
    expect(available({ ...base, running: false })).toBe(false)
    expect(matches({ ...base, started: 'new' }, toChoice(item))).toBe(false)
    expect(samePlan([item], [{ ...item, started: 'new' }])).toBe(false)
  })
  it('requires a strict decrease in the existing limit', () => {
    expect(bounds(base)).toEqual({ min: 100, max: 16_000 })
    expect(bounds({ ...base, quota: -1 })).toEqual({ min: 100, max: 16_000 })
    expect(bounds({ ...base, quota: -2 })).toBeNull()
    expect(bounds({ ...base, quota: 999 })).toBeNull()
    expect(suggested(base)).toBe('0,5')
    expect(suggested({ ...base, nano: 500_000_000 })).toBe('0,25')
    expect(bounds({ ...base, nano: 100_000_000 })).toBeNull()
    expect(bounds({ ...base, nano: 100_000_001 })).toEqual({ min: 100, max: 100 })
    expect(bounds({ ...base, quota: 25_000 })).toEqual({ min: 100, max: 249 })
    expect(bounds({ ...base, period: 5000, quota: 2000 })).toEqual({ min: 200, max: 399 })
    expect(bounds({ ...base, period: 999 })).toBeNull()
    expect(bounds({ ...base, period: 1_000_001 })).toBeNull()
    expect(bounds({ ...base, period: 100_000, nano: 1e9 })).toBeNull()
  })
  it('accepts Russian and dot decimals, with at most three digits after the separator', () => {
    const choice = toChoice(item)
    for (const cpu of ['0.5', '0,5', '0.500', ',5']) {
      expect(toItem({ ...choice, cpu })).toEqual(item)
    }
    for (const cpu of ['0.099', '-1', '', '1e1', '0,1234', '16.001', 'Infinity']) {
      expect(problem(base, { ...choice, cpu })).not.toBe('')
    }
    expect(toItem({ ...choice, mode: 'pause' }).milli).toBe(0)
  })
})
