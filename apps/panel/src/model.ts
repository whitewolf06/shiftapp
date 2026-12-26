import type { AgentSettings } from './agents'
import type { ApplicationAction } from './applications'
import type { DiagnosticAction, DockerItem, Identity, Member, Page, Project, Status } from './client'
import type { ProtectionAction } from './guard'
import type { PolicyAction, Scope } from './policies'
import type { Settings } from './rules'
import { computed, nextTick, onMounted, onUnmounted, ref, shallowRef, watchEffect } from 'vue'
import { confirmServer, getProjects, getStatus, signal, windowAction } from './client'
import { toggleException } from './policies'
import { match, onlyIdentity, same, updateDraft } from './selection'

export const pages = { group: 'Игровая группа', apps: 'Приложения', agents: 'ИИ-агенты', automation: 'Автоматика', overview: 'Обзор', projects: 'Проекты', docker: 'Docker', diagnostics: 'Диагностика', servers: 'Забытые серверы' }
type Destination = Page | 'group'
export const page = ref<Destination>('overview')
export const section = computed(() => ['projects', 'apps', 'docker', 'servers'].includes(page.value) ? 'group' : page.value)
export const dockerDirty = ref(false)
export const leaving = shallowRef<{ next: Destination, focus: string | null }>()
export const opened = ref<string | null>(null)
export const current = shallowRef<Status>()
export const policies = computed(() => current.value?.policies)
export const hasRules = computed(() => policies.value?.node.enabled || policies.value?.docker.enabled)
export function except(scope: Scope, value: string, keep: boolean) {
  const rule = policies.value?.[scope]
  if (rule?.enabled && !current.value?.active && value)
    void run({ kind: 'policy', scope, rule: toggleException(rule, value, keep) })
}
export const game = computed(() => Boolean(current.value?.active))
export const dark = computed(() => !current.value?.light)
export const projects = shallowRef<Project[]>([])
export const selected = computed(() => current.value?.members ?? [])
export const draft = shallowRef<Identity[]>([])
export const watched = computed(() => current.value?.watch ?? [])
export const roots = shallowRef<string[]>([])
const sameRoots = (a: string[], b: string[]) => a.length === b.length && a.every(p => b.includes(p))
export const changed = computed(() => !same(selected.value, draft.value) || !sameRoots(watched.value, roots.value))

export function reset(clear = false) {
  draft.value = clear ? [] : selected.value
  roots.value = clear ? [] : watched.value
}
export const chosen = computed(() => match(selected.value))
export const checked = computed(() => match(draft.value))
export const pending = ref(false)
export const switching = ref(false)
export const loading = ref(false)
export const sampled = ref(false)
export const updatedAt = ref('')
export const inventoryError = ref('')
const actionError = ref('')
const connectionError = ref('')
export const error = computed(() => connectionError.value || actionError.value || current.value?.error)
export const busy = computed(() => !current.value || current.value.busy || pending.value || !!connectionError.value)
export const locked = computed(() => busy.value || game.value || loading.value || !!inventoryError.value)

export const available = computed(() => {
  const eligible = projects.value.flatMap(p => p.members).filter(m => m.eligible)
  return match(eligible)
})
export const missing = computed(() => draft.value.filter(item => !available.value(item)).length)
export type LoadMetric = 'cpu' | 'ram' | 'disk' | 'gpu'
export const history = shallowRef<({ at: number } & Record<LoadMetric, number | null>)[]>([])

// Keep the project table current without sampling every process on other pages.
let projectsDirty = false
let firstInventory: Promise<void> | undefined

function needsProjects() {
  return page.value === 'projects'
}

export function navigate(next: Destination, focus: string | null = null, discard = false) {
  const entering = page.value !== next
  if (entering && !discard && ((page.value === 'projects' && changed.value) || (page.value === 'docker' && dockerDirty.value))) {
    leaving.value = { next, focus }
    return
  }
  leaving.value = undefined
  if (entering)
    reset()
  opened.value = focus
  page.value = next
  if (next === 'agents' && entering && current.value?.details === false)
    void poll()
  if (next === 'projects' && current.value && (entering || projectsDirty || focus?.startsWith('search:')))
    void refresh()
}

export function mark(p: Project, value: boolean, member?: Member) {
  if (locked.value)
    return
  draft.value = updateDraft(draft.value, member ? [member] : p.members, value)
  if (p.root) {
    const rest = roots.value.filter(path => path !== p.root)
    roots.value = !member && value ? [...rest, p.root] : rest
  }
}

export function dropMissing() {
  draft.value = draft.value.filter(available.value)
  roots.value = roots.value.filter(path => projects.value.some(p => p.root === path && p.members.some(checked.value)))
}

