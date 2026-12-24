import type { Row } from './history'
import { load, timestamp } from './history'
import { amount } from './selection'

export interface Source {
  id: string
  title: string
  detail: string
  cpu: number | null
  memory: number | null
  paused?: boolean
}

export interface Frame {
  at: number
  sources: Source[]
  note?: string
}

export function mib(text?: string) {
  const n = Number(text)
  return text?.trim() && Number.isSafeInteger(n) && n >= 0 ? n : null
}

export function memory(n: number | null) {
  if (n === null)
    return '—'
  return n >= 1024 ? `${amount(n / 1024)} ГиБ` : `${amount(n)} МиБ`
}

function branches(row: Row): Frame {
  const sources: Source[] = []
  for (const item of row.branches?.split('|').slice(0, 3) ?? []) {
    const [stamp, route, cpu, bytes, , root] = item.split('~')
    if (!route || !stamp)
      continue
    const last = route.split(' → ').at(-1)!
    const project = [...route.matchAll(/\[([^\]]+)\]/g)].at(-1)?.[1]
    const exe = last.split(' #')[0]!
    sources.push({
      id: root || `${stamp}:${last}`,
      title: project ? `${project} · ${exe}` : last,
      detail: route,
      cpu: load(cpu),
      memory: mib(bytes),
    })
  }
  return { at: timestamp(row), sources }
}

function containers(row: Row): Frame {
  const cell = row.docker
  const at = mib(row.docker_elapsed_ms) ?? timestamp(row)
  if (!cell || cell === 'unavailable' || at > timestamp(row))
    return { at, sources: [], note: 'Docker не ответил на запрос.' }
  if (cell === 'empty')
    return { at, sources: [], note: 'В этот момент работающих контейнеров не было.' }

  const sources: Source[] = []
  for (const item of cell.split('|').slice(0, 256)) {
    const [id, name, project, cpu, bytes, paused] = item.split('~')
    if (!id || !/^[a-f0-9]{12}$/i.test(id) || !name || (paused !== '0' && paused !== '1'))
      continue
    const service = project && name.startsWith(`${project}-`) ? name.slice(project.length + 1) : name
    sources.push({
      id,
      title: project ? `${project} · ${service}` : name,
      detail: `${name} · ${id}`,
      cpu: load(cpu),
      memory: mib(bytes),
      paused: paused === '1',
    })
  }
  sources.sort((a, b) => (b.cpu ?? -1) - (a.cpu ?? -1) || (b.memory ?? 0) - (a.memory ?? 0))
  const note = cell.endsWith('partial') ? 'В журнал попала только часть контейнеров.' : undefined
  return { at, sources, note }
}

// A container reading belongs to the last completed poll. Retain it for the
// adjacent system sample, but never across mode changes or a gap in capture.
const decoded = new WeakMap<Row, Frame>()
export function frames(rows: Row[], docker: boolean) {
  let last: Frame | undefined
  return rows.map((row, i) => {
    const before = rows[i - 1]
    if (before && (before.game !== row.game || timestamp(row) - timestamp(before) > 2500))
      last = undefined
    if (!docker)
      return branches(row)
    if (row.docker) {
      last = decoded.get(row) ?? containers(row)
      decoded.set(row, last)
    }
    if (!last || timestamp(row) - last.at > 3200)
      return { at: timestamp(row), sources: [], note: 'На этот момент нет замера Docker.' }
    return last
  })
}

export function sourceCurve(frames: Frame[], id: string, docker: boolean) {
  return frames.flatMap((frame, i) => {
    if (docker && frame === frames[i - 1])
      return []
    const cpu = frame.sources.find(s => s.id === id)?.cpu ?? null
    return [{ at: frame.at, value: cpu }]
  })
}
