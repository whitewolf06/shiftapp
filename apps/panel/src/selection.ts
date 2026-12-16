import type { Identity, Member, Project } from './client'

export const id = (member: Identity) => `${member.pid  }:${ member.creation}`
export const root = (p: Project) => p.root ?? ''
export const onlyIdentity = ({ pid, creation }: Identity): Identity => ({ pid, creation })

export function match(ids: Identity[]) {
  const keys = new Set(ids.map(id))
  return (item: Identity) => keys.has(id(item))
}

export function updateDraft(current: Identity[], items: Member[], checked: boolean) {
  const allowed = items.filter(item => item.eligible)
  const affected = match(allowed)
  const next = current.filter(item => !affected(item))
  if (checked)
    next.push(...allowed.map(onlyIdentity))
  return next
}

export function same(a: Identity[], b: Identity[]) {
  return a.length === b.length && a.every(match(b))
}

const decimals = new Intl.NumberFormat('ru-RU', { maximumFractionDigits: 1 })
export const amount = (value: number) => decimals.format(value)
export const percent = (value: number | null) => value === null ? '—' : `${amount(value)  }%`
export function memory(value: number | null) {
  if (value === null)
    return '—'
  return value >= 1e9 ? `${amount(value / 1e9)  } ГБ` : `${amount(value / 1e6)  } МБ`
}

export function processes(n: number) {
  const many = n % 100 >= 11 && n % 100 <= 14
  const form = !many && n % 10 === 1 ? 'процесс'
    : !many && n % 10 >= 2 && n % 10 <= 4 ? 'процесса' : 'процессов'
  return `${n  } ${ form}`
}
