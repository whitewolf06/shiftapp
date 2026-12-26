<script setup lang="ts">
import type { RequestItem } from './agentRequests'
import { Boxes, BoxIcon, FlaskConical, Hammer, ScanSearch } from '@lucide/vue'
import { WlButton } from 'legato-ui'
import { labels } from './agentRequests'
import { localDateTime, operations } from './agents'
import { busy, run } from './model'

defineProps<{ item: RequestItem, card?: boolean }>()
const symbols = { check: ScanSearch, test: FlaskConical, build: Hammer, docker_start: Boxes, docker_build: BoxIcon }

function workers(n: number) {
  if (n % 100 >= 11 && n % 100 <= 14)
    return 'воркеров'
  if (n % 10 === 1)
    return 'воркер'
  return n % 10 >= 2 && n % 10 <= 4 ? 'воркера' : 'воркеров'
}
</script>

<template>
  <article class="job" :class="{ card }" :data-phase="item.phase">
    <div class="identity">
      <div class="heading row">
        <span class="symbol"><component :is="symbols[item.operation]" :size="16" /></span>
        <b>{{ item.project }}</b>
        <time
          v-if="item.at" :datetime="new Date(item.at).toISOString()"
          title="Заявка по местному времени"
        >{{ localDateTime.format(item.at) }}</time>
      </div>
      <p>
        <span v-if="!card">{{ item.agent }} · </span>{{ operations[item.operation] }} · {{ item.job }}
      </p>
      <p v-if="card && item.agent !== 'Очередь ShiftApp'" class="origin">
        {{ item.agent }}
      </p>
    </div>
    <div class="info">
      <p v-if="item.workers && item.memory" class="resources" title="Запрошено или зарезервировано для запуска">
        <span v-if="item.capped" class="limit">Лимит · </span>{{ item.workers }}&nbsp;{{ workers(item.workers) }} · {{ item.memory }}&nbsp;МиБ
      </p>
      <p v-if="item.detail" class="detail">
        {{ item.detail }}
      </p>
      <p v-if="item.lease" class="lease">
        Резерв ещё на {{ item.lease }} мин
      </p>
    </div>
    <div v-if="!card || item.cancelId" class="actions">
      <span v-if="!card" class="status" :title="item.phase === 'ready' ? 'Ресурсы выделены. Запуск процесса пока не подтверждён' : undefined">{{ labels[item.phase] }}</span>
      <WlButton
        v-if="item.cancelId"
        :disabled="busy" :aria-label="`Отменить заявку ${item.project} · ${item.job}`"
        @click="run({ kind: 'cancel_priority', id: item.cancelId })"
      >
        Отменить
      </WlButton>
    </div>
  </article>
</template>

<style scoped>
.job { display:grid; grid-template-columns:minmax(0,1.35fr) minmax(0,1fr) minmax(108px,auto); align-items:center; gap:14px; overflow-wrap:anywhere; font-size:13px; padding:10px 0; border-top:1px solid var(--line); --ink:var(--wl-text-2) }
[data-phase="running"], [data-phase="done"] { --ink:var(--game) }
[data-phase="ready"] { --ink:var(--secondary) }
[data-phase="waiting"] { --ink:var(--amber) }
[data-phase="expired"], [data-phase="failed"] { --ink:var(--third) }
.heading { flex-wrap:wrap; gap:3px 8px }
.heading b { font-size:14px; font-weight:600 }
.symbol { color:var(--ink) }
time, .origin, .lease { font-size:12px; color:var(--wl-text-2) }
.identity p, .info p + p { margin-top:3px }
.detail, .identity p { color:var(--wl-text-2) }
.actions { display:grid; justify-items:end; gap:6px }
.status { color:var(--ink); font-weight:600 }
.limit { color:var(--amber) }
.job.card { display:flex; flex-direction:column; align-items:stretch; gap:10px; background:var(--wl-bg-raised); border:1px solid var(--line); border-radius:var(--wl-radius-md,10px); padding:12px }
.card .heading { display:grid; grid-template-columns:auto minmax(0,1fr); align-items:center; gap:1px 8px }
.card .symbol { display:grid; place-items:center; grid-row:span 2; width:32px; height:32px; border-radius:9px; background:color-mix(in srgb,var(--ink) 12%,transparent) }
.card .identity p { margin-top:8px }
.card .identity .origin { margin-top:2px }
.card .info { padding-top:9px; border-top:1px solid var(--line) }
.card .info:empty { display:none }
.card .actions { justify-items:stretch }
@container jobs (max-width:620px) {
  .job:not(.card) { grid-template-columns:minmax(0,1fr) auto; gap:5px 12px }
  .actions { grid-area:1/2/3/3; align-self:center }
  .info { grid-column:1 }
}
@media (prefers-reduced-motion:no-preference) {
  .card { animation:arrive .19s ease-out }
  @keyframes arrive { from { opacity:.35; transform:translateY(4px) } }
}
</style>
