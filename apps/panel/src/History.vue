<script setup lang="ts">
import type { Source } from './diagnosticSources'
import { ChevronLeft, ChevronRight, Radio } from '@lucide/vue'
import { WlButton } from 'legato-ui'
import { computed, ref, shallowRef, watch } from 'vue'
import Background from './Background.vue'
import { frames, memory, mib } from './diagnosticSources'
import DriveReading from './DriveReading.vue'
import FramePlot from './FramePlot.vue'
import { compare, timestamp } from './history'
import LoadDetails from './LoadDetails.vue'
import { fromHistory } from './outside'
import { percent } from './selection'
import SourceTable from './SourceTable.vue'
import { incidentTitle, time } from './timeline'
import Timeline from './Timeline.vue'
import { useHistory } from './useHistory'

const props = defineProps<{ recording: boolean, files: number, samples: number }>()
const { data, loading, error, live, following, cursor, rows, row, show, jump, select, resume } = useHistory(props)
const docker = ref(false)
const pin = shallowRef<Source>()
const readings = computed(() => frames(rows.value, docker.value))
const frame = computed(() => readings.value[cursor.value])
const source = computed(() => frame.value?.sources.find(s => s.id === pin.value?.id))
const events = computed(() => data.value?.events ?? [])
const here = computed(() => (data.value?.start ?? 0) + cursor.value)
const highlights = computed(() => {
  const nearby = [...events.value].sort((a, b) => Math.abs(a.at - here.value) - Math.abs(b.at - here.value))
  return nearby.slice(0, 3).sort((a, b) => a.at - b.at)
})
const delta = computed(() => compare(rows.value, cursor.value))
const outside = computed(() => fromHistory(rows.value, cursor.value))
const date = (id: string) => new Date(Number(id.slice(0, -6))).toLocaleString('ru-RU')

function primary() {
  pin.value = frame.value?.sources[0]
}
watch([docker, () => data.value?.file, () => data.value?.session], primary)
watch(frame, (next) => {
  if (!pin.value && next?.sources.length)
    primary()
})
function pick(at: number) {
  pin.value = undefined
  jump(at)
  if (at === here.value)
    primary()
}
function page(offset: number) {
  const d = data.value
  if (d?.file) {
    const at = offset < 0 ? d.start - 1 : d.start + rows.value.length
    void show(d.file, at)
  }
}
</script>

<template>
  <section class="surface past">
    <div class="row spread controls">
      <h2>История происшествий</h2>
      <div class="row">
        <span v-if="following" class="on row"><Radio :size="14" />Сейчас</span>
        <WlButton v-else-if="recording" size="sm" variant="secondary" @click="resume">
          К текущим замерам
        </WlButton>
        <WlButton size="sm" variant="secondary" :disabled="loading && !live" @click="show()">
          {{ live || !data ? 'Открыть историю' : 'Обновить историю' }}
        </WlButton>
      </div>
    </div>
    <p v-if="error" role="alert">
      {{ error }}
    </p>
    <div v-if="data?.file" class="row file">
      <select aria-label="Запись" :value="data.file" :disabled="loading" @change="show(($event.target as HTMLSelectElement).value)">
        <option v-for="id in data.files" :key="id" :value="id">
          {{ date(id) }}
        </option>
      </select>
      <div v-if="data.count > rows.length" class="row paging">
        <button class="link row" :disabled="!data.start || loading" @click="page(-1)">
          <ChevronLeft :size="15" />Раньше
        </button>
        <span class="muted">{{ data.start + 1 }}–{{ data.start + rows.length }} из {{ data.count }}</span>
        <button class="link row" :disabled="data.start + rows.length >= data.count || loading" @click="page(1)">
          Позже<ChevronRight :size="15" />
        </button>
      </div>
      <select v-if="data.marks.length" aria-label="Метки" :value="-1" @change="pick(Number(($event.target as HTMLSelectElement).value))">
        <option disabled :value="-1">
          Метки · {{ data.marks.length }}
        </option>
        <option v-for="m in data.marks" :key="m" :value="m">
          Метка · № {{ m + 1 }}
        </option>
      </select>
    </div>
    <p v-if="!row && !error" class="muted">
      {{ loading || live ? 'Ждём замеры…' : 'Начни запись, чтобы увидеть, как меняется нагрузка на диск C:, CPU, GPU и память.' }}
    </p>
    <template v-if="row && data && frame">
      <div class="switch">
        <button :aria-pressed="!docker" @click="docker = false">
          Процессы
        </button>
        <button :aria-pressed="docker" @click="docker = true">
          Docker
        </button>
      </div>
      <div class="row spread meta">
        <span>{{ time(rows[0]!.shiftapp_utc) }} – {{ time(rows.at(-1)!.shiftapp_utc) }} · Замеров {{ rows.length }}{{ live && !following ? ' · просмотр, запись продолжается' : '' }}</span>
        <strong class="profile" :class="{ game: row.game === '1' }">{{ row.game === '1' ? 'Игра' : 'Работа' }}</strong>
      </div>
      <Timeline :rows :frames="readings" :cursor :start="data.start" :events :docker :source="pin?.id" @select="select" />
      <FramePlot :rows :cursor :events @select="select" @pick="pick" />
      <DriveReading v-if="data.has_disk" :data="row" />
      <p v-else-if="!live" class="muted">
        Диск C: в этой записи ещё не отслеживался.
      </p>
      <div v-if="pin" class="row track">
        <i /><strong>{{ source?.title ?? pin.title }}</strong>
        <span>{{ source ? percent(source.cpu) : docker ? 'нет замера' : 'вне тройки' }}</span>
        <button v-if="!source && frame.sources.length" class="link" @click="primary">
          Показать лидера
        </button>
      </div>
      <div v-if="events.length" class="row events">
        <button
          v-for="e in highlights" :key="`${e.at}-${e.kind}`"
          :aria-pressed="e.at === here" @click="pick(e.at)"
        >
          {{ time(e.utc) }} · {{ incidentTitle(e) }}
        </button>
        <select v-if="events.length > 3" aria-label="Все события" :value="-1" @change="pick(Number(($event.target as HTMLSelectElement).value))">
          <option disabled :value="-1">
            Все события · {{ events.length }}
          </option>
          <option v-for="(e, i) in events" :key="i" :value="e.at">
            {{ time(e.utc) }} · {{ incidentTitle(e) }}
          </option>
        </select>
      </div>
      <p v-else class="muted">
        На этом участке нет происшествий.
      </p>
      <Background v-if="outside" :archive="outside" />
      <SourceTable
        :docker :available="!!data.has_docker" :frame :utc="row.shiftapp_utc"
        :age="Math.max(0, timestamp(row) - frame.at)" :pinned="pin" @pin="pin = $event"
      />
      <div v-if="row.growth" class="warning">
        <p v-for="note in row.growth.split('|')" :key="note">
          Проверь память · {{ note }}
        </p>
      </div>
      <details>
        <summary>Подробности замера · ядра, память и процессы</summary>
        <div class="row stats">
          <span>Свободно ОЗУ · {{ memory(mib(row.ram_available_mib)) }}</span>
          <span>Занято видеопамяти · {{ memory(mib(row.vram_used_mib)) }}</span>
          <span v-if="row.cpu_temp_c">CPU · {{ row.cpu_temp_c }} °C</span>
          <span v-if="row.gpu_temp_c">GPU · {{ row.gpu_temp_c }} °C</span>
        </div>
        <LoadDetails :data="{ ...row, growth: null }" />
      </details>
      <template v-if="delta">
        <h3>Работа → Игра · {{ time(delta.time) }} · по {{ delta.n }} замеров</h3>
        <div class="row stats">
          <span v-for="metric in delta.metrics" :key="metric.label">{{ metric.label }} {{ percent(metric.before) }} → {{ percent(metric.after) }}</span>
        </div>
        <p v-if="delta.ram.every(n => n !== null)" class="muted">
          ОЗУ группы · {{ delta.ram[0] }} → {{ delta.ram[1] }} МиБ
        </p>
        <p v-if="delta.changed" class="warning">
          Число процессов изменилось. Сравнивай с учётом состава группы.
        </p>
      </template>
      <p v-else-if="!live" class="muted">
        Для сравнения начни запись в «Работе» и открой участок с переходом в «Игру». Нужно хотя бы по три замера с каждой стороны.
      </p>
    </template>
  </section>
