<script setup lang="ts">
import type { Frame, Source } from './diagnosticSources'
import { computed } from 'vue'
import { memory } from './diagnosticSources'
import { amount, percent } from './selection'
import { time } from './timeline'

const props = defineProps<{
  docker: boolean
  available: boolean
  frame: Frame
  utc: string
  age: number
  pinned?: Source
}>()
const emit = defineEmits<{ pin: [source: Source] }>()
const heading = computed(() => props.docker ? 'Нагрузка контейнеров' : 'Самые активные ветки')
</script>

<template>
  <div class="sources">
    <div class="row spread head">
      <h3>{{ heading }}</h3>
      <span v-if="docker && frame.sources.length && age >= 50" class="muted">Замер Docker на {{ amount(age / 1000) }} с раньше</span>
      <output>{{ time(utc, true) }}</output>
    </div>
    <p v-if="docker && !available" class="muted">
      В этой записи ещё нет статистики Docker. Она доступна с версии 0.15.
    </p>
    <template v-else>
      <p v-if="frame.note" class="muted">
        {{ frame.note }}
      </p>
      <template v-if="frame.sources.length">
        <div class="list" :class="{ scroll: docker }">
          <div class="labels">
            <span>{{ docker ? 'Проект · контейнер' : 'Проект · процесс' }}</span>
            <span>CPU всего ПК</span><span>{{ docker ? 'Память' : 'Выделено' }}</span>
          </div>
          <button
            v-for="s in frame.sources" :key="s.id" :aria-pressed="pinned?.id === s.id"
            :title="s.detail" @click="emit('pin', s)"
          >
            <span>{{ s.title }} <small v-if="s.paused">Пауза</small></span>
            <span class="row bar">
              <i><i v-if="s.cpu !== null" :style="{ width: `${s.cpu}%` }" /></i>
              <b>{{ percent(s.cpu) }}</b>
            </span>
            <span>{{ memory(s.memory) }}</span>
          </button>
        </div>
        <p class="muted">
          {{ docker ? 'Выбери контейнер для графика. Его нагрузка уже входит в WSL. На паузе память остаётся занятой.'
            : 'Выбери ветку, чтобы увидеть её вклад в CPU. Пропуски на линии означают, что ветка не попала в тройку.' }}
        </p>
      </template>
      <p v-else-if="!docker" class="muted">
        На этот момент нет данных по веткам процессов.
      </p>
    </template>
  </div>
</template>

<style scoped>
.sources { border-top:1px solid var(--line); padding-top:11px; margin-top:12px }
.head { margin-bottom:6px; flex-wrap:wrap }
.head span { font-size:12px; margin-left:auto }
output { color:var(--track); font-weight:600; font-size:14px }
h3 { font-size:15px }
.scroll { max-height:236px; overflow:auto; scrollbar-width:thin; scrollbar-gutter:stable }
.list>* { display:grid; grid-template-columns:minmax(0,1.65fr) minmax(105px,1fr) 91px; align-items:center; gap:14px; padding:7px 9px; text-align:right; width:100% }
.list>*>:first-child { text-align:left; overflow-wrap:anywhere }
.labels { position:sticky; top:0; background:var(--wl-bg-raised); z-index:1; color:var(--wl-text-3); font-size:11.5px }
button { border-radius:8px }
button:hover { background:var(--soft) }
button[aria-pressed="true"] { background:color-mix(in srgb,var(--track) 9%,transparent); color:var(--track); font-weight:600 }
small { font-size:11px; margin-left:5px; color:var(--wl-text-2); background:var(--wl-bg-hover); border-radius:5px; padding:2px 6px; font-weight:500 }
.bar i { display:block; height:5px; background:var(--wl-border); border-radius:4px; flex:1 }
.bar i i { background:var(--wl-text-3) }
[aria-pressed="true"] .bar i i { background:var(--track) }
b { font-weight:600; min-width:50px }
p { margin-top:7px; font-size:12px; line-height:1.45 }
</style>
