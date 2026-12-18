export interface Rules {
  paths: string[]
  enabled: boolean
}
export type Settings = { kind: 'configure', rules: Rules } | { kind: 'startup', on: boolean }
export interface Automation extends Rules {
  startup: boolean
  isolated: boolean
  owned: boolean
  held: boolean
  warning: string | null
}

export function validRules(x: unknown): x is Automation {
  if (!x || typeof x !== 'object')
    return false
  const obj = x as Record<string, unknown>
  return Array.isArray(obj.paths) && obj.paths.length <= 32 && obj.paths.every(p => typeof p === 'string' && !!p)
    && ['enabled', 'owned', 'held', 'isolated', 'startup'].every(k => typeof obj[k] === 'boolean')
    && (obj.warning === null || typeof obj.warning === 'string')
}

export function append(paths: string[], input: string) {
  const path = input.trim().replace(/^"(.+)"$/, '$1')
  if (!/^[a-z]:[\\/].+\.exe$/i.test(path))
    throw new Error('Укажи полный путь к файлу .exe на локальном диске.')
  if (paths.some(p => p.toLowerCase() === path.toLowerCase()))
    throw new Error('Этот файл уже есть в списке.')
  if (paths.length >= 32)
    throw new Error('В списке уже 32 файла.')
  return [...paths, path]
}
