<script setup lang="ts">
import type { Frame } from './diagnosticSources'
import type { Incident, Row } from './history'
import type { Metric } from './timeline'
import { computed, ref } from 'vue'
import { sourceCurve } from './diagnosticSources'
import { timestamp } from './history'
import { percent } from './selection'
import { axis, curve, incidentTitle, metrics, reading, time } from './timeline'

const props = defineProps<{
  rows: Row[]
  frames: Frame[]
  cursor: number
  start: number
  events: Incident[]
  docker: boolean
  source?: string
}>()
const emit = defineEmits<{ select: [index: number] }>()
const shown = ref<Metric[]>(['gpu', 'disk'])
const scale = computed(() => axis(props.rows))
const current = computed(() => props.rows[props.cursor]!)
const here = computed(() => scale.value.x(timestamp(current.value)))
const series = computed(() => (Object.keys(metrics) as Metric[]).map((key) => {
  const points = props.rows.map(r => ({ at: timestamp(r), value: reading(r, key) }))
  return { key, title: metrics[key], missing: points.every(p => p.value === null), ...curve(points, scale.value.x) }
}))
const selected = computed(() => props.source
  ? curve(sourceCurve(props.frames, props.source, props.docker), scale.value.x, props.docker ? 3800 : 2500)
  : null)
const sourceValue = computed(() => props.frames[props.cursor]?.sources.find(s => s.id === props.source)?.cpu)
const ticks = computed(() => {
  const n = Math.min(5, Math.max(1, Math.floor(scale.value.duration / 1000)))
  const start = Date.parse(props.rows[0]!.shiftapp_utc)
  return Array.from({ length: n + 1 }, (_, i) =>
    time(new Date(start + scale.value.duration * i / n).toISOString(), scale.value.duration < 2000))
})
const marks = computed(() => props.events.flatMap((e) => {
  const row = props.rows[e.at - props.start]
  return row ? [{ event: e, x: scale.value.x(timestamp(row)) }] : []
}))
function toggle(key: Metric) {
  shown.value = shown.value.includes(key) ? shown.value.filter(k => k !== key) : [...shown.value, key]
}
function move(event: PointerEvent) {
  const plot = event.currentTarget as HTMLElement
  if (event.type === 'pointerdown') {
    if (event.button !== 0)
      return
    plot.setPointerCapture(event.pointerId)
  }
  else if (!plot.hasPointerCapture(event.pointerId)) {
    return
  }
  const rect = plot.getBoundingClientRect()
  emit('select', scale.value.nearest((event.clientX - rect.left) / rect.width))
}
function step(amount: number) {
  emit('select', Math.min(props.rows.length - 1, Math.max(0, props.cursor + amount)))
}
</script>

<template>
  <div class="timeline">
    <div class="legend row">
      <template v-for="s in series" :key="s.key">
        <span v-if="s.key === 'cpu'"><i />CPU <b>{{ percent(reading(current, s.key)) }}</b></span>
        <button
          v-else :style="{ '--ink': `var(--${s.key})` }"
          :aria-pressed="shown.includes(s.key) && !s.missing" :disabled="s.missing"
          :title="s.missing ? 'В этом участке нет замеров' : 'Показать или скрыть линию'"
          @click="toggle(s.key)"
        >
          <i />{{ s.title }} <b>{{ percent(reading(current, s.key)) }}</b>
        </button>
      </template>
    </div>
    <div class="plot" @pointerdown="move" @pointermove="move">
      <div v-for="n in [0, 25, 50, 75, 100]" :key="n" class="grid-line" :style="{ bottom: `${n}%` }">
        <span>{{ n }}%</span>
      </div>
      <div v-for="zone in scale.games" :key="zone.left" class="zone" :style="{ left: `${zone.left}%`, width: `${zone.right - zone.left}%` }">
        <span v-if="zone.right - zone.left >= 10">Игра</span>
      </div>
      <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
        <g v-for="s in series" :key="s.key" :style="{ color: `var(--${s.key})` }">
          <path v-if="s.key === 'cpu'" :d="s.area" fill="currentColor" opacity=".08" />
          <path v-if="s.key === 'cpu' || shown.includes(s.key)" class="line" :class="{ dashed: s.key !== 'cpu' }" :d="s.line" />
        </g>
        <path v-if="selected" class="line" :d="selected.line" style="color:var(--track)" />
      </svg>
      <template v-for="s in series" :key="s.key">
        <template v-if="s.key === 'cpu' || shown.includes(s.key)">
          <i v-for="(dot, i) in s.dots" :key="i" class="dot" :style="{ left: `${dot.x}%`, top: `${dot.y}%`, background: `var(--${s.key})` }" />
          <i v-if="reading(current, s.key) !== null" class="dot focus" :style="{ left: `${here}%`, bottom: `${reading(current, s.key)}%`, background: `var(--${s.key})` }" />
        </template>
      </template>
      <i v-for="(dot, i) in selected?.dots" :key="i" class="dot" :style="{ left: `${dot.x}%`, top: `${dot.y}%` }" />
      <div v-for="({ event, x }, i) in marks" :key="i" class="event" :class="event.kind" :title="incidentTitle(event)" :style="{ left: `${x}%` }" />
      <div class="cursor" :style="{ left: `${here}%` }" />
      <i v-if="sourceValue != null" class="dot focus" :style="{ left: `${here}%`, bottom: `${sourceValue}%` }" />
    </div>
    <div class="row spread ticks">
      <span v-for="(t, i) in ticks" :key="i">{{ t }}</span>
    </div>
    <input
      type="range" aria-label="Момент записи" :aria-valuetext="time(current.shiftapp_utc, true)" min="0" :max="scale.duration"
      :value="here / 100 * scale.duration" @input="emit('select', scale.nearest(Number(($event.target as HTMLInputElement).value) / scale.duration))"
      @keydown.left.prevent="step(-1)" @keydown.right.prevent="step(1)" @keydown.up.prevent="step(1)" @keydown.down.prevent="step(-1)"
    >
  </div>
