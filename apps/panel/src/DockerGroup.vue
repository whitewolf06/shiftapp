<script setup lang="ts">
import type { Container } from './client'
import type { Choice } from './docker'
import { Cpu, Pause, RefreshCw, Search } from '@lucide/vue'
import { WlButton, WlDialog, WlInput } from 'legato-ui'
import { computed, ref, watch } from 'vue'
import { available, toItem } from './docker'
import { groupPlan } from './dockerGroup'

const props = defineProps<{
  rows: Container[]
  game: boolean
  busy: boolean
  ready: boolean
  message: string
  fault: string
}>()
const emit = defineEmits<{ refresh: [] }>()
const query = defineModel<string>('query', { required: true })
const draft = defineModel<Choice[]>('draft', { required: true })
const open = ref(false)
const total = ref('')
const filtered = computed(() => !!query.value.trim())
const active = computed(() => props.rows.filter(available))
const disabled = computed(() => props.game || props.busy || !props.ready
  || props.fault.includes('Обнови список') || !active.value.length)
const pause = computed(() => groupPlan(props.rows, draft.value, 'pause', ''))
const budget = computed(() => groupPlan(props.rows, draft.value, 'cpu', total.value))
const issue = ref('')
const format = new Intl.NumberFormat('ru-RU', { maximumFractionDigits: 3 })
const allocation = computed(() => {
  const ids = new Set(active.value.map(c => c.id))
  const quotas = budget.value.choices.filter(c => ids.has(c.id)).map(c => toItem(c).milli / 1000)
  if (!quotas.length)
    return ''
  const low = format.format(Math.min(...quotas))
  const high = format.format(Math.max(...quotas))
  return low === high ? `по ${low} CPU` : `от ${low} до ${high} CPU`
})

function showBudget() {
  if (disabled.value)
    return
  issue.value = ''
  const suggested = Math.min(4, active.value.length * 0.25)
  total.value = format.format(Math.max(budget.value.min, suggested))
  open.value = true
}

function stage(action: 'pause' | 'cpu') {
  if (disabled.value)
    return
  const plan = action === 'cpu' ? budget.value : pause.value
  if (plan.error) {
    if (action === 'pause')
      issue.value = plan.error
    return
  }
  draft.value = plan.choices
  issue.value = ''
  open.value = false
}

watch([query, draft, disabled], () => {
  issue.value = ''
  open.value = false
}, { deep: true })
</script>

<template>
  <div class="row toolbar">
    <WlInput v-model="query" class="search" placeholder="Имя, проект или ID" aria-label="Поиск контейнеров" clearable>
      <template #prefix>
        <Search :size="16" />
      </template>
    </WlInput>
    <span class="status" role="status" :class="{ warning: fault }" :title="fault || message">{{ message }}</span>
    <template v-if="!game">
      <WlButton variant="ghost" class="bulk" data-testid="group-limit" :disabled="disabled" @click="showBudget">
        <template #icon>
          <Cpu :size="16" />
        </template>
        {{ filtered ? 'Лимит по фильтру' : 'Лимит на группу' }}
      </WlButton>
      <WlButton
        variant="ghost" class="bulk" data-testid="group-pause" :disabled="disabled"
        title="Отметить работающие контейнеры для паузы при включении режима «Производительность»" @click="stage('pause')"
      >
        <template #icon>
          <Pause :size="15" />
        </template>
        {{ filtered ? 'Пауза по фильтру' : 'Пауза всем' }} · {{ active.length }}
      </WlButton>
    </template>
    <button class="icon" :disabled="busy" aria-label="Обновить контейнеры" title="Обновить список контейнеров и их лимиты" @click="emit('refresh')">
      <RefreshCw :size="16" />
    </button>
  </div>
  <p v-if="issue" class="warning" role="alert">
    {{ issue }}
  </p>
  <WlDialog v-model:visible="open" header="Лимит на группу" width="445px" dismissible>
    <div class="budget">
      <div class="row spread">
        <h3>{{ filtered ? 'По поиску' : 'Все работающие' }} · {{ active.length }}</h3>
        <span v-if="filtered" class="filter muted" :title="query">{{ query }}</span>
      </div>
      <WlInput
        v-model="total" aria-label="Общий лимит CPU" inputmode="decimal" :invalid="!!budget.error"
        @keydown.enter.prevent="stage('cpu')"
      >
        <template #suffix>
          CPU на группу
        </template>
      </WlInput>
      <p v-if="budget.error" class="warning" role="alert">
        {{ budget.error }}
      </p>
      <div v-else class="preview" role="status">
        <strong>Всего до {{ format.format(budget.sum) }} CPU</strong>
        <p v-if="budget.count">
          Новые лимиты · {{ budget.count }} ({{ allocation }})
        </p>
        <p v-else>
          Текущие лимиты уже укладываются в эту сумму.
        </p>
        <p v-if="budget.unchanged">
          Сохраним текущий лимит · {{ budget.unchanged }}
        </p>
        <p v-if="budget.skipped">
          Уже на паузе или остановлены · {{ budget.skipped }}
        </p>
      </div>
      <p class="muted">
        Разделим CPU поровну с учётом действующих лимитов. Доли фиксированы до возврата в «Работу».
        <span v-if="draft.some(d => d.mode === 'pause' && active.some(c => c.id === d.id))">Отметки паузы в группе снимем.</span>
        <span v-if="filtered"> За пределами поиска выбор сохранится.</span>
      </p>
      <div class="row controls">
        <WlButton variant="ghost" @click="open = false">
          Закрыть
        </WlButton>
        <WlButton variant="primary" :disabled="!!budget.error || disabled" data-testid="stage-budget" @click="stage('cpu')">
          {{ budget.count || budget.error ? 'Распределить' : 'Оставить текущие' }}
        </WlButton>
      </div>
    </div>
  </WlDialog>
</template>

<style scoped>
.toolbar { flex:none }
.search { min-width:130px; flex:1; max-width:320px }
.status { margin:0 auto; white-space:nowrap; text-overflow:ellipsis; overflow:hidden; color:var(--wl-text-2); font-size:12px }
.toolbar .bulk { flex:none; border:1px solid var(--line); background:var(--wl-bg-raised); white-space:nowrap }
.toolbar .bulk:hover:not(:disabled) { border-color:var(--primary); color:var(--wl-text-accent) }
.toolbar .icon { flex:none }
.warning { color:var(--amber); font-size:13px }
.budget { display:grid; gap:16px; line-height:1.45 }
.budget h3 { font-size:14px }
.budget :deep(.wl-input) { width:100% }
.filter { max-width:180px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap }
.preview { padding:12px 14px; border-radius:var(--wl-radius); background:var(--wl-accent-soft); font-size:13px }
.preview strong { color:var(--wl-text-accent); font-size:15px }
.preview p { margin-top:4px }
.controls { justify-content:flex-end }
@media (max-width:1100px) {
  .toolbar { gap:6px }
  .toolbar .bulk { padding-inline:10px; font-size:13px }
  .search { max-width:220px }
}
</style>
