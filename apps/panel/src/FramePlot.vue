<script setup lang="ts">
import type { Incident, Row } from './history'
import { computed } from 'vue'
import { coincident, contrast, peak, rolling, stats } from './frameStats'
import { timestamp } from './history'
import { amount, percent } from './selection'
import { axis, time } from './timeline'

const props = defineProps<{ rows: Row[], cursor: number, events: Incident[] }>()
const emit = defineEmits<{ select: [index: number], pick: [at: number] }>()
const row = computed(() => props.rows[props.cursor]!)
const point = computed(() => stats([row.value]))
const recent = computed(() => rolling(props.rows, props.cursor))
const around = computed(() => coincident(props.rows, props.cursor))
const change = computed(() => contrast(props.rows, props.cursor))
const scale = computed(() => axis(props.rows))
const drops = computed(() => props.events.filter(e => e.kind === 'frame').sort((a, b) => (b.value ?? 0) - (a.value ?? 0)))
const ceiling = computed(() => Math.max(60, ...props.rows.map(r => peak(r) ?? 0)))
const bars = computed(() => props.rows.flatMap((r, i) => {
  const value = peak(r)
  if (value === null)
    return []
  return [{ i, value, left: scale.value.x(timestamp(r)), height: value / ceiling.value * 100 }]
}))
function select(e: MouseEvent) {
  const rect = (e.currentTarget as HTMLElement).getBoundingClientRect()
  emit('select', scale.value.nearest((e.clientX - rect.left) / rect.width))
}
function choose(e: Event) {
  const list = e.target as HTMLSelectElement
  emit('pick', Number(list.value))
  list.value = '-1'
}
const note = computed(() => {
  switch (row.value.frame_state) {
    case 'missing': return 'Не найден shift-fps.exe или PresentMon. Распакуй сборку целиком.'
    case 'failed': return 'Сборщик кадров остановился. Начни новую запись.'
    case 'denied': return 'В этом замере не было разрешения на сбор FPS.'
    case 'lost': return 'Часть событий потеряна. Кадры этого замера пропущены.'
    case 'starting': return 'Подключаем сборщик кадров…'
    case 'waiting': return 'Ждём данные о кадрах активного окна. Оставь игру на переднем плане.'
    default: return 'В этом замере нет данных о кадрах.'
  }
})
const fmt = (n: number | null) => n === null ? '—' : amount(Math.round(n * 10) / 10)
</script>

<template>
  <section v-if="row.frame_state || bars.length || drops.length" class="pace" aria-label="Время кадра">
    <div class="row heading">
      <b>{{ row.foreground_exe || 'Активное окно' }}</b>
      <template v-if="point.count">
        <strong>{{ fmt(point.fps) }} {{ row.frame_state === 'displayed' ? 'FPS на экране' : 'Present/с' }}</strong>
        <span title="Средняя частота для 1% самых медленных кадров за последние 10 замеров. Нужно от 100 кадров.">1% Low <b>{{ fmt(recent.low) }}</b></span>
        <span>Пик <b>{{ fmt(peak(row)) }} мс</b></span>
      </template>
      <select v-if="drops.length" aria-label="Длинные кадры" :value="-1" @change="choose">
        <option disabled :value="-1">
          Просадки · {{ drops.length }}
        </option>
        <option v-for="e in drops" :key="e.at" :value="e.at">
          {{ time(e.utc) }} · {{ fmt(e.value) }} мс
        </option>
      </select>
    </div>
    <p v-if="!point.count" class="muted">
      {{ note }}
    </p>
    <template v-if="bars.length">
      <div class="strip" aria-hidden="true" @click="select">
        <span>{{ Math.ceil(ceiling) }}</span><span>мс</span>
        <i v-for="b in bars" :key="b.i" :class="{ slow: b.value >= 50 }" :style="{ left: `${b.left }%`, height: `${b.height }%` }" />
        <div :style="{ left: `${scale.x(timestamp(row)) }%` }" />
      </div>
      <p class="muted">
        <template v-if="row.frame_state === 'live'">
          Старая запись DXGI. Известна только частота подачи кадров. Сколько из них появилось на экране, определить нельзя.
        </template>
        <template v-else>
          PresentMon · Самый долгий показ кадра за замер. Оранжевые столбики — от 50 мс.
        </template>
        Для 1% Low нужно от 100 кадров за последние 10 замеров.
      </p>
    </template>
    <div v-if="around" class="context">
      <b>Конец интервала · {{ time(around.ended, true) }}</b> · Кадров от 50 мс за замер · {{ point.slow }}
      <p>Во время просадки · CPU {{ percent(around.cpu) }} · GPU {{ percent(around.gpu) }} · C: {{ percent(around.disk) }}</p>
      <p v-if="around.process">
        Больше всего CPU · {{ around.process.title }} · {{ percent(around.process.cpu) }}
      </p>
      <p v-if="around.docker">
        Docker · {{ around.docker.title }} · {{ percent(around.docker.cpu) }} · замер в {{ time(new Date(Date.parse(row.shiftapp_utc) + around.docker.at - timestamp(row)).toISOString()) }}
      </p>
      <p class="muted">
        Замеров за интервал · {{ around.count }}. Совпадение по времени не доказывает причину.
      </p>
    </div>
    <p v-if="change" class="compare">
      {{ change.app }} · {{ change.toGame ? 'Работа → Игра' : 'Игра → Работа' }} · по {{ change.n }} замеров ·
      {{ change.source === 'displayed' ? 'FPS на экране' : 'Present/с' }} {{ fmt(change.before.fps) }} → {{ fmt(change.after.fps) }} ·
      1% Low {{ fmt(change.before.low) }} → {{ fmt(change.after.low) }} ·
      кадров от 50 мс {{ change.before.slow }} → {{ change.after.slow }}
    </p>
  </section>
</template>

<style scoped>
.pace { margin:10px 0; padding:10px 0; border-block:1px solid var(--line); font-size:12px; font-variant-numeric:tabular-nums }
.heading { gap:6px 16px; flex-wrap:wrap }
strong { color:var(--track); font-size:15px }
select { color:var(--wl-text); background:var(--soft); margin-left:auto; padding:4px 8px; border-radius:7px; border:1px solid var(--line); font:inherit }
.strip { position:relative; height:54px; margin:10px 10px 7px 39px; background:var(--soft); cursor:crosshair }
.strip span { position:absolute; right:calc(100% + 6px); white-space:nowrap; font-size:10px; color:var(--wl-text-3) }
.strip span+span { bottom:0 }
.strip i,.strip div { position:absolute; bottom:0; transform:translateX(-50%); pointer-events:none }
.strip i { width:clamp(2px,.32vw,5px); background:var(--track); min-height:2px; opacity:.75; border-radius:2px 2px 0 0 }
.strip i.slow { background:var(--amber); opacity:1 }
.strip div { height:100%; width:1px; background:var(--wl-text) }
.context { margin-top:9px; background:var(--soft); border-left:3px solid var(--amber); border-radius:5px; padding:8px 12px }
p { margin:4px 0 0; line-height:1.5 }
.compare { margin-top:8px; color:var(--wl-text-2) }
</style>
