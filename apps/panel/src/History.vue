<script setup lang="ts">
import type { Archive } from './history'
import { WlButton } from 'legato-ui'
import { computed, nextTick, ref, shallowRef } from 'vue'
import { compare, getArchive, load, path } from './history'
import LoadDetails from './LoadDetails.vue'
import { percent } from './selection'

const container = ref<HTMLElement>()
const data = shallowRef<Archive>()
const loading = ref(false)
const error = ref('')
const cursor = ref(0)
const rows = computed(() => data.value?.rows ?? [])
const row = computed(() => rows.value[cursor.value])
const delta = computed(() => compare(rows.value, cursor.value))
const series = computed(() => (['cpu_pct', 'group_cpu_pct', 'gpu_pct'] as const).map((k, i) => ({
  title: ['Весь CPU', 'Группа', 'GPU'][i], color: ['primary', 'third', 'secondary'][i],
  path: path(rows.value, k), load: percent(load(row.value?.[k])),
})))
const time = (utc?: string) => utc ? new Date(utc).toLocaleTimeString('ru-RU') : ''
const date = (id: string) => new Date(Number(id.slice(0, -6))).toLocaleString('ru-RU')

async function show(file: string | null = null, at: number | null = null) {
  if (loading.value)
    return
  error.value = ''
  loading.value = true
  try {
    const result = await getArchive(file, at)
    data.value = result
    await nextTick()
    if (!file && result.file)
      container.value?.scrollIntoView({ block: 'start' })
    cursor.value = Math.max(0, Math.min(result.rows.length - 1, (at ?? result.marks.at(-1) ?? result.count) - result.start))
  }
  catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  }
  finally {
    loading.value = false
  }
}
function point(e: MouseEvent) {
  const rect = (e.currentTarget as SVGElement).getBoundingClientRect()
  cursor.value = Math.round((e.clientX - rect.left) / rect.width * (rows.value.length - 1))
}
</script>

<template>
  <section ref="container" class="surface past">
    <div class="row spread">
      <h2>История и зависания</h2>
      <WlButton :disabled="loading" @click="show()">
        {{ loading ? 'Открываем…' : data ? 'Обновить историю' : 'Открыть историю' }}
      </WlButton>
    </div>
    <p v-if="error" role="alert">
      {{ error }}
    </p>
    <p v-else-if="!data || !data.file" class="muted">
      {{ data ? 'Пока нет записей.' : 'Отметь зависание во время записи, чтобы вернуться к нему здесь.' }}
    </p>
    <template v-else>
      <div class="row tools">
        <select aria-label="Запись" :value="data.file" :disabled="loading" @change="show(($event.target as HTMLSelectElement).value)">
          <option v-for="id in data.files" :key="id" :value="id">
            {{ date(id) }}
          </option>
        </select>
        <button class="link" :disabled="!data.start || loading" @click="show(data.file, Math.max(0, data.start - 60))">
          ← Раньше
        </button>
        <button class="link" :disabled="data.start + rows.length >= data.count || loading" @click="show(data.file, data.start + rows.length + 60)">
          Позже →
        </button>
        <select v-if="data.marks.length" aria-label="Метки" :value="-1" @change="show(data.file, Number(($event.target as HTMLSelectElement).value))">
          <option disabled :value="-1">
            Метки · {{ data.marks.length }}
          </option>
          <option v-for="(m, i) in data.marks" :key="m" :value="m">
            Зависание {{ i + 1 }} · № {{ m + 1 }}
          </option>
        </select>
      </div>
      <template v-if="row">
        <div class="row tools">
          <strong>{{ time(row.shiftapp_utc) }} · {{ row.game === '1' ? 'Игра' : 'Работа' }}</strong>
          <span v-for="s in series" :key="s.color" :style="{ color: `var(--${s.color})` }">{{ s.title }} {{ s.load }}</span>
          <span v-if="row.mark === '1'" class="flag">Метка зависания</span>
        </div>
        <svg :viewBox="`0 0 ${Math.max(1, rows.length - 1)} 100`" preserveAspectRatio="none" @click="point">
          <path v-for="s in series" :key="s.color" :d="s.path" :stroke="`var(--${s.color})`" />
          <line v-for="m in data.marks" :key="m" :x1="m - data.start" :x2="m - data.start" y2="100" stroke="var(--amber)" />
          <line :x1="cursor" :x2="cursor" y2="100" stroke="currentColor" />
        </svg>
        <input v-model.number="cursor" type="range" aria-label="Момент записи" min="0" :max="rows.length - 1">
        <div class="row spread muted">
          {{ time(rows[0]?.shiftapp_utc) }}
          <span>Свободно ОЗУ · {{ row.ram_available_mib ?? '—' }} МиБ</span>
          {{ time(rows.at(-1)?.shiftapp_utc) }}
        </div>
        <LoadDetails :data="row" />
        <template v-if="delta">
          <h3>Работа → Игра · {{ time(delta.time) }} · по {{ delta.n }} замеров</h3>
          <div class="row tools">
            <span v-for="metric in delta.metrics" :key="metric.label">{{ metric.label }} {{ percent(metric.before) }} → {{ percent(metric.after) }}</span>
          </div>
          <p v-if="delta.ram.every(n => n !== null)" class="muted">
            ОЗУ группы · {{ delta.ram[0] }} → {{ delta.ram[1] }} МиБ
          </p>
          <p v-if="delta.changed" class="flag">
            Число процессов изменилось. Сравнивай с учётом состава группы.
          </p>
        </template>
        <p v-else class="muted">
          Для сравнения начни запись в «Работе» и открой участок с переходом в «Игру». Нужно хотя бы по три замера с каждой стороны.
        </p>
      </template>
    </template>
  </section>
</template>

<style scoped>
.past { margin-top:14px; padding:16px 20px; font-size:13px }
.tools { gap:16px; flex-wrap:wrap; margin:14px 0 }
select { background:var(--soft); color:var(--wl-text); border:1px solid var(--line); padding:6px 10px; border-radius:7px }
h3,p { margin-top:12px }
.flag,[role=alert] { color:var(--amber) }
svg { width:100%; height:110px; background:repeating-linear-gradient(var(--line) 0 1px,transparent 1px 25%); cursor:crosshair }
path,line { vector-effect:non-scaling-stroke; stroke-width:1.6; fill:none; pointer-events:none }
input { width:100%; accent-color:var(--mode) }
</style>
