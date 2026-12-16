<script setup lang="ts">
import { Cpu, MemoryStick } from '@lucide/vue'
import { computed, ref } from 'vue'
import { current, history } from './model'
import { amount, memory, percent } from './selection'

const props = defineProps<{ id: 'cpu' | 'ram', title: string, color: string, period: number }>()
const active = ref<number | null>(null)
const ram = computed(() => props.id === 'ram')
const last = computed(() => history.value.at(-1))
const series = computed(() => {
  const end = last.value?.at ?? 0
  const start = end - props.period * 60_000
  const samples = history.value.filter(s => s.at >= start)
  const first = samples[0]?.at ?? end
  const scale = Math.max(end - first, 10_000)
  return samples.flatMap((sample) => {
    const value = sample[props.id]
    if (value === null)
      return []
    const age = end - sample.at
    return [{ x: 268 - 266 * age / scale, y: 58 - value * .55, value, age }]
  })
})
const seconds = computed(() => Math.round((series.value[0]?.age ?? 0) / 1000))
const paths = computed(() => {
  const runs: (typeof series.value)[] = []
  for (const sample of series.value) {
    const previous = runs.at(-1)?.at(-1)
    if (!previous || previous.age - sample.age > 2500)
      runs.push([])
    runs.at(-1)?.push(sample)
  }
  return runs.map(run => ({
    line: `M${ run.map(p => `${p.x.toFixed(1)  } ${ p.y.toFixed(1)}`).join('L')}`,
    area: ` L${ run.at(-1)?.x  } 60 L${ run[0]?.x  } 60Z`,
  }))
})
const point = computed(() => {
  const pos = active.value
  if (pos === null)
    return series.value.at(-1)
  return series.value.reduce<(typeof series.value)[number] | undefined>((best, p) =>
    !best || Math.abs(p.x - pos) < Math.abs(best.x - pos) ? p : best, undefined)
})
function inspect(e: PointerEvent) {
  const rect = (e.currentTarget as SVGElement).getBoundingClientRect()
  active.value = (e.clientX - rect.left) / rect.width * 270
}
</script>

<template>
  <div class="metric surface" :style="{ '--chart': `var(--${color })` }">
    <div class="row label">
      <component :is="ram ? MemoryStick : Cpu" :size="17" />{{ title }}
      <span>{{ seconds ? `За ${seconds } с` : 'Сейчас' }}</span>
    </div>
    <div class="value">
      {{ percent(last?.[id] ?? null) }}
      <span v-if="ram && current?.total_ram && last?.ram != null">
        ≈ {{ amount(last.ram * current.total_ram / 1e11) }} / {{ memory(current.total_ram) }}
      </span>
    </div>
    <svg
      viewBox="0 0 270 60" preserveAspectRatio="none" aria-hidden="true"
      @pointermove="inspect" @pointerleave="active = null"
    >
      <defs>
        <linearGradient :id="id" x2="0" y2="1">
          <stop stop-color="var(--chart)" stop-opacity=".36" />
          <stop offset="1" stop-color="var(--chart)" stop-opacity="0" />
        </linearGradient>
      </defs>
      <path d="M0 17 H270 M0 37 H270" stroke="var(--line)" stroke-dasharray="3 4" fill="none" />
      <g v-for="(path, i) in paths" :key="i">
        <path :d="path.line + path.area" :fill="`url(#${id })`" />
        <path
          :d="path.line" stroke="var(--chart)" stroke-linecap="round" stroke-linejoin="round"
          stroke-width="1.8" fill="none" vector-effect="non-scaling-stroke"
        />
      </g>
      <line v-if="active !== null && point" :x1="point.x" :x2="point.x" y1="0" y2="60" stroke="var(--chart)" opacity=".6" />
      <circle v-if="point" :cx="point.x" :cy="point.y" r="2.5" fill="var(--chart)" />
    </svg>
    <div v-if="point && active !== null" class="reading">
      −{{ Math.round(point.age / 1000) }} с · {{ percent(point.value) }}
    </div>
  </div>
</template>

<style scoped>
.label span { margin-left:auto; color:var(--wl-text-3); font-size:12px }

.metric { padding:16px 18px 0; min-width:0; position:relative; overflow:hidden }
.label { font-size:13px; font-weight:500; color:var(--wl-text-2); gap:8px }
.label :deep(svg), .reading { color:var(--chart) }
.value { font-weight:600; font-size:27px; line-height:1.15; margin-top:6px; letter-spacing:-.9px }
.value span { font-size:15px; letter-spacing:0; color:var(--wl-text-2); font-weight:500; padding-left:3px }
.metric>svg { margin:0 -11px; display:block; width:calc(100% + 22px); height:56px; cursor:crosshair; overflow:visible }
.reading { position:absolute; top:44px; right:12px; font-size:12px; background:var(--wl-bg-raised) }
</style>
