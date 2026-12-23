import { describe, expect, it } from 'vitest'
import { heavy, iconMap, rows, update, validApps, validList, visibleRows } from '../src/applications'
import { consumers } from '../src/outside'

const code = 'C:\\Tools\\Code.exe'
const other = 'D:\\Apps\\Code.exe'
const live = [code, other].map(path => ({ path, cpu: 2.4, ram: 1024, count: 1, eco: true }))

describe('правила приложений', () => {
  it('принимает локальные PNG только для полных путей и различает одноимённые программы', () => {
    const png = 'data:image/png;base64,YWJj'
    expect(iconMap({ [code]: png, [other]: 'https://example.org/logo.png', 'Code.exe': png })).toEqual(new Map([[code, png]]))
    expect(iconMap({ [code]: 'data:image/svg+xml;base64,YWJj' }).size).toBe(0)
    expect(iconMap(null).size).toBe(0)
  })

  it('сравнивает общую нагрузку с порогами и убирает игры из тяжёлых', () => {
    const app = { path: 'C:\\Tools\\Blender.exe', cpu: 2, count: 8, ram: 0, eco: true }
    const atThreshold = { ...app, cpu: 0.1, ram: 512 * 1024 * 1024 }
    expect(rows([app], [], []).some(heavy)).toBe(true)
    expect(rows([atThreshold], [], []).some(heavy)).toBe(true)
    expect(rows([{ ...atThreshold, cpu: 1.99, ram: atThreshold.ram - 1 }], [], []).some(heavy)).toBe(false)
    expect(rows([app], [], [app.path.toLowerCase()]).some(heavy)).toBe(false)
  })
  it('показывает лёгкие приложения по запросу, а закрытые остаются в правилах', () => {
    const items = rows([{ ...live[0]!, cpu: 0.2 }], update([], other, 'low'), [])
    expect(visibleRows(items, 'heavy', '')).toHaveLength(0)
    expect(visibleRows(items, 'heavy', ' code.exe ')).toHaveLength(2)
    expect(visibleRows(items, 'running', '').map(v => v.path)).toEqual([code])
    expect(visibleRows(items, 'saved', '').map(v => v.path)).toEqual([other])
    expect(visibleRows(items, 'saved', 'Tools')).toHaveLength(0)
  })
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
