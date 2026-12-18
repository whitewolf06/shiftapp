<script setup lang="ts">
import type { Details } from './history'
import { computed } from 'vue'
import { percent, processes } from './selection'

const props = defineProps<{ data: Details }>()
const cores = computed(() => props.data.cores?.split('|').slice(0, 256).map(Number))
const branches = computed(() => props.data.branches?.split('|').map((item) => {
  const [stamp, route, cpu, mib, count] = item.split('~')
  return { route, cpu: Number(cpu), mib, count: Number(count), start: new Date(Number(stamp)).toLocaleString('ru-RU') }
}))
</script>

<template>
  <div class="details">
    <p v-for="note in data.growth?.split('|')" :key="note" class="alert">
      Проверь память · {{ note }}
    </p>
    <div v-if="cores?.length" class="cores" aria-label="Логические процессоры">
      <div v-for="(n, i) in cores" :key="i" :class="{ peak: n >= 90 }">
        <b :style="{ width: `${n}%` }" />{{ i }} · {{ n }}%
      </div>
    </div>
    <p v-if="data.top_cpu">
      <strong>CPU по процессам</strong> · {{ data.top_cpu }}
    </p>
    <p v-if="branches?.length" class="muted">
      Сумма по ветке и путь к самому активному процессу
    </p>
    <div v-for="b in branches" :key="b.route" class="branch">
      <div>
        {{ b.route }}
        <p class="muted">
          Запуск · {{ b.start }} · {{ processes(b.count) }} в ветке
        </p>
      </div>
      <strong>{{ percent(b.cpu) }}</strong>
      <span>{{ b.mib }} МиБ</span>
    </div>
  </div>
</template>

<style scoped>
.details { display:grid; gap:10px; font-size:13px; margin-top:14px; overflow-wrap:anywhere }
.alert,.peak { color:var(--amber) }
.cores { display:grid; grid-template-columns:repeat(auto-fit,minmax(76px,1fr)); gap:5px }
.cores div { position:relative; text-align:center; font-size:12px; background:var(--soft); padding:5px; border-radius:5px; overflow:hidden }
.cores b { position:absolute; left:0; bottom:0; height:3px; background:var(--mode) }
.peak b { background:var(--amber) }
.branch { display:grid; grid-template-columns:minmax(0,1fr) 72px 90px; align-items:center; gap:8px; border-top:1px solid var(--line); padding-top:10px }
.branch p { margin-top:4px; font-size:12px }
.branch span,.branch strong { text-align:right }
.branch strong { color:var(--mode) }
</style>
