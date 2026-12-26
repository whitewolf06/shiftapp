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
  priority: 'Ждёт другая заявка из очереди',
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
const phases = ['waiting', 'ready', 'running', 'done', 'failed', 'cancelled', 'expired'] as const
export interface PriorityJob {
  id: string
  project: string
  job: string
  phase: typeof phases[number]
  reason: string
  // First queue versions only returned build metadata.
  operation?: 'build' | 'test'
  requested_at_ms?: number
  managed?: boolean
  limited?: boolean
  workers?: number
  ram_mib?: number
}
function validPriorityJob(row: PriorityJob) {
  return !!row && typeof row === 'object' && typeof row.id === 'string' && /^[0-9a-f]{32}$/.test(row.id)
    && [row.project, row.job, row.reason].every(s => typeof s === 'string' && s.length > 0 && s.length <= 64)
    && phases.includes(row.phase)
    && (row.operation === undefined || row.operation === 'build' || row.operation === 'test')
    && (row.requested_at_ms === undefined || timestamp(row.requested_at_ms))
    && [row.managed, row.limited].every(v => v === undefined || typeof v === 'boolean')
    && (row.workers === undefined || (Number.isSafeInteger(row.workers) && row.workers >= 1 && row.workers <= 256))
    && (row.ram_mib === undefined || (Number.isSafeInteger(row.ram_mib) && row.ram_mib >= 1 && row.ram_mib <= 1048576))
}
export interface AgentState extends AgentSettings {
  priority?: PriorityJob[]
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
    && (s.priority === undefined || (Array.isArray(s.priority) && s.priority.length <= 16 && s.priority.every(validPriorityJob)))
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
    return 'Если скилла shiftapp нет, установи один раз через get_skill. Тяжёлые запуски согласуй со мной. Для согласованной очереди используй локальный --queue-test или --queue-build без отдельного резерва. В фоне --queue-test --background подтверждает только приём заявки. В остальных случаях вызови request_resources один раз. При defer отложи работу. С ticket запускай через runner --run, соблюдай лимит и освободи резерв через release_resources после завершения. Не опрашивай MCP в цикле.'
  if (format === 'codex')
    return ['[mcp_servers.shiftapp]', `command = ${JSON.stringify(command)}`, 'args = ["--ensure-skill"]'].join('\n')
  return JSON.stringify({ mcpServers: { shiftapp: { command, args: [] } } }, null, 2)
}
