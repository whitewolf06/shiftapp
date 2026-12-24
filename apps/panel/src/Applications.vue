<script setup lang="ts">
import type { LiveApp, Mode } from './applications'
import { ArrowDown, Check, Leaf, LockKeyhole, PanelsTopLeft, RefreshCw, Search } from '@lucide/vue'
import { WlButton, WlInput, WlSegmented } from 'legato-ui'
import { computed, onMounted, ref, shallowRef } from 'vue'
import { cpuThreshold, heavy, iconMap, memoryThreshold, rows, update, validList, visibleRows } from './applications'
import { bridge } from './client'
import { busy, current, error, game, navigate, opened, run } from './model'
import { amount, percent, processes } from './selection'

const props = defineProps<{ picker?: boolean }>()
const emit = defineEmits<{ added: [] }>()
const live = shallowRef<LiveApp[]>([])
const icons = shallowRef(new Map<string, string>())
const loading = ref(false)
const failure = ref('')
const query = ref(!props.picker && opened.value?.startsWith('search:') ? opened.value.slice(7) : '')
const filter = ref(props.picker ? 'running' : 'heavy')
const state = computed(() => current.value?.apps)
const saved = computed(() => state.value?.rules ?? [])
const total = computed(() => saved.value.length)
const items = computed(() => rows(live.value, saved.value, current.value?.automation?.paths ?? []))
const options = computed(() => [
  { value: 'heavy', label: `Тяжёлые · ${items.value.filter(heavy).length}` },
  { value: 'running', label: `Запущенные · ${live.value.length}` },
  { value: 'saved', label: `С правилами · ${total.value}` },
])
const scopeHint = computed(() => {
  if (filter.value === 'saved')
    return 'Здесь остаются и закрытые программы. Чтобы убрать правило, выбери «Не менять».'
  if (filter.value === 'running')
    return 'Здесь программы с открытым окном и знакомые ShiftApp приложения, которые работают в фоне.'
  if (query.value.trim())
    return 'Ищем среди всех запущенных программ и сохранённых правил, независимо от нагрузки.'
  return `От ${cpuThreshold}% CPU или ${memoryThreshold / 1024 ** 2} МиБ ОЗУ. Складываем нагрузку всех процессов с одним путём.`
})
function appMemory(bytes: number) {
  return bytes >= 1024 ** 3 ? `${amount(bytes / 1024 ** 3)} ГиБ` : `${amount(bytes / 1024 ** 2)} МиБ`
}
const modes = [
  { value: 'off', label: 'Не менять', title: 'Убрать правило' },
  { value: 'low', label: 'Ниже обычного', title: 'Снизить приоритет CPU в игре' },
  { value: 'eco', label: 'Эко', title: 'Включить EcoQoS в игре' },
] as const
const list = computed(() => {
  const found = visibleRows(items.value, filter.value, query.value)
  return props.picker ? found.filter(row => !row.protected && row.mode === 'off') : found
})
const locked = computed(() => game.value || busy.value || loading.value || !state.value)

let generation = 0
async function loadIcons(id: number) {
  try {
    const result = await bridge().core.invoke('panel', { request: { kind: 'appicons' } })
    if (id === generation)
      icons.value = iconMap(result)
  }
  catch {
    // Icon extraction is optional. Keep the list usable with initials.
  }
}

async function refresh() {
  if (loading.value)
    return
  loading.value = true
  const id = ++generation
  failure.value = ''
  try {
    const items = await bridge().core.invoke('panel', { request: { kind: 'applist' } })
    if (!validList(items))
      throw new Error('Не удалось прочитать список приложений.')
    live.value = items
  }
  catch (e) {
    live.value = []
    failure.value = e instanceof Error ? e.message : String(e)
  }
  finally {
    loading.value = false
    void loadIcons(id)
  }
}
async function change(path: string, mode: Mode | 'off') {
  if (locked.value)
    return
  await run({ kind: 'applications', rules: update(saved.value, path, mode) })
  if (props.picker && saved.value.some(rule => rule.path === path && rule.mode === mode))
    emit('added')
}
onMounted(refresh)
</script>

