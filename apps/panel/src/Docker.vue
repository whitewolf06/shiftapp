<script setup lang="ts">
import type { Container } from './client'
import type { SortKey } from './containerStats'
import type { Choice } from './docker'
import { ArrowDown, ArrowUp, ArrowUpDown, Check, Undo2 } from '@lucide/vue'
import { WlButton, WlCheckbox, WlInput, WlSegmented } from 'legato-ui'
import { computed, onUnmounted, ref, shallowRef, watch } from 'vue'
import { getContainers } from './client'
import { orderBy, useContainerStats } from './containerStats'
import { available, bounds, displayLimit, matches, problem, samePlan, suggested, toChoice, toItem } from './docker'
import DockerGroup from './DockerGroup.vue'
import DockerSummary from './DockerSummary.vue'
import GameRule from './GameRule.vue'
import { busy, current, dockerDirty, except, game, opened, policies, run } from './model'
import { memory, percent } from './selection'

const containers = shallowRef<Container[]>([])
const rule = computed(() => policies.value?.docker)
const auto = computed(() => rule.value?.enabled)
const kept = (name: string) => rule.value?.except.includes(name)
const count = computed(() => containers.value.filter(c => available(c) && !kept(c.name)).length)
const query = ref(opened.value?.startsWith('search:') ? opened.value.slice(7) : '')
const loading = ref(false)
const failure = ref('')
const ready = ref(false)
const { summary, snapshot, message, fault } = useContainerStats(containers, ready)
const headings = { name: 'Контейнер', cpu: 'CPU', ram: 'ОЗУ' }
const sort = ref<SortKey>('name')
const ascending = ref(true)
const frozen = shallowRef(new Map<string, number>())
const draft = ref<Choice[]>([])
const saved = computed(() => current.value?.docker?.items ?? [])
const items = computed(() => draft.value.map(toItem))
const pauses = computed(() => draft.value.filter(d => d.mode === 'pause').length)
const changed = computed(() => !samePlan(items.value, saved.value))
watch(changed, value => { dockerDirty.value = value }, { immediate: true })
onUnmounted(() => { dockerDirty.value = false })
const locked = computed(() => busy.value || game.value || loading.value)
const rows = computed(() => containers.value.map((c) => {
  const choice = auto.value ? undefined : draft.value.find(d => matches(c, d))
  const stale = !auto.value && !choice && draft.value.some(d => d.id === c.id)
  const enabled = available(c) && !stale
  const status = c.paused ? 'На паузе' : !c.running ? 'Остановлен' : stale ? 'Перезапущен' : 'Работает'
  return { c, status, choice, enabled, issue: choice && enabled && !game.value ? problem(c, choice) : '' }
}))
const filtered = computed(() => {
  const text = query.value.trim().toLowerCase()
  return rows.value.filter(({ c }) => c.name.toLowerCase().includes(text)
    || c.project?.toLowerCase().includes(text) || c.id.startsWith(text))
})
const scope = computed(() => filtered.value.map(row => row.c))
// Recompute numbers on every sample, but change row order only on explicit sorting.
const withStats = computed(() => rows.value.map(row => ({
  ...row, ...(summary.value.data.get(row.c.id) ?? { cpu: null, ram: null }),
})))
const visible = computed(() => {
  const ids = new Set(scope.value.map(c => c.id))
  const fixed = frozen.value
  return withStats.value.filter(row => ids.has(row.c.id))
    .sort(sort.value === 'name' ? orderBy('name', ascending.value)
      : (a, b) => (fixed.get(a.c.id) ?? Infinity) - (fixed.get(b.c.id) ?? Infinity))
})
function reorder(key: SortKey) {
  ascending.value = key === sort.value ? !ascending.value : key === 'name'
  sort.value = key
  frozen.value = new Map([...withStats.value].sort(orderBy(key, ascending.value)).map(({ c }, i) => [c.id, i]))
}
function valid(d: Choice) {
  return containers.value.some(c => matches(c, d) && available(c))
}
const missing = computed(() => draft.value.filter(d => !valid(d)).length)
const invalid = computed(() => rows.value.some(row => row.issue))
// Re-confirming a nonempty choice binds it to the latest inspected CPU limits.
const disabled = computed(() => locked.value || (!changed.value && !draft.value.length) || missing.value > 0 || invalid.value
  || (!!failure.value && draft.value.length > 0))

