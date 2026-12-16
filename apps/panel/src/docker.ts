import type { Container, DockerItem } from './client'

export interface Choice extends Pick<DockerItem, 'id' | 'started' | 'mode'> {
  cpu: string
}

export const available = (c: Container) => c.running && !c.paused && !!c.started
export const matches = (c: Container, item: Choice) => c.id === item.id && c.started === item.started
const format = new Intl.NumberFormat('ru-RU', { maximumFractionDigits: 6 })

export function limit(c: Container) {
  if (c.nano > 0)
    return c.nano / 1e9
  if (c.quota > 0)
    return c.quota / (c.period || 100_000)
  return null
}

export function displayLimit(c: Container) {
  const n = limit(c)
  return n === null ? 'Без лимита' : `${format.format(n)} CPU`
}

// CPU limits are sent in thousandths of one logical processor. Linux requires
// a quota of at least 1 ms per period; an existing cap must never be raised.
export function bounds(c: Container) {
  if (c.nano < 0 || c.quota < -1 || (c.quota > 0 && c.quota < 1000)
    || (c.nano > 0 && (c.period !== 0 || c.quota > 0))
    || (c.period !== 0 && (c.period < 1000 || c.period > 1_000_000)))
    return null
  const min = Math.max(100, Math.ceil(1_000_000 / (c.period || 100_000)))
  let max = 16_000
  if (c.nano > 0)
    max = Math.min(max, Math.ceil(c.nano / 1_000_000) - 1)
  if (c.quota > 0)
    max = Math.min(max, Math.ceil(c.quota * 1000 / (c.period || 100_000)) - 1)
  return min > max ? null : { min, max }
}

export function suggested(c: Container) {
  const range = bounds(c)
  if (!range)
    return ''
  const n = range.max >= 500 ? 500 : Math.floor((range.max + 1) / 2)
  return format.format(Math.max(n, range.min) / 1000)
}

export function toChoice(item: DockerItem): Choice {
  return { id: item.id, started: item.started, mode: item.mode, cpu: item.milli ? format.format(item.milli / 1000) : '' }
}

export function toItem({ id, started, mode, cpu }: Choice): DockerItem {
  const text = cpu.trim()
  const milli = mode === 'cpu' && /^\d{0,2}(?:[.,]\d{1,3})?$/.test(text)
    ? Math.round(Number(text.replace(',', '.')) * 1000)
    : 0
  return { id, started, mode, milli }
}

export function problem(c: Container, draft: Choice) {
  if (draft.mode !== 'cpu')
    return ''
  const range = bounds(c)
  if (!range)
    return 'Лимит снизить нельзя. Выбери паузу или сними отметку.'
  const { milli } = toItem(draft)
  if (milli >= range.min && milli <= range.max)
    return ''
  const min = format.format(range.min / 1000)
  const max = format.format(range.max / 1000)
  return min === max ? `Доступно только ${min} CPU` : `Укажи от ${min} до ${max} CPU`
}

export function samePlan(a: DockerItem[], b: DockerItem[]) {
  return a.length === b.length && a.every(x => b.some(y =>
    x.id === y.id && x.started === y.started && x.mode === y.mode && x.milli === y.milli))
}
