export const causes = { cpu: 'CPU', ram: 'ОЗУ', disk: 'Диск C:' }
export const outcomes = { active: 'Идёт', recovered: 'Нагрузка снизилась', interrupted: 'Прервано', sensor_lost: 'Нет показаний' }
type Cause = keyof typeof causes
export interface Reading {
  cpu: number | null
  free_mib: number | null
  disk: null | { busy: number, queue: number, read_ms: number | null, write_ms: number | null }
}

interface Incident {
  at_ms: number
  end_ms: number | null
  cause: Cause
  game: boolean
  outcome: keyof typeof outcomes
  sample: Reading
  limited: number
  failed: number
}
export interface Guard {
  active: Cause | null
  sample: Reading
  incidents: Incident[]
  log_error: boolean
}

const size = (n: unknown) => typeof n === 'number' && Number.isFinite(n) && n >= 0
const count = (n: unknown) => size(n) && Number.isSafeInteger(n)
const timestamp = (n: number) => count(n) && n <= 8.64e15
const percent = (n: number) => count(n) && n <= 100
const cause = (s: unknown) => typeof s === 'string' && Object.hasOwn(causes, s)

function reading(s: Reading) {
  if (!s || (s.cpu !== null && !percent(s.cpu)) || (s.free_mib !== null && !count(s.free_mib)))
    return false
  const d = s.disk
  return d === null || (!!d && percent(d.busy) && size(d.queue) && [d.read_ms, d.write_ms].every(n => n === null || size(n)))
}

export function validGuard(value: unknown): value is Guard {
  const g = value as Guard
  return !!g && typeof g.log_error === 'boolean' && (g.active === null || cause(g.active)) && reading(g.sample)
    && Array.isArray(g.incidents) && g.incidents.length <= 32 && g.incidents.every(e => !!e && timestamp(e.at_ms)
      && (e.end_ms === null || timestamp(e.end_ms)) && typeof e.game === 'boolean' && cause(e.cause)
      && typeof e.outcome === 'string' && Object.hasOwn(outcomes, e.outcome)
      && count(e.limited) && count(e.failed) && reading(e.sample))
}
