import type { Details, Row } from './history'
import { bridge } from './client'
import { mib } from './diagnosticSources'
import { timestamp } from './history'

const windows = {
  failed: 'Выбран, но снижение приоритета не подтверждено',
  app: 'Проект не определён',
  desktop: 'Фоновое приложение',
  app_changed: 'Приоритет изменился',
  eco_changed: 'EcoQoS больше не действует',
  non_node: 'Правило действует только на Node.js',
  node_except: 'Исключение из правила Node.js',
  missed: 'Правило пока не подхватило процесс',
  worktree: 'Отдельная рабочая копия вне группы',
  project: 'Проект вне группы',
  manual: 'Этот процесс не выбран',
  changed: 'Приоритет снова обычный или выше',
  unknown: 'Не удалось проверить приоритет',
  wsl: 'Вся виртуальная машина WSL, включая Docker',
  system: 'Системный сеанс',
  foreground: 'Активное окно',
}
const docker = {
  late: 'Запущен после перехода в «Игру»',
  restarted: 'Контейнер перезапущен после применения правила',
  docker_changed: 'Пауза или лимит изменились',
  docker_except: 'Исключение из правила Docker',
  unselected: 'Контейнер не выбран',
  unpaused: 'Общая пауза не действует',
  docker_unknown: 'Не удалось проверить состояние',
}

export interface Consumer {
  id: string
  name: string
  project: string
  cpu: number
  ram: number | null
  reason: string
  build: boolean
  source: 'docker' | 'projects' | 'apps' | null
}

function parse(raw: string, container: boolean): Consumer | undefined {
  const fields = raw.split('~')
  const [id, name, project, cpu, ram, key, build] = fields
  const reasons = container ? docker : windows
  if (fields.length !== 7 || !key || !Object.hasOwn(reasons, key)
    || !id || !(container ? /^[a-f0-9]{12}$/i : /^[1-9]\d{0,9}$/).test(id)
    || !name || !/^[\w. -]{1,80}$/.test(name) || project == null || !/^[\p{L}\p{N} ._-]{0,80}$/u.test(project)
    || !cpu || !/^\d{1,3}(?:\.\d{1,2})?$/.test(cpu) || Number(cpu) < 1 || Number(cpu) > 100
    || (ram !== '' && mib(ram) == null) || (build !== '0' && build !== '1'))
    return
  const reason = (reasons as Record<string, string>)[key]!
  const info = ['app', 'system', 'wsl', 'foreground', 'unknown', 'docker_unknown'].includes(key)
  return {
    id, name, project, cpu: Number(cpu), ram: mib(ram), reason, build: build === '1',
    source: info ? null : container ? 'docker' : ['desktop', 'app_changed', 'eco_changed'].includes(key) ? 'apps' : 'projects',
  }
}

export function consumers(value: Details) {
  const items: Consumer[] = []
  const notes: string[] = []
  for (const container of [false, true]) {
    const text = container ? value.outside_docker : value.outside
    const label = container ? 'Docker' : 'Windows'
    if (text === 'empty')
      continue
    if (!text || text === 'unavailable') {
      notes.push(label + (text ? ' недоступен' : ' без замера'))
      continue
    }
    const rows = text.split('|')
    const max = container ? 4 : 5
    let partial = rows.length > max
    for (const raw of rows.slice(0, max)) {
      const entry = parse(raw, container)
      if (entry)
        items.push(entry)
      else
        partial = true
    }
    if (partial)
      notes.push(`${label  } · неполные данные`)
  }
  return { items: items.sort((a, b) => b.cpu - a.cpu), notes }
}

// A 2 s container sample can serve a nearby cursor, never a different mode or a future instant.
export function fromHistory(rows: Row[], cursor: number): Details | undefined {
  const row = rows[cursor]
  if (row?.game !== '1' || (!row.outside && !row.outside_docker))
    return
  const now = timestamp(row)
  for (let i = cursor; i >= 0; i--) {
    const candidate = rows[i]!
    if (candidate.game !== '1' || now - timestamp(candidate) > 4000 || now < timestamp(candidate))
      break
    if (candidate.outside_docker)
      return { outside: row.outside, outside_docker: candidate.outside_docker }
  }
  return { outside: row.outside }
}

export async function preview(since?: string | null): Promise<Details> {
  const x = await bridge().core.invoke('panel', { request: { kind: 'outside' } })
  if (!x || typeof x !== 'object' || !('game_since' in x) || x.game_since !== since
    || !('outside' in x) || (typeof x.outside !== 'string' && x.outside !== null)
    || !('outside_docker' in x) || typeof x.outside_docker !== 'string')
    throw new Error('Замер устарел. Повтори проверку.')
  return { outside: x.outside, outside_docker: x.outside_docker }
}