</template>

<style scoped>
.past { --track:#5bdace; --disk:#a6d875; padding:16px 20px; margin-top:14px; font-size:13px; overflow-wrap:anywhere }
:global(:root[data-wl-theme="legato"] .past) { --track:#006c6c; --disk:#4d7414 }
.controls,.file,.events,.stats,.track { flex-wrap:wrap }
.file,.stats { gap:14px; margin-top:12px }
.paging { margin:auto; gap:12px }
.on,.profile { color:var(--work); font-weight:600 }
.on { color:var(--track) }
.profile.game { color:var(--game) }
.profile::before { content:''; display:inline-block; width:7px; height:7px; border-radius:50%; margin-right:6px; background:currentColor }
.switch { display:grid; grid-template-columns:1fr 1fr; background:var(--soft); padding:3px; border:1px solid var(--line); border-radius:11px; margin:13px 0 10px }
.switch button { padding:7px; border-radius:8px; color:var(--wl-text-2); font-weight:550; border:1px solid transparent }
.switch [aria-pressed="true"] { background:var(--wl-bg-raised); color:var(--wl-text); border-color:var(--line); box-shadow:0 1px 3px #0001 }
.switch button:hover,.events button:hover { background:var(--wl-bg-hover) }
.meta,p { color:var(--wl-text-2); font-size:12px }
.track { color:var(--track); min-height:24px; margin-top:5px; font-size:12px }
.track i { width:14px; border-top:3px solid currentColor }
.track .link { margin-left:auto; font-size:12px }
.events { margin-top:8px; gap:6px }
select,.events button { background:transparent; color:var(--wl-text); border:1px solid var(--wl-border); padding:5px 8px; border-radius:7px; font:inherit; cursor:pointer }
.events button,.events select { font-size:12px; font-weight:500 }
select { background:var(--soft); max-width:100% }
.events select { margin-left:auto; width:150px }
.events [aria-pressed="true"] { color:var(--track); border-color:var(--track) }
h3,p { margin-top:10px }
h3 { font-size:15px }
.warning,.warning p,[role=alert] { color:var(--amber) }
details { margin-top:12px; padding-top:11px; border-top:1px solid var(--line) }
summary { cursor:pointer; font-weight:550 }
@media (max-width:1000px), (max-height:680px) {
  .past { padding:12px 15px }
  .events button:nth-child(3):has(+ select) { display:none }
}
</style>