let version = 0
async function reload() {
  const call = ++version
  ready.value = false
  loading.value = true
  failure.value = ''
  try {
    const list = await getContainers()
    if (call === version) {
      containers.value = list
      ready.value = true
    }
  }
  catch (e) {
    if (call === version) {
      containers.value = []
      failure.value = e instanceof Error ? e.message : String(e)
    }
  }
  finally {
    if (call === version)
      loading.value = false
  }
}

function reset() {
  draft.value = saved.value.map(toChoice)
}
watch(auto, () => reset())
watch(saved, (next, prev) => {
  if (!samePlan(next, prev))
    reset()
})
watch([game, () => !!current.value?.docker], () => {
  reset()
  if (current.value?.docker)
    void reload()
}, { immediate: true })

function mark(c: Container, checked: boolean) {
  if (locked.value || !available(c))
    return
  if (!checked) {
    draft.value = draft.value.filter(d => !matches(c, d))
    return
  }
  if (draft.value.length >= 64 || draft.value.some(d => d.id === c.id))
    return
  const cpu = suggested(c)
  draft.value.push({ id: c.id, started: c.started, mode: cpu ? 'cpu' : 'pause', cpu })
}

function change(c: Container, choice: Choice, mode: string | null) {
  if (locked.value || (mode !== 'pause' && mode !== 'cpu'))
    return
  choice.mode = mode
  if (mode === 'cpu' && !choice.cpu)
    choice.cpu = suggested(c)
}

function apply() {
  if (!disabled.value)
    void run({ kind: 'docker', items: items.value })
}
</script>

