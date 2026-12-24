export type Mode = 'low' | 'eco'
export interface ApplicationRule { path: string, mode: Mode }
export interface ApplicationState { rules: ApplicationRule[], pending: number, applied: Record<string, number> }
export interface ApplicationAction { kind: 'applications', rules: ApplicationRule[] }
export interface LiveApp { path: string, count: number, cpu: number, ram: number, eco: boolean }

export const cpuThreshold = 2
export const memoryThreshold = 512 * 1024 * 1024

const obj = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v)
const count = (v: unknown): v is number => Number.isSafeInteger(v) && Number(v) >= 0
const path = (v: unknown): v is string => typeof v === 'string' && v.length <= 2048 && /^[a-z]:\\.+\.exe$/i.test(v)

export function validApps(x: unknown): x is ApplicationState {
  return obj(x) && Array.isArray(x.rules) && x.rules.length <= 32
    && x.rules.every(item => obj(item) && path(item.path) && (item.mode === 'low' || item.mode === 'eco'))
    && count(x.pending) && obj(x.applied) && Object.entries(x.applied).every(([p, n]) => path(p) && count(n))
}

export function validList(list: unknown): list is LiveApp[] {
  return Array.isArray(list) && list.every(item => obj(item) && path(item.path)
    && count(item.count) && item.count > 0 && count(item.ram) && typeof item.eco === 'boolean'
    && typeof item.cpu === 'number' && Number.isFinite(item.cpu) && item.cpu >= 0)
}

export function iconMap(value: unknown) {
  const icons = new Map<string, string>()
  if (obj(value)) {
    for (const [key, image] of Object.entries(value)) {
      if (path(key) && typeof image === 'string' && image.length < 32768 && /^data:image\/png;base64,[\w+/]+=*$/.test(image))
        icons.set(key, image)
    }
  }
  return icons
}

export function update(rules: ApplicationRule[], image: string, mode: Mode | 'off'): ApplicationRule[] {
  const next = rules.filter(r => r.path !== image)
  if (mode !== 'off')
    next.push({ path: image, mode })
  return next
}

// A live refresh controls the order. Saving a rule must not move a row under the mouse.
export function rows(live: LiveApp[], rules: ApplicationRule[], games: string[]) {
  const apps = new Map(live.map(a => [a.path, a]))
  const selected = new Map(rules.map(r => [r.path, r.mode]))
  const images = new Set([...apps.keys(), ...selected.keys()])
  return Array.from(images, image => ({
    path: image,
    name: image.split('\\').at(-1)!,
    live: apps.get(image),
    mode: selected.get(image) ?? 'off' as const,
    protected: games.some(p => p.toLowerCase() === image.toLowerCase()),
  }))
}

type Row = ReturnType<typeof rows>[number]

export function heavy(row: Row) {
  return !row.protected && !!row.live && (row.live.cpu >= cpuThreshold || row.live.ram >= memoryThreshold)
}

export function visibleRows(items: Row[], filter: string, query: string) {
  const search = query.trim().toLowerCase()
  return items.filter((row) => {
    if (!row.path.toLowerCase().includes(search))
      return false
    if (filter === 'saved')
      return row.mode !== 'off'
    if (filter === 'running')
      return !!row.live
    // From diagnostics the CPU spike may have ended or the app may have closed.
    return search ? true : heavy(row)
  })
}