<template>
  <div class="applications" :class="{ picker }">
    <div v-if="!picker" class="surface intro row">
      <span class="symbol"><PanelsTopLeft :size="23" /></span>
      <div>
        <h2>Что ограничить в «Игре»</h2>
        <p>Выбери действие один раз. ShiftApp применит его и при следующем запуске программы.</p>
      </div>
    </div>
    <div v-if="game" class="row hint">
      <LockKeyhole :size="15" /> Чтобы изменить правила, вернись в «Работу».
      <button class="link" :disabled="busy" @click="run('work')">
        Вернуться к работе
      </button>
    </div>
    <div class="row bar">
      <WlInput v-model="query" aria-label="Поиск приложений" placeholder="Имя или путь" clearable>
        <template #prefix>
          <Search :size="16" />
        </template>
      </WlInput>
      <WlSegmented v-if="!picker" size="sm" density="compact" aria-label="Показывать приложения" :options :model-value="filter" @update:model-value="v => filter = v || filter" />
      <WlButton size="sm" variant="secondary" aria-label="Обновить приложения" :disabled="loading || busy" @click="refresh">
        <RefreshCw :size="15" />
      </WlButton>
    </div>
    <p v-if="failure || (picker && error)" role="alert">
      {{ failure || error }}
    </p>
    <p v-else class="note">
      {{ picker ? 'Выбери действие для запущенной программы. Оно сохранится сразу и сработает при включении «Игры».' : scopeHint }}
    </p>
    <p v-if="loading" class="note" role="status">
      Измеряем нагрузку…
    </p>
    <div v-else-if="!list.length && !failure" class="surface blank">
      <strong v-if="query.trim()">Ничего не нашлось</strong>
      <strong v-else-if="picker">Нет новых программ для добавления</strong>
      <strong v-else-if="filter === 'saved'">Правил пока нет</strong>
      <strong v-else-if="filter === 'heavy'">Сейчас нет тяжёлых приложений</strong>
      <strong v-else>Пока нет открытых приложений</strong>
      <p v-if="filter !== 'running' && live.length">
        <button class="link" @click="filter = 'running'; query = ''">
          Показать запущенные приложения
        </button>
      </p>
      <p v-else>
        Открой нужную программу и обнови список.
      </p>
    </div>
    <template v-else>
      <section v-for="row in list" :key="row.path" class="surface item" :class="{ selected: row.mode !== 'off' }" :aria-label="row.name">
        <span class="app-icon" aria-hidden="true">
          <img v-if="icons.has(row.path)" :src="icons.get(row.path)" width="34" height="34" alt="" @error="icons = new Map([...icons].filter(([key]) => key !== row.path))">
          <span v-else>{{ row.name[0]?.toUpperCase() }}</span>
        </span>
        <div class="identity">
          <div class="row name">
            <strong>{{ row.name }}</strong>
            <span v-if="row.protected" class="tag">Игра</span>
            <span v-else-if="row.mode !== 'off'" class="tag row">
              <Check :size="13" />{{ game ? state?.applied[row.path] ? `Применено · ${ state.applied[row.path]}` : 'Сохранено' : 'Сохранено' }}
            </span>
          </div>
          <div class="path" :title="row.path">
            {{ row.path }}
          </div>
          <div v-if="row.live" class="metrics-line row">
            <span :class="{ high: row.live.cpu >= cpuThreshold }">CPU <b>{{ percent(row.live.cpu) }}</b></span>
            <span :class="{ high: row.live.ram >= memoryThreshold }">ОЗУ <b>{{ appMemory(row.live.ram) }}</b></span>
            <span>{{ processes(row.live.count) }}</span>
          </div>
          <div v-else class="metrics-line">
            {{ failure ? 'Нет замера' : 'Не запущено' }}
          </div>
        </div>
        <div v-if="row.protected" class="muted">
          <button class="link" @click="navigate('automation')">
            В списке игр →
          </button>
        </div>
        <div v-else class="choice">
          <div class="modes row" role="group" :aria-label="`Действие для ${ row.path}`">
            <button
              v-for="mode in picker ? modes.slice(1) : modes" :key="mode.value" class="row"
              :disabled="locked || (mode.value !== 'off' && !row.live) || (mode.value === 'eco' && !row.live?.eco) || (row.mode === 'off' && total >= 32 && mode.value !== 'off')"
              :title="mode.title" :aria-pressed="mode.value === row.mode"
              @click="mode.value !== row.mode && change(row.path, mode.value)"
            >
              <ArrowDown v-if="mode.value === 'low'" :size="14" />
              <Leaf v-if="mode.value === 'eco'" :size="14" />
              {{ mode.label }}
            </button>
          </div>
          <small v-if="row.live && !row.live.eco">EcoQoS недоступен для этой программы</small>
          <small v-else-if="!row.live">Сработает при следующем запуске в «Игре»</small>
        </div>
      </section>
    </template>
    <p v-if="total >= 32" class="note">
      Сохранено 32 правила. Чтобы добавить новое, убери одно из старых.
    </p>
    <p v-if="!picker" class="note">
      «Ниже обычного» снижает приоритет CPU. В режиме «Эко» Windows экономит ресурсы с помощью EcoQoS. Оба действия оставляют приложение открытым. «Не менять» удаляет правило.
    </p>
  </div>
