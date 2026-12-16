// FILETIME exceeds Number.MAX_SAFE_INTEGER. The core owns process identity.
export interface Identity {
  pid: number
  creation: string
}

interface Metrics {
  cpu_percent: number | null
  working_set: number | null
  private_bytes: number | null
}

export interface Member extends Identity, Metrics {
  name: string
  parent_pid: number
  ports: number[]
  eligible: boolean
}

export interface Project extends Metrics {
  name: string
  root: string | null
  members: Member[]
}

export type Page = 'overview' | 'projects'

export interface Status {
  active: boolean
  busy: boolean
  members: Identity[]
  pending_count: number
  title: string
  error: string | null
  light: boolean
  keys: boolean[]
  cpu: number | null
  ram: number | null
  total_ram: number | null
  page: Page
  navigation: number
}

interface DesktopWindow {
  close: () => Promise<void>
  minimize: () => Promise<void>
  toggleMaximize: () => Promise<void>
  isMaximized: () => Promise<boolean>
}

type Request =
  | { kind: 'status' | 'work' | 'game' | 'theme' }
  | { kind: 'choose', members: Identity[] }
type Signal = 'review' | 'painted' | 'loaded'
interface Tauri {
  core: { invoke: (command: string, args: { request: Request | { kind: Signal | 'projects', error?: string } }) => Promise<unknown> }
  window: { getCurrentWindow: () => DesktopWindow }
}
declare global {
  interface Window {
    __TAURI__?: Tauri
  }
}

function bridge() {
  if (!window.__TAURI__)
    throw new Error('Связь с ShiftApp недоступна. Открой панель из трея.')
  return window.__TAURI__
}

const record = (x: unknown): x is Record<string, unknown> => typeof x === 'object' && x !== null
const numeric = (x: unknown): x is number => typeof x === 'number' && Number.isFinite(x) && x >= 0
const integer = (x: unknown): x is number => numeric(x) && Number.isSafeInteger(x)
const percent = (x: unknown) => x === null || (numeric(x) && x <= 100)
const memory = (x: unknown) => x === null || integer(x)
const identity = (x: unknown): x is Identity => record(x) && integer(x.pid) && x.pid > 0
  && typeof x.creation === 'string' && /^\d{1,20}$/.test(x.creation)
function status(x: unknown): x is Status {
  return record(x) && typeof x.active === 'boolean' && typeof x.busy === 'boolean'
    && Array.isArray(x.members) && x.members.every(identity)
    && integer(x.pending_count) && typeof x.title === 'string'
    && (x.error === null || typeof x.error === 'string') && typeof x.light === 'boolean'
    && Array.isArray(x.keys) && x.keys.length === 3 && x.keys.every(k => typeof k === 'boolean')
    && percent(x.cpu) && percent(x.ram) && memory(x.total_ram)
    && (x.page === 'overview' || x.page === 'projects') && integer(x.navigation)
}

const metrics = (x: Record<string, unknown>) =>
  (x.cpu_percent === null || numeric(x.cpu_percent)) && memory(x.working_set) && memory(x.private_bytes)
function project(p: unknown): p is Project {
  return record(p) && (p.root === null || typeof p.root === 'string')
    && typeof p.name === 'string' && metrics(p) && Array.isArray(p.members)
    && p.members.every((m: unknown) => record(m) && identity(m) && metrics(m)
      && typeof m.name === 'string' && integer(m.parent_pid) && typeof m.eligible === 'boolean'
      && Array.isArray(m.ports) && m.ports.every(port => integer(port) && port <= 65535))
}

const badData = 'Не удалось прочитать ответ ядра. Проверь версии панели и ShiftApp.'
export async function getStatus(request: Request): Promise<Status> {
  const response = await bridge().core.invoke('panel', { request })
  if (!status(response))
    throw new Error(badData)
  return response
}

export async function getProjects(): Promise<Project[]> {
  const response = await bridge().core.invoke('panel', { request: { kind: 'projects' } })
  if (!Array.isArray(response) || !response.every(project))
    throw new Error(badData)
  return response
}

export async function signal(kind: Signal, error?: string) {
  const request = kind === 'loaded' && error ? { kind, error } : { kind }
  await bridge().core.invoke('panel', { request })
}

export async function windowAction(kind: keyof DesktopWindow) {
  return bridge().window.getCurrentWindow()[kind]()
}
