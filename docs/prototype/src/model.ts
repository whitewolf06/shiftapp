import { computed, ref } from 'vue'
import { Activity, AudioLines, Box, Layers3, Orbit } from '@lucide/vue'

export interface Job {
  name: string
  pid: number
  port: number | null
  cpu: number
  ram: number
  allocated: number
  age?: string
}

function job(name: string, pid: number, port: number | null, cpu: number,
             ram: number, allocated: number, age?: string): Job {
  return { name, pid, port, cpu, ram, allocated, age }
}

// Fictional snapshot. The demo has no bridge to the operating system.
const sample = [
  { name: 'whiteui', color: 'primary', icon: Layers3, jobs: [
    job('node.exe', 8124, 5173, 6.1, 842, 1120),
    job('esbuild.exe', 9912, null, 2.3, 189, 295),
    job('node.exe', 36528, 5192, 0, 214, 22630, '3 дня'),
  ] },
  { name: 'whitelife', color: 'secondary', icon: Box, jobs: [
    job('node.exe', 34780, 3000, 3.7, 965, 1370),
    job('node.exe', 35090, 3001, 1.6, 652, 838),
    job('esbuild.exe', 16560, null, 0.9, 200, 215),
  ] },
  { name: 'aikariv2', color: 'third', icon: Orbit, jobs: [
    job('node.exe', 49016, 5174, 2.8, 412, 621),
    job('node.exe', 48388, 8000, 1.1, 333, 562),
    job('esbuild.exe', 65292, null, 0.2, 83, 127),
  ] },
  { name: 'forma', color: 'secondary', icon: AudioLines, jobs: [
    job('node.exe', 5372, 4200, 1.9, 374, 658),
    job('esbuild.exe', 12568, null, 0.6, 114, 173),
  ] },
  { name: 'pingovochnaya_v2', color: 'primary', icon: Activity, jobs: [
    job('node.exe', 53180, 4319, 0, 186, 317, '12 дней'),
  ] },
]
export type Project = typeof sample[number]
export type Page = 'overview' | 'projects' | 'review'
export const pages = { overview: 'Обзор', projects: 'Проекты', review: 'Забытые серверы' }
const entry = location.hash.slice(1)
export const page = ref<Page>(entry === 'projects' || entry === 'review' ? entry : 'overview')
export const tray = ref(entry === 'tray')
export const hidden = ref(tray.value)
export const game = ref(entry === 'tray')
export const dark = ref(true)
export const help = ref(false)
export const maximized = ref(false)
export const exited = ref(false)
export const opened = ref('whiteui')
const removed = ref<number[]>([])
export const projects = computed(() => sample.map(p => ({
  ...p, jobs: p.jobs.filter(j => !removed.value.includes(j.pid)),
})).filter(p => p.jobs.length))
export const candidates = computed(() => projects.value.flatMap(project =>
  project.jobs.filter(j => j.age).map(job => ({ project, job }))))
export type Candidate = (typeof candidates.value)[number]
export const confirmation = ref<Candidate | null>(null)
export const selected = ref(sample.slice(0, 3).flatMap(p => p.jobs.map(j => j.pid)))
export const draft = ref([...selected.value])
export const changed = computed(() => draft.value.length !== selected.value.length
  || draft.value.some(id => !selected.value.includes(id)))
export const group = computed(() => projects.value.filter(p =>
  p.jobs.some(j => selected.value.includes(j.pid))))
export const mode = computed(() => game.value ? 'Игра' : 'Работа')
export const amount = (value: number, digits = 1) =>
  value.toLocaleString('ru-RU', { maximumFractionDigits: digits, minimumFractionDigits: digits })
export const memory = (mb: number) => mb < 1000 ? mb + ' МБ' : amount(mb / 1000, 2) + ' ГБ'
export const folder = (p: Project) => 'C:\\work\\whitewolf\\' + p.name
export const sum = (p: Project, key: 'cpu' | 'ram' | 'allocated') =>
  p.jobs.reduce((total, j) => total + j[key], 0)
export const count = (ids: number[], p: Project) => p.jobs.filter(j => ids.includes(j.pid)).length
export function processes(n: number) {
  return n + ' ' + (n === 1 ? 'процесс' : n >= 2 && n <= 4 ? 'процесса' : 'процессов')
}

export function navigate(to: Page, focus = '') {
  if (focus) opened.value = focus
  page.value = to
  hidden.value = tray.value = exited.value = false
  if (to !== 'projects') draft.value = [...selected.value]
}

export function showTray() {
  hidden.value = true
  tray.value = true
}

export function setMode(next: boolean) {
  if (next && (!selected.value.length || changed.value)) return
  game.value = next
}

export function endDemo() {
  setMode(false)
  tray.value = false
  exited.value = true
}

export function confirmRemoval() {
  const pid = confirmation.value?.job.pid
  if (!pid || game.value) return
  removed.value.push(pid)
  selected.value = selected.value.filter(id => id !== pid)
  draft.value = [...selected.value]
  confirmation.value = null
}

export const load = { cpu: 28, ram: 37.6, gpu: 14 }
