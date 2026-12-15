<script setup lang="ts">
import { computed, ref } from 'vue'
import { WlIcon } from 'legato-ui'
import { amount } from './model'

const props = defineProps<{ id: 'cpu' | 'memory' | 'gpu'; title: string; color: string;
  value: number; period: string }>()
const isMemory = computed(() => props.id === 'memory')
const active = ref<number | null>(null)
const series = computed(() => {
  const cpu = props.id === 'cpu'
  let seed = (cpu ? 11 : isMemory.value ? 78 : 67) * Number(props.period)
  const random = () => ((seed = seed * 16807 % 2147483647) / 2147483647)
  return Array.from({ length: 77 }, (_, i) => {
    const r = random()
    const v = isMemory.value ? 36 + 1.15 * Math.sin(i * .19) + r * .8 + (i > 34 ? 1.9 : 0)
      : cpu ? 21 + 5.5 * Math.sin(i * .51) + 4 * Math.sin(i * .13) + 16 * r ** 2 + 26 * (r > .94 ? 1 : 0)
        : 8 + r * 5 + (i > 25 && i < 53 ? 6 : 0) + (r > .88 ? 8 + 25 * r ** 3 : 0)
    const value = i === 76 ? props.value : v
    return { x: i * 3.5 + 2, y: 58 - value * (isMemory.value ? .85 : .76), value }
  })
})
const line = computed(() => 'M' + series.value.map(p => p.x + ' ' + p.y.toFixed(1)).join('L'))
const point = computed(() => series.value[active.value ?? 76]!)
function inspect(e: PointerEvent) {
  const rect = (e.currentTarget as SVGElement).getBoundingClientRect()
  active.value = Math.max(0, Math.min(76, Math.round((e.clientX - rect.left) / rect.width * 76)))
}
</script>

<template>
  <div class="metric surface" :style="{ '--chart': 'var(--' + color + ')' }">
    <div class="row label"><WlIcon :name="id" :size="17"/>{{ title }}</div>
    <div class="value">
      {{ amount(value, isMemory ? 1 : 0) }}<span v-if="isMemory"> / 64 ГБ</span><span v-else>%</span>
    </div>
    <svg viewBox="0 0 270 60" preserveAspectRatio="none" aria-hidden="true"
      @pointermove="inspect" @pointerleave="active = null">
      <defs>
        <linearGradient :id="id" x2="0" y2="1">
          <stop stop-color="var(--chart)" stop-opacity=".36"/>
          <stop offset="1" stop-color="var(--chart)" stop-opacity="0"/>
        </linearGradient>
      </defs>
      <path d="M0 17 H270 M0 37 H270" stroke="var(--line)" stroke-dasharray="3 4" fill="none"/>
      <path :d="line + ' L268 60 L2 60Z'" :fill="'url(#' + id + ')'"/>
      <path :d="line" stroke="var(--chart)" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.8" fill="none"/>
      <line v-if="active !== null" :x1="point.x" :x2="point.x" y1="0" y2="60" stroke="var(--chart)" opacity=".6"/>
      <circle :cx="point.x" :cy="point.y" r="3.1" fill="var(--chart)" />
    </svg>
    <div class="reading" v-if="active !== null">
      −{{ Math.round((76 - active) / 76 * Number(period) * 60) }} с ·
      {{ amount(point.value, 1) }}{{ isMemory ? ' ГБ' : '%' }}
    </div>
  </div>
</template>

<style scoped>
.metric { padding:16px 18px 0; min-width:0; position:relative; overflow:hidden }
.label { font-size:13px; font-weight:500; color:var(--wl-text-2); gap:8px }
.label :deep(svg), .reading { color:var(--chart) }
.value { font-weight:600; font-size:27px; line-height:1.15; margin-top:6px; letter-spacing:-.9px }
.value span { font-size:15px; letter-spacing:0; color:var(--wl-text-2); font-weight:500; padding-left:3px }
.metric>svg { margin:0 -11px; display:block; width:calc(100% + 22px); height:56px; cursor:crosshair; overflow:visible }
.reading { position:absolute; top:44px; right:12px; font-size:12px; background:var(--wl-bg-raised) }
</style>
