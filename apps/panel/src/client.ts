import type { AgentSettings, AgentState } from './agents'
import type { ApplicationAction, ApplicationState } from './applications'
import type { DriveValues } from './drive'
import type { ProtectionAction } from './guard'
import type { Policies, PolicyAction } from './policies'
import type { Automation, Settings } from './rules'
import { validAgents } from './agents'
import { validApps } from './applications'
import { validDrive } from './drive'
import { validPolicies } from './policies'
import { validRules } from './rules'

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

export interface Container {
  id: string
  name: string
  project?: string | null
  started: string
  running: boolean
  paused: boolean
  nano: number
  quota: number
  period: number
}

export interface ContainerSample {
  id: string
  started: string
  cpu: number | null
  ram: number | null
}

export interface ContainerStats {
  items: ContainerSample[]
  wsl_cpu: number | null
  wsl_ram: number | null
  processors: number
}

export interface DockerItem {
  id: string
  started: string
  mode: 'cpu' | 'pause'
  milli: number
}

export type Page = 'overview' | 'projects' | 'docker' | 'diagnostics' | 'servers' | 'automation' | 'agents' | 'apps'
export type DiagnosticAction = 'record' | 'stoprecord' | 'autoenable' | 'autodisable' | 'logfolder' | 'mark'

const loads = ['cpu_pct', 'gpu_pct', 'wsl_cpu_pct', 'group_cpu_pct', 'node_cpu_pct', 'foreground_cpu_pct'] as const
const sizes = ['ram_available_mib', 'ram_total_mib', 'commit_free_mib', 'vram_used_mib', 'vram_total_mib',
  'wsl_ws_mib', 'group_ws_mib', 'node_ws_mib', 'foreground_ws_mib'] as const
const temperatures = ['cpu_temp_c', 'gpu_temp_c'] as const
type Reading = DriveValues<number | null> & Record<typeof loads[number] | typeof sizes[number] | typeof temperatures[number], number | null> & {
  fps?: number | null
  frame_state?: string
  foreground_exe?: string | null
  growth?: string | null
  top_cpu?: string | null
  branches?: string | null
  cores?: string | null
  outside?: string | null
  outside_docker?: string | null
}

interface Diagnostics {
  fps_permission?: string | null
  recording: boolean
  auto: boolean
  automatic: boolean
  bytes: number
  limit: number
  files: number
  samples: number
  marks?: number
  error: string | null
  latest: Reading | null
}

export interface Status {
  revision?: number
  details?: boolean
  agents?: AgentState
  apps?: ApplicationState
  version?: string
  policies?: Policies
  automation?: Automation
  active: boolean
  game_since?: string | null
  busy: boolean
  members: Identity[]
  report?: { target: string, message: string, ok: boolean }[]
  watch?: string[]
  automatic?: number
  pending_count: number
  title: string
  error: string | null
  light: boolean
  keys: boolean[]
  mark_key?: boolean
  cpu: number | null
  ram: number | null
  total_ram: number | null
  page: Page
  navigation: number
  diagnostics?: Diagnostics
  docker?: { items: DockerItem[], pending: number }
}

export interface Server extends Identity, Metrics {
  project: string
  root: string | null
  parent_pid: number
  ports: number[]
  age_seconds: number
  orphan: boolean
  agent_worktree: boolean
  large_private: boolean
}

export interface ServerScan {
  scan: number
  read_only: boolean
  items: Server[]
}

interface DesktopWindow {
  close: () => Promise<void>
  minimize: () => Promise<void>
  toggleMaximize: () => Promise<void>
  isMaximized: () => Promise<boolean>
}

type Request =
  | { kind: 'pulse', revision: number, details: boolean }
  | ProtectionAction
  | { kind: 'trace', at_ms: number }
  | ApplicationAction
  | { kind: 'agents', settings: AgentSettings }
  | { kind: 'work_cpu', target: number }
  | { kind: 'cancel_priority', id: string }
  | Settings | PolicyAction
  | { kind: 'pickgame' }
  | { kind: 'history', file: string | null, at: number | null, wide: boolean }
  | { kind: 'recent', session: number | null, after: number }
  | { kind: 'status' | 'work' | 'game' | 'theme' | 'resume' | DiagnosticAction }
  | { kind: 'choose', members: Identity[], watch: string[] }
  | { kind: 'docker', items: DockerItem[] }
  | ({ kind: 'confirmserver', scan: number } & Identity)
