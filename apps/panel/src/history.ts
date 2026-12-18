import { bridge } from './client'

export interface Details {
  cores?: string | null
  top_cpu?: string | null
  growth?: string | null
  branches?: string | null
}
interface Row extends Details {
  shiftapp_utc: string
  game: string
  mark?: string
  cpu_pct?: string
  gpu_pct?: string
  group_cpu_pct?: string
  group_alive?: string
  group_ws_mib?: string
  ram_available_mib?: string
  node_cpu_pct?: string
  wsl_cpu_pct?: string
}
export interface Archive {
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
    && nat(x.start) && nat(x.count) && Array.isArray(x.rows) && x.rows.length <= 121
    && x.start + x.rows.length <= x.count && x.rows.every((r: unknown) =>
      obj(r) && Object.values(r).every(v => typeof v === 'string' && v.length <= 16384)
      && typeof r.shiftapp_utc === 'string' && Number.isFinite(Date.parse(r.shiftapp_utc))
      && (r.game === '0' || r.game === '1'))
    && Array.isArray(x.marks) && x.marks.every(n => nat(n) && n < Number(x.count))
}

export async function getArchive(file: string | null, at: number | null) {
  const data = await bridge().core.invoke('panel', { request: { kind: 'history', file, at } })
  if (!archive(data))
    throw new Error('Не удалось прочитать журнал. Проверь версию ShiftApp.')
  return data
}

export function load(v?: string) {
  const n = Number(v)
  return v && n >= 0 && n <= 100 ? n : null
}

export function path(rows: Row[], key: 'cpu_pct' | 'group_cpu_pct' | 'gpu_pct') {
  let line = ''
  let last = 0
  rows.forEach((r, i) => {
    const n = load(r[key])
    const at = Date.parse(r.shiftapp_utc)
    if (n === null) {
      last = 0
      return
    }
    line += `${last && at - last <= 2500 ? 'L' : 'M'}${i} ${100 - n}`
    last = at
  })
  return line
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
    if (a?.game !== '0' || b?.game !== '1' || Date.parse(b.shiftapp_utc) - Date.parse(a.shiftapp_utc) > (2 * i + 3) * 1000)
      break
    before.push(a)
    after.push(b)
  }
  const n = before.length
  if (n < 3)
    return
  function mean(samples: Row[], key: 'group_cpu_pct' | 'cpu_pct' | 'node_cpu_pct' | 'wsl_cpu_pct') {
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
    metrics: (['group_cpu_pct', 'cpu_pct', 'node_cpu_pct', 'wsl_cpu_pct'] as const).map((k, i) => ({
      label: ['Группа', 'Весь CPU', 'Node.js', 'WSL'][i], before: mean(before, k), after: mean(after, k),
    })),
  }
}
