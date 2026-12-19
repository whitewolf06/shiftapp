import type { Ref } from 'vue'
import type { Container, ContainerStats } from './client'
import { computed, onUnmounted, ref, shallowRef, watch } from 'vue'
import { getContainerStats } from './client'

export type SortKey = 'name' | 'cpu' | 'ram'
interface Metrics {
  cpu: number | null
  ram: number | null
  stale?: boolean
}

const names = new Intl.Collator('ru', { numeric: true })
export function orderBy(key: SortKey, ascending: boolean) {
  return (a: Metrics & { c: Container }, b: Metrics & { c: Container }) => {
    const name = names.compare(a.c.name, b.c.name)
    if (key === 'name')
      return ascending ? name : -name
    const x = a[key]
    const y = b[key]
    if (x === null || y === null)
      return Number(x === null) - Number(y === null) || name
    return (ascending ? x - y : y - x) || name
  }
}

export function summarize(list: Container[], snapshot?: ContainerStats) {
  const readings = new Map(snapshot?.items.map(s => [s.id, s]))
  const data = new Map<string, Metrics>()
  let cpu = 0
  let ram = 0
  let measuredCpu = 0
  let measuredRam = 0
  for (const c of list) {
    if (!c.running)
      continue
    const sample = readings.get(c.id)
    const reading = sample?.started === c.started ? sample : { cpu: null, ram: null }
    data.set(c.id, reading)
    if (reading.cpu !== null) {
      cpu += reading.cpu
      measuredCpu++
    }
    if (reading.ram !== null) {
      ram += reading.ram
      measuredRam++
    }
  }
  // Never display a partial sum as the entire Docker workload.
  return {
    data,
    cpu: snapshot && measuredCpu === data.size ? cpu : null,
    ram: snapshot && measuredRam === data.size ? ram : null,
    incomplete: measuredRam < data.size || measuredCpu < data.size,
  }
}

// Fill gaps only in individual rows. Totals always use the current sample.
export function withRecent(list: Container[], snapshot: ContainerStats | undefined, recent: ContainerStats[]) {
  const summary = summarize(list, snapshot)
  let stale = false
  const runs = new Map(list.map(c => [c.id, c.started]))
  for (const frame of recent) {
    for (const item of frame.items) {
      const row = summary.data.get(item.id)
      if (!row || (row.cpu !== null && row.ram !== null) || runs.get(item.id) !== item.started)
        continue
      const cpu = row.cpu ?? item.cpu
      const ram = row.ram ?? item.ram
      if (cpu !== row.cpu || ram !== row.ram) {
        summary.data.set(item.id, { cpu, ram, stale: true })
        stale = true
      }
    }
  }
  return { ...summary, stale }
}

const interval = 2000
// A previous tab instance may still be awaiting its final IPC response.
let pending = false

export function useContainerStats(list: Ref<Container[]>, ready: Ref<boolean>) {
  const visible = ref(!document.hidden)
  const snapshot = shallowRef<ContainerStats>()
  const fault = ref('')
  const count = ref(0)
  const recent = shallowRef<ContainerStats[]>([])
  const summary = computed(() => withRecent(list.value, snapshot.value, recent.value))
  function visibility() {
    visible.value = !document.hidden
  }
  document.addEventListener('visibilitychange', visibility)
  onUnmounted(() => document.removeEventListener('visibilitychange', visibility))

  watch([list, ready, visible], ([, loaded, shown], _, cleanup) => {
    snapshot.value = undefined
    recent.value = []
    fault.value = ''
    count.value = 0
    if (!loaded || !shown)
      return
    let stopped = false
    let timer: number | undefined
    const expiries = new Set<number>()
    cleanup(() => {
      stopped = true
      window.clearTimeout(timer)
      expiries.forEach(id => window.clearTimeout(id))
    })
    async function poll() {
      if (pending) {
        timer = window.setTimeout(poll, 250)
        return
      }
      pending = true
      const start = performance.now()
      try {
        const result = await getContainerStats()
        if (stopped)
          return
        snapshot.value = result
        recent.value = [result, ...recent.value]
        fault.value = ''
        count.value++
        const expiry = window.setTimeout(() => {
          expiries.delete(expiry)
          recent.value = recent.value.filter(frame => frame !== result)
          if (snapshot.value === result) {
            snapshot.value = undefined
            fault.value = 'Ждём свежие данные Docker'
          }
        }, 3 * interval)
        expiries.add(expiry)
      }
      catch (e) {
        if (!stopped) {
          snapshot.value = undefined
          fault.value = e instanceof Error ? e.message : String(e)
          if (fault.value.includes('Обнови список'))
            recent.value = []
        }
      }
      finally {
        pending = false
        if (!stopped)
          timer = window.setTimeout(poll, Math.max(250, interval - (performance.now() - start)))
      }
    }
    void poll()
  }, { immediate: true })

  const message = computed(() => {
    if (!ready.value)
      return ''
    if (summary.value.stale)
      return '~ Предыдущий замер'
    if (fault.value)
      return fault.value.includes('Обнови список') ? 'Состав изменился. Обнови список' : 'Статистика недоступна'
    if (!snapshot.value || (count.value === 1 && summary.value.cpu === null))
      return 'Измеряем CPU…'
    if (summary.value.incomplete)
      return 'Часть данных недоступна'
    return 'Автообновление · 2 с'
  })
  return { snapshot, summary, message, fault }
}
