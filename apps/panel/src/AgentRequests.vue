<script setup lang="ts">
import type { AgentJob, PriorityJob } from './agents'
import { Activity, ArrowRight, ChevronDown, CircleCheck, Clock3, History, ListChecks } from '@lucide/vue'
import { WlSegmented } from 'legato-ui'
import { computed, ref } from 'vue'
import AgentRequest from './AgentRequest.vue'
import { labels, requests, stages } from './agentRequests'

const props = defineProps<{ rows: AgentJob[], queue?: PriorityJob[] }>()
const data = computed(() => requests(props.rows, props.queue))
const icons = { waiting: Clock3, ready: CircleCheck, running: Activity }
const hints = { waiting: 'Очередь пуста', ready: 'Нет заявок с резервом', running: 'Нет запущенных задач' }
const formats = [{ label: 'Список', value: 'list' }, { label: 'Поток', value: 'flow' }]
const storageKey = 'shiftapp.agent-view'
const flow = ref(false)
const historyOpen = ref(false)
const resultsOpen = ref(false)
try {
  flow.value = localStorage.getItem(storageKey) === 'flow'
}
catch { /* WebView storage can be disabled. */ }

function setView(value: unknown) {
  if (value !== 'list' && value !== 'flow')
    return
  flow.value = value === 'flow'
  try {
    localStorage.setItem(storageKey, value)
  }
  catch { /* The current view still works without persistence. */ }
}
</script>

<template>
  <section class="surface requests" aria-label="Заявки агентов">
    <header class="row spread">
      <h2 class="row">
        <ListChecks :size="20" /> Заявки
        <span v-if="data.active.length" class="count">{{ data.active.length }}</span>
      </h2>
      <WlSegmented
        aria-label="Вид заявок" :options="formats" :model-value="flow ? 'flow' : 'list'"
        @update:model-value="setView"
      />
    </header>

    <div v-if="flow" class="flow">
      <template v-for="stage in stages" :key="stage">
        <ArrowRight v-if="stage !== 'waiting'" class="arrow" :size="15" />
        <section :data-stage="stage" :aria-label="labels[stage]" class="lane">
          <h3 class="row">
            <component :is="icons[stage]" :size="16" />
            {{ labels[stage] }} <span class="count">{{ data.lanes[stage].length }}</span>
          </h3>
          <AgentRequest v-for="item in data.lanes[stage]" :key="item.key" :item="item" card />
          <p v-if="!data.lanes[stage].length" class="vacant">
            {{ hints[stage] }}
          </p>
        </section>
      </template>
    </div>
    <div v-else-if="data.active.length" class="list">
      <AgentRequest v-for="item in data.active" :key="item.key" :item="item" />
    </div>
    <p v-else class="idle">
      {{ data.results.length || data.history.length ? 'Сейчас нет активных заявок.' : 'Пока нет заявок. Здесь появятся запросы агентов.' }}
    </p>

    <p v-if="flow && data.lanes.ready.length" class="caption">
      «Разрешено» означает, что ресурсы выделены. Карточка перейдёт в «Выполняется», когда ShiftApp увидит процесс.
    </p>
    <div v-if="data.results[0]" class="results">
      <h3>Последний результат</h3>
      <AgentRequest :item="data.results[0]" />
      <details v-if="data.results.length > 1" @toggle="resultsOpen = ($event.target as HTMLDetailsElement).open">
        <summary class="row">
          <ChevronDown :size="15" /> Предыдущие результаты · {{ data.results.length - 1 }}
        </summary>
        <template v-if="resultsOpen">
          <AgentRequest v-for="item in data.results.slice(1)" :key="item.key" :item="item" />
        </template>
      </details>
    </div>
    <details v-if="data.history.length" class="history" @toggle="historyOpen = ($event.target as HTMLDetailsElement).open">
      <summary class="row">
        <History :size="16" /> История отсрочек <span class="count">{{ data.history.length }}</span>
        <ChevronDown class="chevron" :size="16" />
      </summary>
      <template v-if="historyOpen">
        <p class="caption">
          Эти заявки не стоят в очереди. Для запуска нужен новый запрос. Показываем до 32 отсрочек за последний час.
        </p>
        <AgentRequest v-for="item in data.history" :key="item.key" :item="item" />
      </template>
    </details>
  </section>
</template>

<style scoped>
.requests { padding:16px 20px; container:jobs / inline-size }
header { flex-wrap:wrap; margin-bottom:14px }
h2 svg { color:var(--wl-text-accent) }
.count { display:inline-grid; place-items:center; border-radius:12px; padding:0 6px; min-width:21px; height:21px; background:var(--wl-bg-soft); color:var(--wl-text-2); font-size:12px; font-weight:600 }
.flow { display:grid; grid-template-columns:minmax(0,1fr) 18px minmax(0,1fr) 18px minmax(0,1fr) }
.lane { --tone:var(--amber); background:var(--soft); border-radius:12px; padding:10px; display:flex; flex-direction:column; gap:9px }
.lane[data-stage="ready"] { --tone:var(--secondary) }
.lane[data-stage="running"] { --tone:var(--game) }
h3 { font-size:14px; letter-spacing:-.15px }
.lane h3 { gap:6px; padding:3px 2px; color:var(--tone) }
.lane .count { color:inherit; background:color-mix(in srgb,var(--tone) 12%,transparent); margin-left:auto }
.arrow { margin:16px auto 0; color:var(--wl-text-3) }
.vacant { display:grid; flex:1; place-items:center; border:1px dashed var(--line); border-radius:10px; text-align:center; padding:18px 8px; font-size:13px; color:var(--wl-text-3) }
.caption, .idle { color:var(--wl-text-2); font-size:13px; margin:8px 0 }
.flow + .caption { margin-top:12px }
.results { border-top:1px solid var(--line); margin-top:12px; padding-top:12px }
.results h3 { color:var(--wl-text-2); font-size:13px; font-weight:550 }
.results > .job { border-top:none; padding-top:7px }
summary { list-style:none; cursor:pointer; color:var(--wl-text-2); font-size:13px; font-weight:550; padding:10px 0 }
summary:hover { color:var(--wl-text) }
summary:focus-visible { outline:2px solid var(--wl-accent); outline-offset:2px }
.chevron { margin-left:auto }
details:not([open]) .lucide-chevron-down { transform:rotate(-90deg) }
.history { border-top:1px solid var(--line); margin-top:10px }
details:last-child:not([open]) summary { padding-bottom:0 }
@container jobs (max-width:660px) {
  .flow { grid-template-columns:1fr; gap:10px }
  .lane { display:grid; grid-template-columns:repeat(auto-fit,minmax(min(200px,100%),1fr)) }
  .lane h3 { grid-column:1/-1 }
  .arrow { display:none }
  .vacant { padding:4px; border:0; text-align:left; justify-items:start }
  .lane:has(.vacant) { display:flex; flex-direction:row; align-items:center; justify-content:space-between }
  .lane:has(.vacant) .vacant { flex:0 1 auto; text-align:right }
}
@media (max-width:900px) { .requests { padding:14px } }
</style>
