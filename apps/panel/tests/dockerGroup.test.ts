import type { Container } from '../src/client'
import type { Choice } from '../src/docker'
import { describe, expect, it } from 'vitest'
import { problem, toItem } from '../src/docker'
import { groupPlan } from '../src/dockerGroup'

function container(key: number, settings: Partial<Container> = {}): Container {
  return {
    id: key.toString(16).padStart(64, '0'), started: 'run', name: `app-${key}`,
    running: true, paused: false, nano: 0, quota: 0, period: 0, ...settings,
  }
}

function choice(key: number): Choice {
  return { id: container(key).id, started: 'run', mode: 'pause', cpu: '' }
}

function list(count: number) {
  return Array.from({ length: count }, (_, i) => container(i))
}

describe('docker group plan', () => {
  it('only pauses available visible rows and keeps independent copies of other choices', () => {
    const rows = [container(2), container(1), container(3, { paused: true }),
      container(4, { running: false }), container(5, { started: '' })]
    const draft = [choice(9), { ...choice(1), mode: 'cpu' as const, cpu: '0,4' }, choice(3)]
    const plan = groupPlan(rows, draft, 'pause', 'ignored')
    expect(plan).toMatchObject({ error: '', count: 2, skipped: 3, sum: 0, min: 0 })
    expect(plan.choices).toEqual([choice(9), choice(1), choice(2)])
    expect(plan.choices[0]).not.toBe(draft[0])
    expect(draft[1]?.mode).toBe('cpu')
  })

  it('keeps the draft intact when there is nothing to do or the run has changed', () => {
    const draft = [choice(1)]
    for (const rows of [[], [container(1, { started: 'new' })], [container(1, { paused: true })],
      [container(1), container(1)]]) {
      const plan = groupPlan(rows, draft, 'pause', '')
      expect(plan.error).toBeTruthy()
      expect(plan.choices).toEqual(draft)
      expect(plan.choices[0]).not.toBe(draft[0])
    }
  })

  it('spreads milli-CPU remainders deterministically despite table sorting', () => {
    const rows = list(3)
    const plan = groupPlan(rows, [], 'cpu', '1,001')
    expect(plan).toMatchObject({ error: '', sum: 1.001, min: 0.3, count: 3 })
    expect(plan.choices.map(c => toItem(c).milli)).toEqual([334, 334, 333])
    expect(groupPlan([...rows].reverse(), [], 'cpu', '1.001')).toEqual(plan)
  })

  it('subtracts existing tight caps and shares the rest without changing other selections', () => {
    const rows = [container(0, { nano: 100_000_000 }), container(1, { quota: 12500, period: 50_000 }),
      container(2), container(3, { nano: 1e9 })]
    const plan = groupPlan(rows, [choice(0), choice(1), choice(9)], 'cpu', '1.5')
    expect(plan).toMatchObject({ count: 2, unchanged: 2, sum: 1.5, min: 0.4, error: '' })
    expect(plan.choices[0]).toEqual(choice(9))
    expect(plan.choices.slice(1).map(c => toItem(c).milli)).toEqual([575, 575])
    expect(groupPlan(rows.slice(0, 2), [choice(1)], 'cpu', ',5'))
      .toMatchObject({ error: '', choices: [], unchanged: 2, sum: 0.35 })
  })

  it('respects per-period floors and accounts for fractional existing limits conservatively', () => {
    const rows = [container(1, { period: 2000 }), container(2, { nano: 71_300_000 }), container(3)]
    const plan = groupPlan(rows, [], 'cpu', '0.72')
    expect(plan).toMatchObject({ min: 0.672, sum: 0.72, unchanged: 1, error: '' })
    expect(plan.choices.map(c => toItem(c).milli)).toEqual([500, 148])
    expect(groupPlan(rows, [], 'cpu', '0.671').error).toContain('0,672')
  })

  it('rejects invalid inputs and incompatible quotas without pausing any container', () => {
    for (const text of ['', '0', '-1', '0.0001', '1e3', 'NaN', 'Infinity', '1024.001', '2.3.4']) {
      const plan = groupPlan(list(2), [choice(9)], 'cpu', text)
      expect(plan.error).toBeTruthy()
      expect(plan.choices).toEqual([choice(9)])
    }
    for (const bad of [{ nano: -1 }, { quota: 999 }, { quota: -2 }, { nano: 1e9, quota: 1000 },
      { period: 50 }, { period: 1_000_001 }]) {
      const plan = groupPlan([container(1, bad)], [], 'cpu', '1')
      expect(plan.error).toBeTruthy()
      expect(plan.choices).toEqual([])
    }
  })

  it('counts other selections toward the 64-command maximum and never silently truncates', () => {
    expect(groupPlan(list(64), [], 'cpu', '1024').choices).toHaveLength(64)
    for (const action of ['cpu', 'pause'] as const) {
      const plan = groupPlan(list(64), [choice(99)], action, '8')
      expect(plan.error).toContain('64')
      expect(plan.choices).toEqual([choice(99)])
    }
  })

  it('generates valid individual quotas across typical group sizes', () => {
    for (const n of [1, 2, 3, 5, 21, 64]) {
      const rows = list(n)
      const plan = groupPlan(rows, [], 'cpu', '8')
      expect(plan.error).toBe('')
      expect(plan.count).toBe(n)
      expect(plan.choices.reduce((sum, c) => sum + toItem(c).milli, 0)).toBe(8000)
      for (const [index, row] of rows.entries())
        expect(problem(row, plan.choices[index]!)).toBe('')
    }
  })
})