<template>
  <p v-if="!current?.docker" class="surface empty">
    {{ current ? 'Для работы с Docker обнови ShiftApp.' : 'Получаем данные…' }}
  </p>
  <div v-else class="manager">
    <GameRule scope="docker" />
    <DockerSummary :snapshot="snapshot" :cpu="summary.cpu" :ram="summary.ram" />
    <DockerGroup
      v-model:query="query" v-model:draft="draft" :rows="scope" :game="game" :auto="auto" :ready="ready"
      :message="message" :fault="fault" :busy="loading || busy" @refresh="reload"
    />
    <div class="surface listing" :class="{ auto }" :aria-busy="loading">
      <div class="grid header">
        <button
          v-for="(title, key) in headings" :key="key" class="row sort" :class="{ sorted: sort === key }"
          :aria-label="`Сортировать по ${title}`" :aria-pressed="sort === key" @click="reorder(key)"
        >
          {{ title }}
          <component :is="sort !== key ? ArrowUpDown : ascending ? ArrowUp : ArrowDown" :size="13" />
        </button>
        <span>Лимит CPU</span><span>{{ auto ? 'Исключения' : 'В игровом режиме' }}</span>
      </div>
      <p v-if="loading" class="empty" role="status">
        Получаем список контейнеров…
      </p>
      <p v-else-if="failure" class="empty warning" role="alert">
        {{ failure }}
      </p>
      <p v-else-if="!visible.length" class="empty" role="status">
        {{ containers.length ? 'Такого контейнера нет в списке.' : 'Нет доступных контейнеров.' }}
      </p>
      <template v-else>
        <section v-for="{ c, choice, status, enabled, issue, cpu, ram, stale } in visible" :key="c.id" :class="{ chosen: auto ? kept(c.name) : choice }">
          <div class="grid entry">
            <div class="row identity">
              <WlCheckbox
                v-if="!auto" :model-value="!!choice" :aria-label="`Выбрать ${c.name}`"
                :disabled="locked || !enabled || (!choice && draft.length >= 64)" @update:model-value="v => mark(c, v)"
              />
              <div :title="[c.name, c.project, status, c.id].filter(Boolean).join(' · ')">
                <span>{{ c.name }}</span>
                <small>{{ enabled && c.project ? c.project : status }} · {{ c.id.slice(0, 12) }}</small>
              </div>
            </div>
            <div class="cpu" :class="{ warning: stale }" :title="stale ? 'Последний замер, до 6 с назад' : undefined">
              {{ stale ? '~' : '' }}{{ percent(cpu) }}
              <div v-if="cpu !== null" class="meter" aria-hidden="true">
                <i :style="{ width: `${Math.min(cpu, 100)}%` }" />
              </div>
            </div>
            <span :class="{ warning: stale }">{{ stale ? '~' : '' }}{{ memory(ram) }}</span>
            <span>{{ displayLimit(c) }}</span>
            <WlCheckbox
              v-if="auto" :model-value="!!kept(c.name)" :aria-label="`Оставить ${c.name}`" :disabled="locked"
              @update:model-value="v => except('docker', c.name, v)"
            >
              Оставить в работе
            </WlCheckbox>
            <div v-else-if="choice && (enabled || game)" class="row action">
              <WlSegmented
                size="sm" density="compact" :aria-label="`Действие для ${c.name}`" :disabled="locked"
                :options="[{ label: 'Лимит CPU', value: 'cpu', disabled: !game && !bounds(c) }, { label: 'Пауза', value: 'pause' }]"
                :model-value="choice.mode" @update:model-value="v => change(c, choice, v)"
              />
              <WlInput
                v-if="choice.mode === 'cpu'" v-model="choice.cpu" density="compact" size="sm" inputmode="decimal"
                :invalid="!!issue" :disabled="locked" :aria-label="`Лимит CPU для ${c.name}`"
              >
                <template #suffix>
                  CPU
                </template>
              </WlInput>
            </div>
            <span v-else class="muted">
              {{ enabled && !game && !bounds(c) ? 'Доступна только пауза' : 'Без изменений' }}
            </span>
          </div>
          <p v-if="issue" class="warning issue">
            {{ issue }}
          </p>
        </section>
      </template>
    </div>
    <footer v-if="auto" class="row spread">
      <span>{{ game ? `На паузе ShiftApp · ${current.docker.pending}` : ready ? `На паузу при входе · ${count}` : 'Список обновится при входе в игру' }}</span>
      <WlButton v-if="game" variant="primary" :disabled="busy" @click="run('work')">
        Вернуться к работе
      </WlButton>
      <span v-else class="muted">Отметь сервисы, которые нужны в игре. Сохраним сразу.</span>
    </footer>
    <template v-else>
      <div v-if="!game && !loading && !failure && missing" class="row warning" role="status">
        Недоступно или перезапущено · {{ missing }}
        <button class="link" :disabled="locked" @click="draft = draft.filter(valid)">
          Убрать из выбора
        </button>
      </div>
      <div v-if="invalid" class="warning" role="status">
        Проверь лимиты CPU{{ query ? ' или сбрось поиск, чтобы увидеть ошибки' : '' }}.
      </div>
      <p v-if="!game && changed && draft.length" class="note muted" role="status">
        <span v-if="draft.length > pauses">С лимитом CPU · {{ draft.length - pauses }}. </span>
        <span v-if="pauses">На паузу · {{ pauses }}. Эти сервисы перестанут отвечать. </span>
        Изменения вступят в силу при переходе в «Игру».
      </p>
      <p v-else class="muted note">
        100% CPU — один логический процессор. В таблице виден текущий лимит Docker.
        {{ game ? 'Чтобы изменить выбор, вернись в «Работу».'
          : 'ShiftApp снижает лимит только на время игры. На паузе сервис не отвечает.' }}
      </p>
      <footer class="row spread">
        <span>{{ game ? 'К восстановлению' : 'Выбрано' }} · {{ game ? current.docker.pending : draft.length }}
          <span v-if="!game && !failure && containers.length > 64" class="muted">из 64</span>
        </span>
        <WlButton v-if="game" variant="primary" :disabled="busy" @click="run('work')">
          Вернуться к работе
        </WlButton>
        <div v-else class="row">
          <WlButton v-if="changed" variant="ghost" :disabled="locked" @click="reset">
            <template #icon>
              <Undo2 :size="16" />
            </template>
            Отмена
          </WlButton>
          <WlButton v-else variant="ghost" :disabled="locked || !draft.length" @click="draft = []">
            Сбросить
          </WlButton>
          <WlButton variant="primary" data-testid="apply-docker" :disabled="disabled" @click="apply">
            <template #icon>
              <Check :size="16" />
            </template>
            Применить выбор
          </WlButton>
        </div>
      </footer>
    </template>
  </div>
</template>

<style scoped src="./docker.css"></style>
