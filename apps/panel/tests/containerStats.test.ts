import type { Container, ContainerStats } from '../src/client'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { getContainerStats } from '../src/client'
import { orderBy, summarize, withRecent } from '../src/containerStats'

const a: Container = {
  id: 'a'.repeat(64), name: 'first', started: 'today', running: true, paused: false, quota: 0, period: 0, nano: 0,
}
const b = { ...a, name: 'second', id: 'b'.repeat(64) }
const stats: ContainerStats = {
  processors: 16, wsl_cpu: 240, wsl_ram: 5e9,
  items: [
    { id: a.id, started: a.started, cpu: 120, ram: 1e9 },
    { id: b.id, started: b.started, cpu: 0, ram: 2e9 },
  ],
}

describe('container metrics', () => {
  it('keeps measured zero and displays a total only for complete metrics', () => {
    const all = summarize([a, b], stats)
    expect(all.cpu).toBe(120)
    expect(all.ram).toBe(3e9)
    expect(all.data.get(b.id)?.cpu).toBe(0)
    const partial = summarize([a, b], { ...stats, items: stats.items.map(item => ({ ...item, cpu: null })) })
    expect(partial.cpu).toBeNull()
    expect(partial.ram).toBe(3e9)
    expect(partial.incomplete).toBe(true)
    expect(summarize([a, b]).cpu).toBeNull()
  })
  it('marks cached rows, never counts them and never crosses a restart', () => {
    const data = withRecent([a, b], undefined, [stats])
    expect(data.cpu).toBeNull()
    expect(data.ram).toBeNull()
    expect(data.data.get(a.id)).toEqual({ cpu: 120, ram: 1e9, stale: true })
    const partial = withRecent([a, b], { ...stats, items: stats.items.map(s => ({ ...s, cpu: null, ram: 0 })) }, [stats])
    expect(partial.data.get(b.id)).toMatchObject({ cpu: 0, ram: 0, stale: true })
    expect(partial.cpu).toBeNull()
    expect(partial.ram).toBe(0)
    expect(withRecent([{ ...a, started: 'new' }], undefined, [stats]).stale).toBe(false)
    expect(withRecent([a], undefined, []).data.get(a.id)?.cpu).toBeNull()
  })
  it('rejects stale readings and excludes stopped containers', () => {
    const fresh = { ...a, started: 'tomorrow' }
    const readings = summarize([fresh, { ...b, running: false }], stats)
    expect(readings.data.get(a.id)?.ram).toBeNull()
    expect(readings.data.has(b.id)).toBe(false)
    expect(readings.ram).toBeNull()
  })
  it('sorts measured values before unknown values in either direction', () => {
    const list = [
      { c: a, cpu: null, ram: null }, { c: b, cpu: 0, ram: 90 }, { c: a, cpu: 34, ram: 20 },
    ]
    expect(list.sort(orderBy('cpu', false)).map(s => s.cpu)).toEqual([34, 0, null])
    expect(list.sort(orderBy('cpu', true)).map(s => s.cpu)).toEqual([0, 34, null])
    expect(list.sort(orderBy('ram', false)).map(s => s.ram)).toEqual([90, 20, null])
    expect(list.sort(orderBy('name', false))[0]?.c).toBe(b)
  })
  afterEach(() => vi.unstubAllGlobals())
  it('accepts multi-core percentages and rejects malformed samples', async () => {
    const invoke = vi.fn().mockResolvedValueOnce(stats)
    vi.stubGlobal('window', { __TAURI__: { core: { invoke } } })
    expect(await getContainerStats()).toEqual(stats)
    expect(invoke).toHaveBeenCalledWith('panel', { request: { kind: 'containerstats' } })
    for (const response of [
      { ...stats, items: [...stats.items, ...stats.items] },
      { ...stats, items: [{ ...stats.items[0], ram: -1 }] },
      { ...stats, items: [{ ...stats.items[0], id: 'invalid' }] },
      { ...stats, wsl_cpu: Number.NaN },
      { ...stats, processors: 0 },
    ]) {
      invoke.mockResolvedValueOnce(response)
      await expect(getContainerStats()).rejects.toThrow('ответ ядра')
    }
  })
})