</template>

<style scoped>
.timeline { --cpu:var(--work); --gpu:var(--secondary); --group:var(--third); --ram:#d6abea; --vram:#e4cb72 }
:global(:root[data-wl-theme="legato"] .timeline) { --ram:#854b8c; --vram:#82630c }
.legend { flex-wrap:wrap; gap:4px 10px; margin:8px 0 23px }
.legend>* { display:flex; align-items:center; gap:6px; padding:4px 7px; border-radius:7px; border:1px solid transparent; font-size:12px; white-space:nowrap }
.legend b { font-weight:600; min-width:32px }
.legend i { width:14px; border-top:2px dashed var(--ink) }
.legend span i { border-top:3px solid var(--cpu) }
.legend button { color:var(--wl-text-2) }
.legend [aria-pressed="true"],.legend button:hover:enabled { border-color:var(--line); color:var(--wl-text); background:var(--soft) }
.legend [aria-pressed="false"] i { opacity:.44 }
@media (max-width:1000px) {
  .legend { column-gap:4px }
  .legend>* { gap:4px; padding-inline:4px }
  .legend b { min-width:0 }
  .legend i { width:10px }
}
.plot { position:relative; height:clamp(108px,17vh,160px); margin:0 10px 0 39px; cursor:crosshair; user-select:none; touch-action:pan-y }
.plot>* { position:absolute; pointer-events:none }
.grid-line { width:100%; height:1px; background:var(--line) }
.grid-line span { position:absolute; white-space:nowrap; right:calc(100% + 7px); transform:translateY(-50%); font-size:11px; color:var(--wl-text-3) }
.zone { height:100%; background:color-mix(in srgb,var(--game) 8%,transparent); border-inline:1px dashed color-mix(in srgb,var(--game) 62%,transparent); text-align:center }
.zone span { position:relative; top:-18px; font-size:11px; color:var(--game) }
svg { width:100%; height:100%; overflow:visible }
.line { stroke:currentColor; stroke-width:1.8px; vector-effect:non-scaling-stroke; fill:none; stroke-linejoin:round; stroke-linecap:round }
.dashed { stroke-dasharray:4 4; stroke-width:1.4px }
.cursor,.event.mark,.event.gap { border-left:1px dashed currentColor; height:100% }
.event { width:4px; height:5px; background:var(--amber); top:-6px; transform:translateX(-50%); border-radius:4px }
.event.work,.event.game { display:none }
.event.frame { top:0; height:100%; border-radius:0; width:2px; opacity:.58 }
.event.disk,.event.disk_latency { background:var(--disk) }
.event.mark,.event.gap { background:none; top:0; color:var(--amber); border-radius:0; width:0 }
.event.mark::before { content:''; display:block; width:7px; height:7px; transform:translate(-4px,-7px) rotate(45deg); background:currentColor }
.dot { height:4px; width:4px; border-radius:50%; transform:translate(-50%,-50%); background:var(--track) }
.dot.focus { height:8px; width:8px; transform:translate(-50%,50%); border:1px solid var(--wl-bg-raised) }
.ticks { margin:8px 6px 0 35px; font-size:11px; color:var(--wl-text-3) }
input { display:block; width:calc(100% - 35px); margin:1px 0 0 32px; accent-color:var(--track); cursor:ew-resize; height:18px }
</style>
