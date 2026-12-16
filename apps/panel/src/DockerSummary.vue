<script setup lang="ts">
import type { ContainerStats } from './client'
import { CircleHelp, Container, Server } from '@lucide/vue'
import { computed } from 'vue'
import { memory, percent } from './selection'

const props = defineProps<{
  snapshot?: ContainerStats
  cpu: number | null
  ram: number | null
}>()

const sources = computed(() => [
  { name: 'Контейнеры', icon: Container, cpu: props.cpu, ram: props.ram },
  { name: 'WSL с Docker', icon: Server, cpu: props.snapshot?.wsl_cpu ?? null, ram: props.snapshot?.wsl_ram ?? null },
])
function fraction(cpu: number | null) {
  if (!props.snapshot || cpu === null)
    return undefined
  return `${percent(cpu / props.snapshot.processors)} от всего CPU компьютера`
}
const hint = 'WSL включает Docker. Общий лимит CPU задаётся в настройках WSL 2 и действует на все её дистрибутивы.'
</script>

<template>
  <div class="summary" data-testid="docker-summary">
    <div v-for="s in sources" :key="s.name" class="surface source">
      <h3 class="row" :title="s.icon === Server ? hint : 'Сумма по контейнерам из списка, включая скрытые поиском'">
        <component :is="s.icon" :size="17" />
        {{ s.name }}
        <CircleHelp v-if="s.icon === Server" :size="13" />
      </h3>
      <span :title="fraction(s.cpu)">CPU <strong>{{ percent(s.cpu) }}</strong></span>
      <span>ОЗУ <strong>{{ memory(s.ram) }}</strong></span>
    </div>
  </div>
</template>

<style scoped>
.summary { display:grid; grid-template-columns:repeat(2,minmax(0,1fr)); gap:12px }
.source { display:flex; align-items:center; justify-content:space-between; gap:8px; padding:15px 16px }
h3 { font-size:14px; letter-spacing:-.2px; white-space:nowrap }
h3 svg { color:var(--primary) }
.source + .source svg { color:var(--secondary) }
span { color:var(--wl-text-2); font-size:12px; white-space:nowrap }
strong { color:var(--wl-text); margin-left:4px; font-size:16px; font-weight:600 }
@media (max-width:1100px), (max-height:620px) {
  .summary { gap:8px }
  .source { padding:10px; gap:5px }
  h3, strong { font-size:13px }
  h3 { gap:5px }
}
</style>
