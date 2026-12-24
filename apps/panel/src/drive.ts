const fields = ['disk_c_busy_pct', 'disk_c_read_ms', 'disk_c_write_ms', 'disk_c_queue', 'disk_c_age_ms'] as const
export type DriveValues<T> = Partial<Record<typeof fields[number], T>>

export function validDrive(data: Record<string, unknown>) {
  return fields.every((key) => {
    const value = data[key]
    if (value == null)
      return true
    if (typeof value !== 'number' || !Number.isFinite(value) || value < 0)
      return false
    if (key === 'disk_c_age_ms')
      return Number.isInteger(value) && value <= 3000
    return key !== 'disk_c_busy_pct' || value <= 100
  })
}

export function driveValue(value: string | number | null | undefined, max = Infinity) {
  if (value == null || (typeof value === 'string' && !value.trim()))
    return null
  const n = Number(value)
  return Number.isFinite(n) && n >= 0 && n <= max ? n : null
}

const fmt = new Intl.NumberFormat('ru-RU', { maximumFractionDigits: 2 })
export function driveNumber(n: number | null, unit = '') {
  if (n === null)
    return '—'
  return (n > 0 && n < 0.01 ? '< 0,01' : fmt.format(n)) + unit
}
