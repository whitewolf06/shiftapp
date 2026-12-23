<script setup lang="ts">
import type { Incident, Point } from './guard'
import { ref, shallowRef, watch } from 'vue'
import { bridge } from './client'
import { driveNumber } from './drive'
import { validTrace } from './guard'
import { percent } from './selection'

const props = defineProps<{ incident: Incident }>()
const open = ref(false)
const points = shallowRef<Point[]>([])
const error = ref(false)
const number = (n?: number | null) => driveNumber(n ?? null)
function offset(ms: number) {
  const seconds = Math.round((ms - props.incident.at_ms) / 100) / 10
  return seconds ? `${seconds > 0 ? '+' : ''}${number(seconds)} с` : 'Событие'
}
watch([open, () => props.incident.at_ms, () => props.incident.points], async ([visible, at], _, cleanup) => {
  if (!visible)
    return
  let cancelled = false
  cleanup(() => { cancelled = true })
  error.value = false
  try {
    const result = await bridge().core.invoke('panel', { request: { kind: 'trace', at_ms: at } })
    if (!validTrace(result))
      throw new Error('Invalid incident measurements')
    if (!cancelled)
      points.value = result
  }
  catch {
    if (!cancelled)
      error.value = true
  }
})
</script>

<template>
  <div class="trace">
    <button class="link" :aria-expanded="open" @click="open = !open">
      {{ open ? 'Скрыть замеры' : 'Замеры до и после' }} · {{ incident.points }}
    </button>
    <p v-if="open && error" role="alert">
      Не удалось прочитать замеры. Открой журнал ещё раз.
    </p>
    <table v-else-if="open && points.length">
      <thead>
        <tr><th>Время</th><th>CPU</th><th>Свободно, ГиБ</th><th>Диск C:</th><th>Очередь</th><th>Чтение, мс</th><th>Запись, мс</th><th>Отклик, мс</th></tr>
      </thead>
      <tbody>
        <tr v-for="({ at_ms, sample: s }, i) in points" :key="i" :class="{ focus: at_ms === incident.at_ms }">
          <th>{{ offset(at_ms) }}</th>
          <td>{{ percent(s.cpu) }}</td>
          <td>{{ number(s.free_mib === null ? null : s.free_mib / 1024) }}</td>
          <td>{{ percent(s.disk?.busy ?? null) }}</td>
          <td>{{ number(s.disk?.queue) }}</td>
          <td>{{ number(s.disk?.read_ms) }}</td>
          <td>{{ number(s.disk?.write_ms) }}</td>
          <td>{{ number(s.lag_ms) }}</td>
        </tr>
      </tbody>
    </table>
  </div>
</template>
<style scoped>
.trace { margin-top:8px; overflow:auto; font-size:12px }
table { width:100%; margin-top:8px; border-collapse:collapse; text-align:right; font-variant-numeric:tabular-nums }
td,th { padding:6px 5px; border-bottom:1px solid var(--line) }
th { font-weight:500; color:var(--wl-text-2) }
th:first-child { text-align:left; white-space:nowrap }
.focus,.focus th { color:var(--mode); background:var(--wl-accent-soft); font-weight:600 }
</style>
