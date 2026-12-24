import type { Incident, Row } from './history'
import { mib } from './diagnosticSources'
import { load, timestamp } from './history'
import { amount, percent } from './selection'

export const metrics = { cpu: 'CPU', gpu: 'GPU', disk: 'Диск C:', ram: 'ОЗУ', vram: 'Видеопамять', group: 'Группа' }
export type Metric = keyof typeof metrics
export function reading(row: Row, key: Metric) {
  if (key === 'disk')
    return load(row.disk_c_busy_pct)
  if (key === 'ram' || key === 'vram') {
    const n = mib(key === 'ram' ? row.ram_available_mib : row.vram_used_mib)
    const total = mib(key === 'ram' ? row.ram_total_mib : row.vram_total_mib)
    return total && n !== null && n <= total ? (key === 'ram' ? total - n : n) * 100 / total : null
  }
  return load(row[key === 'group' ? 'group_cpu_pct' : key === 'cpu' ? 'cpu_pct' : 'gpu_pct'])
}

const clock = new Intl.DateTimeFormat('ru-RU', { hour: '2-digit', minute: '2-digit', second: '2-digit' })
export function time(utc: string, fine = false) {
  const date = new Date(utc)
  return clock.format(date) + (fine ? `,${Math.floor(date.getMilliseconds() / 100)}` : '')
}

export function incidentTitle(e: Incident) {
  switch (e.kind) {
    case 'frame': return `Длинный кадр · ${amount(e.value ?? 0)} мс`
    case 'mark': return 'Метка зависания'
    case 'game': return 'Включена «Игра»'
    case 'work': return 'Возврат к работе'
    case 'gap': return `Без замеров ${amount(e.value ?? 0)} с`
    case 'growth': return 'Память процесса'
    case 'disk_latency': return `Задержка C: · ${e.value === null ? '—' : `${amount(e.value)} мс`}`
    default: return `${metrics[e.kind]} ${percent(e.value)}`
  }
}

export function axis(rows: Row[]) {
  const times = rows.map(timestamp)
  const from = times[0] ?? 0
  const duration = Math.max(1, (times.at(-1) ?? from) - from)
  const x = (at: number) => Math.min(100, Math.max(0, (at - from) / duration * 100))
  function nearest(ratio: number) {
    const at = from + duration * ratio
    return times.reduce((best, t, i) => Math.abs(t - at) < Math.abs(times[best]! - at) ? i : best, 0)
  }
  const games: { left: number, right: number }[] = []
  for (const [i, sample] of rows.entries()) {
    if (sample.game !== '1')
      continue
    if (rows[i - 1]?.game !== '1')
      games.push({ left: x(times[i]!), right: 100 })
    games.at(-1)!.right = times[i + 1] === undefined ? 100 : x(times[i + 1]!)
  }
  return { times, duration, x, nearest, games }
}

export function curve(points: { at: number, value: number | null }[], x: (at: number) => number, gap = 2500) {
  const runs: { x: number, y: number }[][] = []
  let previous: number | undefined
  for (const { at, value } of points) {
    if (value === null) {
      previous = undefined
      continue
    }
    if (previous === undefined || at - previous > gap || at < previous)
      runs.push([])
    runs.at(-1)!.push({ x: x(at), y: 100 - value })
    previous = at
  }
  const lines: string[] = []
  const areas: string[] = []
  const dots: { x: number, y: number }[] = []
  for (const run of runs) {
    if (run.length === 1) {
      dots.push(run[0]!)
      continue
    }
    const line = `M${run.map(p => `${p.x.toFixed(3)} ${p.y.toFixed(2)}`).join('L')}`
    lines.push(line)
    areas.push(`${line} L${run.at(-1)!.x} 100 L${run[0]!.x} 100Z`)
  }
  return { line: lines.join(''), area: areas.join(''), dots }
}
