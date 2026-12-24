import type { Member } from '../src/client'
import { describe, expect, it } from 'vitest'
import { match, memory, percent, processes, same, updateDraft } from '../src/selection'

const item = (pid: number, creation: string, eligible = true): Member => ({
  name: 'node.exe', pid, creation, parent_pid: 42, eligible, ports: [],
  cpu_percent: null, working_set: 0, private_bytes: null,
})

describe('project selection', () => {
  const before = item(24, '133000000000000000')
  const reused = item(24, '133000000000000001')
  const other = item(23, '133000000000000010')

  it('matches full identities even when FILETIME loses precision as a number', () => {
    expect(Number(before.creation)).toBe(Number(reused.creation))
    expect(match([before])(reused)).toBe(false)
    expect(same([other, before], [reused, other])).toBe(false)
    expect(same([other, before], [before, other])).toBe(true)
  })

  it('only saves eligible IDs and keeps unrelated selections', () => {
    const group = [before, item(25, '133000000000000022', false)]
    const existing = [other]
    const chosen = updateDraft(existing, group, true)
    expect(chosen).toEqual([other, { pid: 24, creation: before.creation }])
    expect(existing).toEqual([other])
    expect(updateDraft(chosen, group, true)).toEqual(chosen)
    expect(updateDraft(chosen, group, false)).toEqual(existing)
  })
})

describe('resource labels', () => {
  it('distinguishes a zero reading from one Windows did not supply', () => {
    expect(memory(null)).toBe('—')
    expect(percent(null)).toBe('—')
    expect(memory(0)).toBe('0 МБ')
    expect(percent(0)).toBe('0%')
    expect(memory(22_300_000_000)).toBe('22,3 ГБ')
  })

  it('uses the last two digits for Russian count forms', () => {
    expect([1, 2, 11, 21, 114].map(processes)).toEqual([
      '1 процесс', '2 процесса', '11 процессов', '21 процесс', '114 процессов',
    ])
  })
})
