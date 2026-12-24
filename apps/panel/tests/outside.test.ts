import type { Row } from '../src/history'
import { describe, expect, it } from 'vitest'
import { consumers, fromHistory } from '../src/outside'

const process = '71~node.exe~проект~4.60~432~node_except~1'
const container = '0123456789ab~api~stack~7.00~101~late~0'
const row = (at: number, game = '1'): Row => ({ elapsed_ms: String(at), shiftapp_utc: '', game, outside: process })

describe('нагрузка вне игровой группы', () => {
  it('сортирует по CPU и различает запуски и исключения', () => {
    const { items, notes } = consumers({ outside: process, outside_docker: container })
    expect(notes).toEqual([])
    expect(items[0]).toMatchObject({ id: '0123456789ab', cpu: 7, source: 'docker', reason: 'Запущен после перехода в «Игру»' })
    expect(items[1]).toMatchObject({ project: 'проект', build: true, ram: 432, source: 'projects', reason: 'Исключение из правила Node.js' })
  })

  it('не предлагает менять активное окно или системные службы', () => {
    for (const reason of ['system', 'foreground', 'wsl', 'unknown']) {
      const { items } = consumers({ outside: process.replace('node_except', reason) })
      expect(items[0]?.source).toBeNull()
    }
  })

  it('различает пустой и неполный замер, отбрасывает некорректные значения', () => {
    expect(consumers({ outside: 'empty', outside_docker: 'empty' })).toEqual({ items: [], notes: [] })
    for (const bad of ['constructor', 'node_except~1', '<script>']) {
      const result = consumers({ outside: process.replace('node_except', bad), outside_docker: 'unavailable' })
      expect(result.items).toEqual([])
      expect(result.notes).toHaveLength(2)
    }
    const result = consumers({ outside: process.replace('4.60', '101'), outside_docker: `${container  }|partial` })
    expect(result.items).toHaveLength(1)
    expect(result.notes).toHaveLength(2)
  })

  it('не подставляет сегодняшние правила в старую запись', () => {
    expect(fromHistory([{ ...row(0), outside: undefined }], 0)).toBeUndefined()
    expect(fromHistory([row(0, '0')], 0)).toBeUndefined()
  })

  it('сохраняет последний замер Docker до четырёх секунд только в пределах текущего режима', () => {
    const start = { ...row(0), outside_docker: container }
    expect(fromHistory([start, row(4000)], 1)?.outside_docker).toBe(container)
    expect(fromHistory([start, row(4001)], 1)?.outside_docker).toBeUndefined()
    expect(fromHistory([start, row(1, '0'), row(2)], 2)?.outside_docker).toBeUndefined()
    expect(fromHistory([row(0), start], 0)?.outside_docker).toBeUndefined()
  })
})