type Signal = 'painted' | 'loaded' | 'capturefps'
interface Tauri {
  core: { invoke: (command: string, args: { request: Request | { kind: Signal | 'servers' | 'projects' | 'containers' | 'containerstats' | 'outside' | 'applist' | 'appicons', error?: string } }) => Promise<unknown> }
  window: { getCurrentWindow: () => DesktopWindow }
}
declare global {
  interface Window {
    __TAURI__?: Tauri
  }
}

export function bridge() {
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
function reading(x: unknown): x is Reading {
  return record(x) && ['growth', 'top_cpu', 'branches', 'cores', 'outside', 'outside_docker'].every(k => x[k] == null || typeof x[k] === 'string')
    && (x.fps == null || (typeof x.fps === 'number' && Number.isFinite(x.fps) && x.fps >= 0))
    && (x.frame_state == null || typeof x.frame_state === 'string')
    && (x.foreground_exe == null || typeof x.foreground_exe === 'string')
    && validDrive(x) && loads.every(key => percent(x[key])) && sizes.every(key => memory(x[key]))
    && temperatures.every(key => x[key] === null || Number.isFinite(x[key]))
}

function diagnostics(x: unknown): x is Diagnostics {
  return record(x) && typeof x.recording === 'boolean' && typeof x.auto === 'boolean'
    && typeof x.automatic === 'boolean' && integer(x.bytes) && integer(x.limit) && x.limit > 0
    && (x.marks === undefined || integer(x.marks))
    && (x.fps_permission == null || (typeof x.fps_permission === 'string' && /^\d{1,20}$/.test(x.fps_permission)))
    && integer(x.files) && integer(x.samples) && (x.error === null || typeof x.error === 'string')
    && (x.latest === null || reading(x.latest))
}

const containerId = (id: unknown) => typeof id === 'string' && /^[a-f0-9]{64}$/.test(id)
function container(x: unknown): x is Container {
  return record(x) && containerId(x.id) && typeof x.started === 'string' && typeof x.name === 'string'
    && (x.project == null || typeof x.project === 'string')
    && typeof x.running === 'boolean' && typeof x.paused === 'boolean'
    && [x.nano, x.period, x.quota].every(Number.isSafeInteger)
}
function stats(x: unknown): x is ContainerStats {
  // One fully occupied logical processor counts as 100% on this page.
  return record(x) && integer(x.processors) && x.processors > 0
    && (x.wsl_cpu === null || numeric(x.wsl_cpu)) && memory(x.wsl_ram)
    && Array.isArray(x.items) && x.items.every((s: unknown) => record(s) && containerId(s.id)
      && typeof s.started === 'string' && s.started !== ''
      && (s.cpu === null || numeric(s.cpu)) && memory(s.ram))
    && new Set(x.items.map(s => s.id)).size === x.items.length
}
function docker(x: unknown): x is Status['docker'] {
  return record(x) && integer(x.pending) && Array.isArray(x.items) && x.items.length <= 64
    && x.items.every((item: unknown) => record(item) && containerId(item.id)
      && typeof item.started === 'string' && item.started !== ''
      && ((item.mode === 'pause' && item.milli === 0)
        || (item.mode === 'cpu' && integer(item.milli) && item.milli >= 100 && item.milli <= 16_000)))
    && new Set(x.items.map(item => item.id)).size === x.items.length
}

function status(x: unknown): x is Status {
  return record(x) && typeof x.active === 'boolean' && typeof x.busy === 'boolean'
    && (x.revision === undefined || integer(x.revision))
    && (x.game_since == null || typeof x.game_since === 'string')
    && (x.policies === undefined || validPolicies(x.policies))
    && (x.agents === undefined || validAgents(x.agents))
    && (x.apps === undefined || validApps(x.apps))
    && (x.automation === undefined || validRules(x.automation))
    && (x.version === undefined || (typeof x.version === 'string' && /^\d+\.\d+\.\d+(?:[-+][\w.+-]+)?$/.test(x.version)))
    && Array.isArray(x.members) && x.members.every(identity)
    && (x.report === undefined || (Array.isArray(x.report) && x.report.every((r: unknown) =>
      record(r) && typeof r.target === 'string' && typeof r.message === 'string' && typeof r.ok === 'boolean')))
    && (x.watch === undefined || (Array.isArray(x.watch) && x.watch.every(p => typeof p === 'string' && p)))
    && (x.automatic === undefined || (integer(x.automatic) && x.automatic <= x.members.length))
    && integer(x.pending_count) && typeof x.title === 'string'
    && (x.error === null || typeof x.error === 'string') && typeof x.light === 'boolean'
    && (x.mark_key === undefined || typeof x.mark_key === 'boolean')
    && Array.isArray(x.keys) && x.keys.length === 3 && x.keys.every(k => typeof k === 'boolean')
    && percent(x.cpu) && percent(x.ram) && memory(x.total_ram)
    && (x.page === 'apps' || x.page === 'agents' || x.page === 'automation' || x.page === 'overview' || x.page === 'projects' || x.page === 'servers' || x.page === 'diagnostics' || x.page === 'docker') && integer(x.navigation)
    && (x.diagnostics === undefined || diagnostics(x.diagnostics))
    && (x.docker === undefined || docker(x.docker))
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
export function decodeStatus(response: unknown, base?: Status, details?: boolean): Status {
  if (record(response) && response.partial === true) {
    if (base?.revision === undefined || response.revision !== base.revision || details === undefined || response.details !== details)
      throw new Error(badData)
    const { busy, error, light, cpu, ram, total_ram, diagnostics, agents, page, navigation } = response
    if (!diagnostics || !agents)
      throw new Error(badData)
    response = { ...base, details, busy, error, light, cpu, ram, total_ram, diagnostics, agents, page, navigation }
  }
  if (!status(response))
    throw new Error(badData)
  return response
}

export async function getStatus(request: Request, base?: Status): Promise<Status> {
  const response = await bridge().core.invoke('panel', { request })
  return decodeStatus(response, base, request.kind === 'pulse' ? request.details : undefined)
}

export async function getProjects(): Promise<Project[]> {
  const response = await bridge().core.invoke('panel', { request: { kind: 'projects' } })
  if (!Array.isArray(response) || !response.every(project))
    throw new Error(badData)
  return response
}

function server(s: unknown): s is Server {
  return record(s) && identity(s) && metrics(s) && numeric(s.cpu_percent)
    && typeof s.project === 'string' && (s.root === null || (typeof s.root === 'string' && !!s.root))
    && integer(s.parent_pid) && integer(s.age_seconds)
    && Array.isArray(s.ports) && s.ports.length > 0 && s.ports.every(p => integer(p) && p > 0 && p <= 65535)
    && [s.orphan, s.agent_worktree, s.large_private].every(flag => typeof flag === 'boolean')
}

export async function getServers(): Promise<ServerScan> {
  const r = await bridge().core.invoke('panel', { request: { kind: 'servers' } })
  if (!record(r) || !integer(r.scan) || typeof r.read_only !== 'boolean'
    || !Array.isArray(r.items) || !r.items.every(server))
    throw new Error(badData)
  return { scan: r.scan, read_only: r.read_only, items: r.items }
}

export async function confirmServer(scan: number, { pid, creation }: Identity) {
  const request = { kind: 'confirmserver', scan, pid, creation } as const
  const result = await bridge().core.invoke('panel', { request })
  if (result === null)
    return null
  if (!record(result) || result.completed !== pid || !status(result))
    throw new Error(badData)
  return result
}

export async function getContainers(): Promise<Container[]> {
  const response = await bridge().core.invoke('panel', { request: { kind: 'containers' } })
  if (!Array.isArray(response) || !response.every(container)
    || new Set(response.map(c => c.id)).size !== response.length)
    throw new Error(badData)
  return response
}

export async function getContainerStats(): Promise<ContainerStats> {
  const response = await bridge().core.invoke('panel', { request: { kind: 'containerstats' } })
  if (!stats(response))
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