</template>

<style scoped>
.applications { display:grid; gap:12px; color:var(--wl-text-2); font-size:13px }
.intro { padding:17px 18px; gap:15px }
.symbol { display:grid; place-items:center; width:43px; height:43px; flex:none; border-radius:13px; color:var(--mode); background:color-mix(in srgb,var(--mode) 12%,transparent) }
h2 { margin:0; font-size:17px; color:var(--wl-text) }
p { line-height:1.5; margin:4px 0 0 }
.bar { display:grid; grid-template-columns:minmax(0,1fr) auto auto; gap:12px; padding:2px 0 }
.picker { max-height:64vh; overflow:auto; padding:1px 6px 1px 1px; scrollbar-width:thin }
.picker .bar { grid-template-columns:minmax(0,1fr) auto; position:sticky; top:0; z-index:1; background:var(--wl-bg-raised) }
.hint { gap:8px; flex-wrap:wrap }
.hint button { margin-left:auto }
.item { position:relative; padding:15px 17px; display:grid; grid-template-columns:34px minmax(0,1fr) auto; align-items:center; gap:14px }
.item.selected::before { content:""; position:absolute; left:0; top:12px; bottom:12px; width:4px; border-radius:0 4px 4px 0; background:var(--mode); pointer-events:none }
.app-icon, .app-icon span { display:grid; place-items:center; width:34px; height:34px }
.app-icon span { border-radius:10px; background:var(--wl-bg); color:var(--wl-text-3); font-size:17px; font-weight:600 }
.name { gap:10px; flex-wrap:wrap; overflow-wrap:anywhere }
strong { color:var(--wl-text); font-weight:600; font-size:15px }
.tag { font-size:12px; color:var(--mode); gap:4px }
.path { font-size:12px; line-height:1.4; margin-top:4px; overflow-wrap:anywhere; user-select:text }
.metrics-line { gap:16px; margin-top:8px; color:var(--wl-text-3); font-size:12px; font-variant-numeric:tabular-nums; flex-wrap:wrap }
b { font-weight:550; color:var(--wl-text-2) }
.high b { color:var(--mode); font-weight:650 }
.modes { padding:3px; gap:2px; background:var(--wl-bg); border:1px solid var(--line); border-radius:11px }
.modes button { font-size:12.5px; gap:4px; padding:8px 10px; border-radius:8px; font-weight:500; white-space:nowrap }
.modes button:enabled:hover { background:var(--wl-bg-hover) }
.modes [aria-pressed=true] { background:var(--wl-bg-raised); color:var(--wl-text); box-shadow:0 1px 3px #0002 }
.selected .modes [aria-pressed=true] { color:var(--mode); background:color-mix(in srgb,var(--mode) 13%,transparent) }
.modes [aria-pressed=true]:disabled { opacity:1 }
small { display:block; text-align:right; font-size:12px; margin-top:6px }
.note { color:var(--wl-text-2); margin:0 3px }
.blank { padding:26px; text-align:center }
@media(max-width:900px) {
  .item { grid-template-columns:34px minmax(0,1fr) }
  .choice, .item > .muted { grid-column:2; justify-self:start }
  small { text-align:left }
}
</style>