function read(state: Status) {
  const previous = current.value
  if (!previous || previous.navigation !== state.navigation)
    navigate(state.page)
  const membersChanged = !previous || (state.members !== previous.members && !same(state.members, previous.members))
  current.value = state
  if (!previous || state.policies?.node.enabled !== previous.policies?.node.enabled || state.active !== previous.active || membersChanged || !sameRoots(state.watch ?? [], previous.watch ?? []))
    reset()
  if (previous && state.active && membersChanged) {
    projectsDirty = true
    if (page.value === 'projects')
      void refresh()
  }
  connectionError.value = ''
  if (!previous && needsProjects())
    firstInventory = refresh()
  if (previous?.active && !state.active) {
    if (needsProjects())
      void refresh()
    else
      projectsDirty = true
  }
}

function message(e: unknown) {
  return e instanceof Error ? e.message : String(e)
}

export async function refresh() {
  if (loading.value) {
    projectsDirty = true
    return
  }
  projectsDirty = false
  loading.value = true
  try {
    projects.value = await getProjects()
    sampled.value = true
    updatedAt.value = new Date().toLocaleTimeString('ru-RU')
    inventoryError.value = ''
  }
  catch (e) {
    inventoryError.value = message(e)
  }
  finally {
    loading.value = false
    if (projectsDirty && needsProjects())
      void refresh()
  }
}

// Do not overwrite a confirmed mode change with an older polling response.
let version = 0

type Action = 'work' | 'game' | 'choose' | 'theme' | 'resume' | Settings | PolicyAction | ApplicationAction | DiagnosticAction | { kind: 'docker', items: DockerItem[] } | { kind: 'agents', settings: AgentSettings } | { kind: 'work_cpu', target: number } | { kind: 'cancel_priority', id: string } | ProtectionAction

export async function run(kind: Action) {
  if (busy.value || (kind === 'choose' && (locked.value || missing.value)) || (typeof kind === 'object' && game.value && !['agents', 'protection', 'relieve', 'releaseload', 'cancel_priority'].includes(kind.kind)))
    return
  pending.value = true
  switching.value = kind === 'game' || kind === 'work'
  actionError.value = ''
  version++
  try {
    const result = await getStatus(typeof kind === 'object' ? kind
      : kind === 'choose' ? { kind, members: draft.value.map(onlyIdentity), watch: roots.value } : { kind })
    read(result)
    if ((kind === 'choose' || (typeof kind === 'object' && kind.kind === 'docker')) && !result.error)
      navigate('overview', null, true)
  }
  catch (e) {
    actionError.value = message(e)
  }
  finally {
    pending.value = false
    switching.value = false
  }
}

export async function askServer(scan: number, item: Identity) {
  if (busy.value || game.value)
    return false
  pending.value = true
  actionError.value = ''
  version++
  try {
    const result = await confirmServer(scan, item)
    if (!result)
      return false
    read(result)
    projectsDirty = true
    return true
  }
  finally {
    pending.value = false
  }
}

export async function control(kind: Parameters<typeof windowAction>[0]) {
  try {
    return await windowAction(kind)
  }
  catch (e) {
    actionError.value = message(e)
  }
}

let polling = false
async function poll() {
  if (pending.value || polling)
    return
  const before = version
  const details = page.value === 'agents'
  polling = true
  try {
    const base = current.value
    const status = base?.revision === undefined || connectionError.value
      ? await getStatus({ kind: 'status' })
      : await getStatus({ kind: 'pulse', revision: base.revision, details }, base)
    if (version !== before)
      return
    read(status)
    const { cpu, ram } = status
    const disk = status.agents?.guard?.sample.disk?.busy ?? null
    const gpu = status.diagnostics?.latest?.gpu_pct ?? null
    const at = performance.now()
    history.value = [...history.value.filter(p => p.at > at - 900_000), { at, cpu, ram, disk, gpu }]
  }
  catch (e) {
    if (version === before)
      connectionError.value = message(e)
  }
  finally {
    polling = false
    if (!details && page.value === 'agents' && current.value?.details === false && !connectionError.value && !document.hidden)
      void poll()
  }
}

async function frame(kind: 'painted' | 'loaded') {
  await nextTick()
  await new Promise<void>(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve())))
  const messageText = connectionError.value || actionError.value || inventoryError.value
  await signal(kind, messageText).catch((e) => { actionError.value = message(e) })
}

export function usePanel() {
  watchEffect(() => {
    const root = document.documentElement
    root.dataset.wlTheme = dark.value ? 'legato-dark' : 'legato'
    root.dataset.mode = game.value ? 'game' : 'work'
  })
  let interval: number | undefined
  let stopped = false
  function visibility() {
    window.clearInterval(interval)
    if (!document.hidden && !stopped) {
      void poll()
      interval = window.setInterval(poll, 1000)
    }
  }
  onMounted(async () => {
    const first = poll()
    document.addEventListener('visibilitychange', visibility)
    if (!document.hidden)
      interval = window.setInterval(poll, 1000)
    await frame('painted')
    await first
    if (stopped)
      return
    await firstInventory
    firstInventory = undefined
    if (!stopped)
      await frame('loaded')
  })
  onUnmounted(() => {
    stopped = true
    document.removeEventListener('visibilitychange', visibility)
    window.clearInterval(interval)
  })
}
