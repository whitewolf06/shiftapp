import type { Ref } from 'vue'
import type { Container, ContainerStats } from './client'
import { computed, onUnmounted, ref, shallowRef, watch } from 'vue'
import { getContainerStats } from './client'

export type SortKey = 'name' | 'cpu' | 'ram'
interface Metrics {
  cpu: number | null
  ram: number | null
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

const interval = 2000
// A previous tab instance may still be awaiting its final IPC response.
let pending = false

export function useContainerStats(list: Ref<Container[]>, ready: Ref<boolean>) {
  const visible = ref(!document.hidden)
  const snapshot = shallowRef<ContainerStats>()
  const fault = ref('')
  const count = ref(0)
  const summary = computed(() => summarize(list.value, snapshot.value))
  function visibility() {
    visible.value = !document.hidden
  }
  document.addEventListener('visibilitychange', visibility)
  onUnmounted(() => document.removeEventListener('visibilitychange', visibility))

  watch([list, ready, visible], ([, loaded, shown], _, cleanup) => {
    snapshot.value = undefined
    fault.value = ''
    count.value = 0
    if (!loaded || !shown)
      return
    let stopped = false
    let timer: number | undefined
    let expiry: number | undefined
    cleanup(() => {
      stopped = true
      window.clearTimeout(timer)
      window.clearTimeout(expiry)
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
        window.clearTimeout(expiry)
        snapshot.value = result
        fault.value = ''
        count.value++
        expiry = window.setTimeout(() => {
          snapshot.value = undefined
          fault.value = 'Ждём свежие данные Docker'
        }, 3 * interval)
      }
      catch (e) {
        if (!stopped) {
          window.clearTimeout(expiry)
          snapshot.value = undefined
          fault.value = e instanceof Error ? e.message : String(e)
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
