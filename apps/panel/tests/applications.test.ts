import { describe, expect, it } from 'vitest'
import { rows, update, validApps, validList } from '../src/applications'
import { consumers } from '../src/outside'

const code = 'C:\\Tools\\Code.exe'
const other = 'D:\\Apps\\Code.exe'
const live = [code, other].map(path => ({ path, cpu: 2.4, ram: 1024, count: 1, eco: true }))

describe('правила приложений', () => {
  it('отличает две установки и удаляет только одно правило', () => {
    const one = update([], code, 'low')
    const both = update(one, other, 'eco')
    expect(update(both, other, 'off')).toEqual(one)
    expect(rows(live, both, []).map(r => r.mode)).toEqual(['low', 'eco'])
    expect(rows(live, update(both, code, 'eco'), []).map(r => r.path)).toEqual([code, other])
  })
  it('показывает закрытые программы и защищает игры по полному пути', () => {
    const list = rows(live.slice(1), update([], code, 'eco'), [other.toLowerCase()])
    expect(list[0]?.protected).toBe(true)
    expect(list[1]?.live).toBeUndefined()
    expect(list[1]?.mode).toBe('eco')
  })
  it('отвергает неверные метрики и команды', () => {
    expect(validList(live)).toBe(true)
    expect(validList([{ ...live[0], count: -1 }])).toBe(false)
    const state = { rules: update([], code, 'low'), applied: { [code]: 2 }, pending: 2 }
    expect(validApps(state)).toBe(true)
    expect(validApps({ ...state, rules: [{ path: code, mode: 'stop' }] })).toBe(false)
    expect(validApps({ ...state, rules: [{ path: 'Code.exe', mode: 'eco' }] })).toBe(false)
    expect(validApps({ ...state, applied: { [code]: -2 } })).toBe(false)
  })
  it('ведёт из диагностики к поиску без автоматического выбора', () => {
    for (const reason of ['desktop', 'app_changed', 'eco_changed']) {
      expect(consumers({ outside: `77~Code.exe~~2~1024~${  reason  }~0` }).items[0]?.source).toBe('apps')
    }
  })
})
