import type { AgentJob, PriorityJob } from './agents'
import { reasons } from './agents'

export const stages = ['waiting', 'ready', 'running'] as const
type Stage = typeof stages[number]
export const labels = {
  waiting: 'В очереди',
  ready: 'Разрешено',
  running: 'Выполняется',
  done: 'Успешно',
  failed: 'Ошибка',
  expired: 'Срок истёк',
  cancelled: 'Отменено',
  deferred: 'Отложено',
  detached: 'Нет связи',
}

export interface RequestItem {
  key: string
  project: string
  job: string
  agent: string
  operation: AgentJob['operation']
  phase: keyof typeof labels
  at?: number
  workers?: number
  memory?: number
  lease?: number
  capped?: boolean
  detail: string
  cancelId?: string
}

function ordinary(row: AgentJob, index: number): RequestItem {
  const deferred = row.decision === 'defer'
  return {
    key: [row.agent, row.project, row.job, row.requested_at_ms, index].join('/'),
    project: row.project,
    job: row.job,
    agent: row.agent,
    operation: row.operation,
    phase: deferred ? 'deferred' : row.managed ? 'running' : 'ready',
    at: row.requested_at_ms,
    workers: row.workers,
    memory: row.ram_mib,
    lease: deferred ? undefined : Math.max(1, Math.ceil(row.lease_seconds / 60)),
    capped: row.decision === 'limit',
    detail: deferred ? reasons[row.reason] : row.limited ? 'Временно ограничен CPU' : '',
  }
}

function queued(row: PriorityJob): RequestItem {
  let detail = ''
  if (row.reason === 'detached') {
    detail = 'Связь отключена. Команда могла продолжить работу'
  }
  else if (row.reason === 'disabled') {
    detail = 'Подключение отключено'
  }
  else if (row.phase === 'waiting') {
    detail = row.reason === 'priority' ? 'Ждёт своей очереди' : Object.hasOwn(reasons, row.reason) ? reasons[row.reason as keyof typeof reasons] : 'Ждём ресурсы'
  }
  else if (row.phase === 'failed') {
    detail = row.reason === 'runner_gone' ? 'Связь с процессом потеряна' : 'Не удалось выполнить команду'
  }
  else if (row.limited) {
    detail = 'Временно ограничен CPU'
  }
  else if (row.phase === 'running' && row.managed === false) {
    detail = 'Запускается'
  }
  return {
    key: row.id,
    project: row.project,
    job: row.job,
    agent: 'Очередь ShiftApp',
    operation: row.operation ?? 'build',
    phase: row.reason === 'detached' ? 'detached' : row.phase === 'running' && row.managed === false ? 'ready' : row.phase,
    at: row.requested_at_ms,
    workers: row.workers,
    memory: row.ram_mib,
    detail,
    cancelId: row.phase === 'waiting' || row.phase === 'ready' ? row.id : undefined,
  }
}

export function requests(rows: AgentJob[], queue: PriorityJob[] = []) {
  const lanes: Record<Stage, RequestItem[]> = { waiting: [], ready: [], running: [] }
  const results: RequestItem[] = []
  const history: RequestItem[] = []
  for (const item of [...queue.map(queued), ...rows.map(ordinary)]) {
    switch (item.phase) {
      case 'deferred': history.push(item); break
      case 'ready':
      case 'waiting':
      case 'running': lanes[item.phase].push(item); break
      default: results.push(item)
    }
  }
  history.reverse()
  return { lanes, active: [...lanes.running, ...lanes.ready, ...lanes.waiting], results, history }
}
