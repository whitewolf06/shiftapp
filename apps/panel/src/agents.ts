import type { Guard } from './guard'
import { timestamp, validGuard } from './guard'

export const localDateTime = new Intl.DateTimeFormat('ru-RU', { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit', second: '2-digit' })

export const operations = {
  check: 'Быстрая проверка',
  test: 'Тесты',
  build: 'Сборка',
  docker_build: 'Сборка образа',
  docker_start: 'Запуск контейнеров',
}
export const reasons = {
  cpu: 'Высокая загрузка CPU',
  ram: 'Мало свободной памяти',
  capacity: 'Все места заняты',
  overload: 'Защита от перегрузки',
  unavailable: 'Нет замера нагрузки',
  game: 'Включена «Игра»',
  fits: 'Ресурсов достаточно',
}

export type LogLevel = 'off' | 'brief' | 'detailed'
export interface AgentSettings {
  enabled: boolean
  log: LogLevel
}

export interface AgentJob {
  requested_at_ms?: number
  managed?: boolean
  limited?: boolean
  job: string
  agent: string
  project: string
  operation: keyof typeof operations
  reason: keyof typeof reasons
  decision: 'allow' | 'limit' | 'defer'
  workers: number
  ram_mib: number
  lease_seconds: number
}
export interface AgentState extends AgentSettings {
  work_cpu_target?: number
  guard?: Guard
  log_error: boolean
  rows: AgentJob[]
  executable: string | null
}
export function validAgents(x: unknown): x is AgentState {
  if (!x || typeof x !== 'object')
    return false
  const s = x as Partial<AgentState>
  return typeof s.enabled === 'boolean' && typeof s.log_error === 'boolean'
    && (s.work_cpu_target === undefined || (Number.isInteger(s.work_cpu_target) && s.work_cpu_target >= 70 && s.work_cpu_target <= 100))
    && (s.guard === undefined || validGuard(s.guard))
    && (s.executable === null || typeof s.executable === 'string')
    && (s.log === 'off' || s.log === 'brief' || s.log === 'detailed')
    && Array.isArray(s.rows) && s.rows.length <= 64 && s.rows.every(row =>
      !!row && typeof row === 'object' && [row.job, row.project, row.agent].every(v => typeof v === 'string' && v.length > 0 && v.length <= 64)
      && [row.managed, row.limited].every(v => v === undefined || typeof v === 'boolean')
      && (row.requested_at_ms === undefined || timestamp(row.requested_at_ms))
      && typeof row.operation === 'string' && Object.hasOwn(operations, row.operation)
      && typeof row.reason === 'string' && Object.hasOwn(reasons, row.reason)
      && ['allow', 'limit', 'defer'].includes(row.decision)
      && [row.ram_mib, row.workers, row.lease_seconds].every(v => Number.isSafeInteger(v) && v >= 0)
      && row.workers <= 256 && row.lease_seconds <= 1800 && row.ram_mib <= 1048576)
}

export function connection(format: string, command: string) {
  if (format === 'rule')
    return 'Перед тяжёлой сборкой, тестами или запуском Docker используй ShiftApp. Если скилла shiftapp ещё нет, получи его через get_skill и установи один раз для всех проектов. Сразу вызывай request_resources. При limit соблюдай число воркеров, при defer отложи запуск. Если получен ticket, запускай сборку или тест один раз через runner --run <ticket> -- <программа> <аргументы>. При отказе не обходи защиту. Всегда вызывай release_resources после завершения. При правках кода запросы не нужны. Не опрашивай сервер в цикле.'
  if (format === 'codex')
    return ['[mcp_servers.shiftapp]', `command = ${JSON.stringify(command)}`, 'args = ["--ensure-skill"]'].join('\n')
  return JSON.stringify({ mcpServers: { shiftapp: { command, args: [] } } }, null, 2)
}
