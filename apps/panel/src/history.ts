import type { DriveValues } from './drive'
import { bridge } from './client'

export interface Details {
  outside?: string | null
  outside_docker?: string | null
  cores?: string | null
  top_cpu?: string | null
  growth?: string | null
  branches?: string | null
}
export interface Row extends Details, DriveValues<string> {
  foreground_exe?: string
  foreground_pid?: string
  foreground_creation?: string
  frame_state?: string
  fps?: string
  frame_peak_ms?: string
  frame_ago_ms?: string
  frame_us?: string
  shiftapp_utc: string
  elapsed_ms?: string
  docker?: string
  docker_elapsed_ms?: string
  game: string
  mark?: string
  cpu_pct?: string
  gpu_pct?: string
  group_cpu_pct?: string
  group_alive?: string
  group_ws_mib?: string
  ram_available_mib?: string
  ram_total_mib?: string
  vram_used_mib?: string
  vram_total_mib?: string
  cpu_temp_c?: string
  gpu_temp_c?: string
  node_cpu_pct?: string
  wsl_cpu_pct?: string
}
const kinds = ['cpu', 'gpu', 'ram', 'disk', 'disk_latency', 'growth', 'mark', 'work', 'game', 'gap', 'frame'] as const
const incidentKinds = new Set<unknown>(kinds)
export interface Incident {
  kind: typeof kinds[number]
  at: number
  utc: string
  value: number | null
}
export interface Archive {
  session?: number
  first?: number
  events?: Incident[]
  has_docker?: boolean
  has_disk?: boolean
  file: string | null
  files: string[]
  marks: number[]
  start: number
  count: number
  rows: Row[]
}

const obj = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object'
const nat = (n: unknown): n is number => Number.isSafeInteger(n) && Number(n) >= 0
export function archive(x: unknown): x is Archive {
  return obj(x) && Array.isArray(x.files) && x.files.every(id => typeof id === 'string' && /^\d{20}$/.test(id))
    && (x.file === null ? !x.files.length : typeof x.file === 'string' && x.files.includes(x.file))
    && nat(x.start) && nat(x.count) && Array.isArray(x.rows) && x.rows.length <= 361
    && (x.has_docker === undefined || typeof x.has_docker === 'boolean')
    && (x.has_disk === undefined || typeof x.has_disk === 'boolean')
    && (x.session === undefined || (nat(x.session) && nat(x.first) && x.first <= x.start
      && x.count - x.first <= 361 && x.file === null && x.start + x.rows.length === x.count))
    && x.start + x.rows.length <= x.count && x.rows.every((r: unknown) =>
      obj(r) && Object.values(r).every(v => typeof v === 'string' && v.length <= 65536)
      && typeof r.shiftapp_utc === 'string' && Number.isFinite(Date.parse(r.shiftapp_utc))
      && (r.game === '0' || r.game === '1'))
    && Array.isArray(x.marks) && x.marks.every(n => nat(n) && n < Number(x.count))
    && (x.events === undefined || (Array.isArray(x.events) && x.events.length <= 1029
      && x.events.every((e: unknown) => obj(e) && nat(e.at) && e.at < Number(x.count)
        && incidentKinds.has(e.kind) && (e.value === null || (typeof e.value === 'number' && Number.isFinite(e.value) && e.value >= 0))
        && typeof e.utc === 'string' && Number.isFinite(Date.parse(e.utc)))))
}

export async function getArchive(file: string | null, at: number | null) {
  const data = await bridge().core.invoke('panel', { request: { kind: 'history', file, at, wide: true } })
  if (!archive(data))
    throw new Error('Не удалось прочитать журнал. Проверь версию ShiftApp.')
  return data
}

export function mergeRecent(previous: Archive | undefined, next: Archive): Archive {
  const start = next.first
  if (start === undefined || next.session === undefined)
    throw new Error('Не удалось получить текущие замеры.')
  const prefix = previous?.session === next.session && previous.count === next.start && previous.start <= start
    ? previous.rows.slice(start - previous.start)
    : []
  if (prefix.length !== next.start - start)
    throw new Error('Пропущена часть записи. Открой текущие замеры ещё раз.')
  return { ...next, start, rows: [...prefix, ...next.rows] }
}

export async function getRecent(previous?: Archive) {
  const data = await bridge().core.invoke('panel', {
    request: { kind: 'recent', session: previous?.session ?? null, after: previous?.count ?? 0 },
  })
  if (!archive(data))
    throw new Error('Не удалось прочитать замеры. Проверь версию ShiftApp.')
  return mergeRecent(previous, data)
}

export function load(v?: string) {
  const n = Number(v)
  return v?.trim() && n >= 0 && n <= 100 ? n : null
}

export function timestamp(row: Row) {
  return row.elapsed_ms && nat(Number(row.elapsed_ms)) ? Number(row.elapsed_ms) : Date.parse(row.shiftapp_utc)
}

export function compare(rows: Row[], cursor: number) {
  const edges = rows.map((r, i) => i && r.game === '1' && rows[i - 1]?.game === '0' ? i : -1).filter(i => i > 0)
  const edge = edges.sort((a, b) => Math.abs(a - cursor) - Math.abs(b - cursor))[0]
  if (edge === undefined)
    return
  const after: Row[] = []
  const before: Row[] = []
  for (let i = 0; i < 15; i++) {
    const a = rows[edge - i - 1]
    const b = rows[edge + i]
    if (a?.game !== '0' || b?.game !== '1' || timestamp(b) - timestamp(a) > (2 * i + 3) * 1000 || timestamp(b) < timestamp(a))
      break
    before.push(a)
    after.push(b)
  }
  const n = before.length
  if (n < 3)
    return
  const metrics = [
    ['group_cpu_pct', 'Группа'], ['cpu_pct', 'Весь CPU'], ['node_cpu_pct', 'Node.js'],
    ['wsl_cpu_pct', 'WSL'], ['disk_c_busy_pct', 'Диск C:'],
  ] as const
  function mean(samples: Row[], key: typeof metrics[number][0]) {
    const values = samples.map(r => load(r[key]))
    return values.includes(null) ? null : values.reduce<number>((a, b) => a + (b ?? 0), 0) / n
  }
  return {
    time: rows[edge]!.shiftapp_utc,
    ram: [before, after].map((samples) => {
      const values = samples.map(r => Number(r.group_ws_mib))
      return values.every(v => Number.isFinite(v) && v >= 0)
        ? Math.round(values.reduce((a, b) => a + b, 0) / n)
        : null
    }),
    n,
    changed: new Set([...before, ...after].map(r => r.group_alive)).size > 1,
    metrics: metrics
      .filter(([key]) => key !== 'disk_c_busy_pct' || [...before, ...after].some(row => load(row[key]) !== null))
      .map(([key, label]) => ({ label, before: mean(before, key), after: mean(after, key) })),
  }
}
