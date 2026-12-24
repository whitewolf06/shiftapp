import type { Container } from './client'
import type { Choice } from './docker'
import { available, bounds, toChoice } from './docker'

interface Share {
  row: Container
  min: number
  max: number
  current: number
}

// Reserve an existing fractional cap rounded UP to the next milli-CPU. A
// lower integer allocation must also pass the per-container policy in Rust.
function share(row: Container): Share | null {
  const { nano, quota, period } = row
  if (![nano, quota, period].every(Number.isSafeInteger) || nano < 0 || quota < -1
    || (quota > 0 && quota < 1000) || (nano > 0 && (quota > 0 || period !== 0)))
    return null
  const current = nano > 0 ? Math.ceil(nano / 1_000_000)
    : quota > 0 ? Math.ceil(quota * 1000 / (period || 100_000)) : Infinity
  const range = bounds(row)
  if (range)
    return { row, min: range.min, max: Math.min(16_000, current), current }
  // A cap at or below the minimum can stay in place, even though there
  // is no valid lower setting. A malformed period must never be accepted.
  const base = bounds({ ...row, nano: 0, quota: 0 })
  return base && current <= base.min ? { row, min: current, max: current, current } : null
}

// Find the highest equal share that fits, clamping to each container's
// own limits. Break ties by stable ID, independent of the live table sort.
function distribute(shares: Share[], budget: number) {
  const at = (s: Share, level: number) => Math.max(s.min, Math.min(s.max, level))
  const cost = (level: number) => shares.reduce((sum, s) => sum + at(s, level), 0)
  let low = 0
  let high = 16_000
  while (low < high) {
    const level = Math.ceil((low + high) / 2)
    if (cost(level) <= budget)
      low = level
    else
      high = level - 1
  }
  let extra = budget - cost(low)
  const commands: Choice[] = []
  for (const s of shares) {
    let milli = at(s, low)
    if (extra > 0 && milli === low && milli < s.max) {
      milli++
      extra--
    }
    if (milli < s.current)
      commands.push(toChoice({ id: s.row.id, started: s.row.started, mode: 'cpu', milli }))
  }
  return { commands, sum: (budget - extra) / 1000 }
}

export function groupPlan(rows: Container[], draft: Choice[], action: 'pause' | 'cpu', total: string) {
  const active = rows.filter(available).sort((a, b) => a.id.localeCompare(b.id))
  const skipped = rows.length - active.length
  const original = draft.map(c => ({ ...c }))
  const scope = new Map(rows.map(c => [c.id, c.started]))
  const outside = original.filter(c => !scope.has(c.id))
  let min = 0
  const fail = (error: string) => ({ choices: original, count: 0, skipped, unchanged: 0, error, min, sum: 0 })
  function finish(commands: Choice[], sum: number) {
    if (commands.length + outside.length > 64)
      return fail('Можно выбрать до 64 контейнеров. Сузь поиск или убери лишние отметки.')
    return {
      choices: [...outside, ...commands], count: commands.length, skipped,
      unchanged: active.length - commands.length, error: '', min, sum,
    }
  }

  if (scope.size !== rows.length || draft.some(c => scope.has(c.id) && c.started !== scope.get(c.id)))
    return fail('Список изменился. Обнови его и убери старые отметки.')
  if (!active.length)
    return fail('Нет работающих контейнеров для этого действия.')
  if (action === 'pause')
    return finish(active.map(({ id, started }) => ({ id, started, mode: 'pause', cpu: '' })), 0)

  const shares: Share[] = []
  for (const row of active) {
    const entry = share(row)
    if (!entry)
      return fail(`У ${row.name} нестандартная квота CPU. Проверь её в Docker.`)
    shares.push(entry)
  }
  const minimum = shares.reduce((sum, s) => sum + s.min, 0)
  min = minimum / 1000
  const input = total.trim()
  const budget = Math.round(Number(input.replace(',', '.')) * 1000)
  if (!/^\d{0,4}(?:[.,]\d{1,3})?$/.test(input) || !(budget > 0 && budget <= 1_024_000))
    return fail('Укажи лимит до 1024 CPU, максимум три цифры после запятой.')
  if (budget < minimum)
    return fail(`Для этой группы нужно минимум ${min.toLocaleString('ru-RU')} CPU. Увеличь лимит или сузь поиск.`)
  const existing = shares.reduce((sum, s) => sum + s.current, 0)
  if (existing <= budget)
    return finish([], existing / 1000)

  const { commands, sum } = distribute(shares, budget)
  return finish(commands, sum)
}
