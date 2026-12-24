<script setup lang="ts">
import type { Details } from './history'
import { ScanLine } from '@lucide/vue'
import { WlButton } from 'legato-ui'
import { computed, ref, shallowRef, watch } from 'vue'
import { memory } from './diagnosticSources'
import { busy, current, game, navigate } from './model'
import { consumers, preview } from './outside'
import { percent } from './selection'

const props = defineProps<{ archive?: Details }>()
const recording = computed(() => current.value?.diagnostics?.recording)
const result = shallowRef<Details>()
const pending = ref(false)
const error = ref('')
const time = ref('')
const reading = computed(() => props.archive ?? (recording.value ? current.value?.diagnostics?.latest : result.value))
const report = computed(() => reading.value && consumers(reading.value))
let generation = 0
watch(recording, () => {
  generation++
  result.value = undefined
  error.value = ''
  pending.value = false
})
async function sample() {
  const token = ++generation
  pending.value = true
  error.value = ''
  result.value = undefined
  try {
    const value = await preview(current.value?.game_since)
    if (token === generation && game.value) {
      result.value = value
      time.value = new Date().toLocaleTimeString('ru-RU')
    }
  }
  catch (e) {
    if (token === generation)
      error.value = String(e)
  }
  finally {
    if (token === generation)
      pending.value = false
  }
}
</script>

<template>
  <section class="outside" :class="{ surface: !archive }" aria-label="Вне игровой группы">
    <div class="row spread top">
      <div>
        <h2>Вне игровой группы</h2>
        <span class="muted">
          {{ archive ? 'В момент замера' : recording ? 'По данным диагностики' : result ? `Замер в ${ time}` : 'Разовая проверка без записи' }}
          · от 1% CPU
        </span>
      </div>
      <WlButton v-if="!archive && !recording" size="sm" variant="secondary" :disabled="busy || pending" @click="sample">
        <span class="row action"><ScanLine :size="15" />{{ pending ? 'Измеряем…' : result ? 'Проверить ещё раз' : 'Проверить фон' }}</span>
      </WlButton>
    </div>
    <p v-if="error" role="alert">
      {{ error }}
    </p>
    <template v-if="report">
      <div v-for="item in report.items" :key="item.id + item.name" class="consumer">
        <div>
          <strong>{{ item.project || item.name }}</strong>
          <small>{{ item.project ? `${item.name } · ` : '' }}{{ item.id.length === 12 ? 'Docker' : `PID ${ item.id}` }}{{ item.build ? ' · сборка или тест' : '' }}</small>
          <span class="why">{{ item.reason }}</span>
        </div>
        <div class="usage">
          <strong>{{ percent(item.cpu) }}</strong>
          <small>{{ memory(item.ram) }}</small>
        </div>
        <button
          v-if="item.source" class="link" :aria-label="`Найти ${item.project || item.name} в ${item.source === 'docker' ? 'Docker' : item.source === 'apps' ? 'приложениях' : 'проектах'}`"
          @click="navigate(item.source, `search:${ item.source === 'docker' ? item.name : item.project || item.name}`)"
        >
          {{ item.source === 'docker' ? 'Docker' : item.source === 'apps' ? 'Правила' : 'Проекты' }} →
        </button>
      </div>
      <p v-if="!report.items.length && !report.notes.length" class="muted">
        Вне группы нет источников с нагрузкой от 1% CPU.
      </p>
      <p v-if="report.notes.length" class="muted">
        {{ report.notes.join(' · ') }}
      </p>
      <p v-if="report.items.length" class="muted">
        До 5 процессов и 4 контейнеров. Нагрузка Docker может входить в WSL.
        <template v-if="game && report.items.some(i => i.source)">
          Правила меняются в «Работе».
        </template>
      </p>
    </template>
    <p v-else-if="recording && !archive" class="muted">
      Ждём замеры…
    </p>
  </section>
</template>

<style scoped>
.outside { margin-top:14px; padding:16px 18px; font-size:13px }
.outside:not(.surface) { border:1px solid var(--line); border-radius:14px; margin-bottom:14px }
.top { flex-wrap:wrap; gap:10px }
.action { gap:7px }
h2 { margin:0 0 3px; font-size:16px }
.consumer { display:grid; grid-template-columns:minmax(0,1fr) auto 85px; gap:14px; padding:10px 0; margin-top:8px; border-top:1px solid var(--line); align-items:center }
.consumer > div { overflow-wrap:anywhere }
small { font-size:12px; color:var(--wl-text-3); margin-left:8px }
.why { display:block; color:var(--wl-text-2); margin-top:3px }
.usage { text-align:right; font-variant-numeric:tabular-nums }
.usage strong { color:var(--mode) }
.usage small { display:block; margin:2px 0 0 }
.link { text-align:right }
p { margin:10px 0 0 }
</style>
