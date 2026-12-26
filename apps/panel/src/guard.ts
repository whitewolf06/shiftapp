export const causes = { cpu: 'CPU', ram: 'ОЗУ', disk: 'Диск C:', combined: 'Несколько признаков', manual: 'Ручной сброс' }
export const outcomes = { active: 'Идёт', reported: 'Отмечено', recovered: 'Нагрузка снизилась', interrupted: 'Прервано', sensor_lost: 'Нет показаний', released: 'Ограничение снято', escalated: 'Защита усилена' }
export const stages = { watch: 'Новые запуски отложены', pending: 'Ждём решения', skipped: 'Без лимита CPU', gentle: 'До 10% CPU на группу', limited: 'До 5% CPU на группу' }
export interface Protection {
  mode: 'auto' | 'ask' | 'off'
  telemetry: boolean
  hotkey: boolean
}
export type ProtectionAction = { kind: 'protection', settings: Protection } | { kind: 'relieve' } | { kind: 'releaseload', at_ms: number }
export function isMode(x: unknown): x is Protection['mode'] {
  return x === 'auto' || x === 'ask' || x === 'off'
}
type Cause = keyof typeof causes
export interface Reading {
  lag_ms?: number | null
  cpu: number | null
  free_mib: number | null
  disk: null | { busy: number, queue: number, read_ms: number | null, write_ms: number | null }
}

export interface Incident {
  stage?: keyof typeof stages
  signals?: boolean[]
  points?: number
  feedback?: { signals: boolean[], sustained_cpu: boolean, cpu_target: number | null }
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
  settings?: Protection
  key_registered?: boolean
  stage?: keyof typeof stages | null
  active: Cause | null
  sample: Reading
  incidents: Incident[]
  log_error: boolean
}

const size = (n: unknown) => typeof n === 'number' && Number.isFinite(n) && n >= 0
const count = (n: unknown) => size(n) && Number.isSafeInteger(n)
export const timestamp = (n: number) => count(n) && n <= 8.64e15
const percent = (n: number) => count(n) && n <= 100
const cause = (s: unknown) => typeof s === 'string' && Object.hasOwn(causes, s)

function reading(s: Reading) {
  if (!s || (s.lag_ms != null && !count(s.lag_ms)) || (s.cpu !== null && !percent(s.cpu)) || (s.free_mib !== null && !count(s.free_mib)))
    return false
  const d = s.disk
  return d === null || (!!d && percent(d.busy) && size(d.queue) && [d.read_ms, d.write_ms].every(n => n === null || size(n)))
}

export interface Point { at_ms: number, sample: Reading }
export function validTrace(x: unknown): x is Point[] {
  return Array.isArray(x) && x.length <= 13 && x.every(p => !!p && timestamp(p.at_ms) && reading(p.sample))
}
function validFeedback(value: Incident['feedback']) {
  if (value === undefined)
    return true
  return !!value && Array.isArray(value.signals) && value.signals.length === 4
    && value.signals.every(signal => typeof signal === 'boolean') && typeof value.sustained_cpu === 'boolean'
    && (value.cpu_target === null || (value.sustained_cpu && Number.isInteger(value.cpu_target) && value.cpu_target >= 70 && value.cpu_target <= 100))
}
function validStage(x: unknown) {
  return typeof x === 'string' && Object.hasOwn(stages, x)
}
export function validGuard(value: unknown): value is Guard {
  const g = value as Guard
  return !!g && typeof g.log_error === 'boolean' && (g.active === null || cause(g.active)) && reading(g.sample)
    && (g.stage == null || validStage(g.stage))
    && (g.settings === undefined || (!!g.settings && isMode(g.settings.mode) && typeof g.settings.hotkey === 'boolean'
      && typeof g.settings.telemetry === 'boolean' && typeof g.key_registered === 'boolean'))
    && Array.isArray(g.incidents) && g.incidents.length <= 32 && g.incidents.every(e => !!e && timestamp(e.at_ms)
      && (e.stage === undefined || validStage(e.stage))
      && (e.points === undefined || (count(e.points) && e.points <= 13))
      && (e.signals === undefined || (Array.isArray(e.signals) && e.signals.length === 4 && e.signals.every(x => typeof x === 'boolean')))
      && validFeedback(e.feedback)
      && (e.end_ms === null || timestamp(e.end_ms)) && typeof e.game === 'boolean' && cause(e.cause)
      && typeof e.outcome === 'string' && Object.hasOwn(outcomes, e.outcome)
      && count(e.limited) && count(e.failed) && reading(e.sample))
}
