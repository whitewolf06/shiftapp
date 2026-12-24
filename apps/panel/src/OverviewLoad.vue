<script setup lang="ts">
import { ArrowUpRight, HardDrive, ShieldAlert } from '@lucide/vue'
import { WlSegmented } from 'legato-ui'
import { computed, ref } from 'vue'
import { driveNumber } from './drive'
import Graph from './Graph.vue'
import { current, history, navigate } from './model'

const period = ref('5')
const live = computed(() => current.value?.diagnostics?.recording ? current.value.diagnostics.latest : null)
const periods = ['1', '5', '15'].map(value => ({ label: `${value} мин`, value }))
const guard = computed(() => current.value?.agents?.guard)
const disk = computed(() => guard.value?.sample.disk)
const gpu = computed(() => current.value?.diagnostics?.latest?.gpu_pct)
const elapsed = computed(() => {
  const points = history.value
  const duration = (points.at(-1)?.at ?? 0) - (points[0]?.at ?? 0)
  const seconds = Math.min(Math.round(duration / 1000), Number(period.value) * 60)
  return seconds >= 60 ? `За ${Math.floor(seconds / 60)} мин ${seconds % 60} с` : seconds ? `За ${seconds} с` : 'Сейчас'
})
</script>

<template>
  <section aria-label="Нагрузка">
    <div class="row section-head">
      <h2>Нагрузка</h2>
      <span>{{ elapsed }}</span>
      <button v-if="gpu != null" class="row link" @click="navigate('diagnostics')">
        Диагностика <ArrowUpRight :size="15" />
      </button>
      <WlSegmented
        size="sm" density="compact" aria-label="Период графиков"
        :options="periods" :model-value="period" @update:model-value="v => period = v || period"
      />
    </div>
    <div class="metrics">
      <Graph id="cpu" title="Процессор" color="primary" :period="Number(period)" />
      <Graph id="ram" title="Оперативная память" color="secondary" :period="Number(period)" />
      <Graph id="disk" title="Диск C:" color="disk" :period="Number(period)" />
      <Graph v-if="gpu != null" id="gpu" title="Видеокарта" color="third" :period="Number(period)" />
    </div>
    <div class="row drive" data-testid="drive-details">
      <button v-if="live?.fps != null" class="link" @click="navigate('diagnostics')">
        {{ live.foreground_exe }} · {{ Math.round(live.fps) }} {{ live.frame_state === 'displayed' ? 'FPS на экране' : 'Present/с' }}
      </button>
      <b class="row"><HardDrive :size="16" />Диск C:</b>
      <template v-if="disk">
        <span>Чтение <strong>{{ driveNumber(disk.read_ms, ' мс') }}</strong></span>
        <span>Запись <strong>{{ driveNumber(disk.write_ms, ' мс') }}</strong></span>
        <span>Очередь <strong>{{ driveNumber(disk.queue) }}</strong></span>
      </template>
      <span v-else>Пока нет показаний</span>
      <button v-if="guard" class="row link" @click="navigate('agents')">
        <ShieldAlert v-if="guard.active" :size="16" />{{ guard.active === 'manual' ? 'Ручной сброс' : guard.active ? 'Идёт перегрузка' : 'Перегрузки' }} <ArrowUpRight :size="15" />
      </button>
    </div>
  </section>
</template>

<style scoped>
.section-head { margin:clamp(20px,4vh,36px) 0 12px; gap:14px; color:var(--wl-text-3); font-size:12px }
.section-head h2 { color:var(--wl-text) }
.section-head span { margin-right:auto }
.metrics { display:grid; grid-auto-flow:column; grid-auto-columns:minmax(0,1fr); gap:14px }
.drive { flex-wrap:wrap; margin:14px 0 0; padding-inline:2px; gap:8px clamp(12px,2vw,24px); color:var(--wl-text-2); font-size:13px; font-variant-numeric:tabular-nums }
.drive b { gap:7px; color:var(--wl-text) }
.drive b svg { color:var(--disk) }
.drive strong { font-weight:550; margin-left:4px; color:var(--wl-text) }
.drive button { margin-left:auto }
.link { font-size:13px; gap:4px }
@media(max-height:650px) { .section-head { margin:14px 0 8px } }
@media(max-width:1080px) { .metrics { gap:10px } }
</style>
