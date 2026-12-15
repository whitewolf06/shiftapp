<script setup lang="ts">
import { computed } from 'vue'
import { WlButton, WlDialog } from 'legato-ui'
import { Clock3, Network, CircleCheck, AlertTriangle } from '@lucide/vue'
import { candidates, confirmation, confirmRemoval, folder, game, memory, setMode } from './model'
import Mark from './Mark.vue'

const visible = computed({
  get: () => confirmation.value !== null,
  set: (open) => { if (!open) confirmation.value = null },
})
</script>

<template>
  <p class="muted introduction">
    В момент проверки у этих серверов не было активных TCP-соединений.
    Прежде чем завершать процесс, проверь, нужен ли он тебе.
  </p>
  <section v-for="c in candidates" :key="c.job.pid" class="surface entry">
    <div class="row spread">
      <h2 class="row"><Mark :project="c.project"/>{{ c.project.name }}</h2>
      <span class="row muted"><Clock3 :size="15"/>Запущен {{ c.job.age }} назад</span>
    </div>
    <p class="muted">{{ folder(c.project) }}</p>
    <div class="info">
      <div><small>{{ c.job.name }}</small>PID {{ c.job.pid }}</div>
      <div><small>Порт</small>{{ c.job.port }}</div>
      <div><small>В ОЗУ</small>{{ memory(c.job.ram) }}</div>
      <div><small>Выделено</small>{{ memory(c.job.allocated) }}</div>
    </div>
    <div class="row spread foot">
      <span class="row muted"><Network :size="16"/>Родительский процесс завершился</span>
      <WlButton size="sm" :disabled="game" @click="confirmation = c">Завершить PID {{ c.job.pid }}…</WlButton>
    </div>
  </section>
  <p v-if="game && candidates.length" class="row muted foot">
    Завершение доступно в рабочем режиме.
    <button class="link" @click="setMode(false)">Вернуться к работе</button>
  </p>
  <div v-if="!candidates.length" class="surface empty"><CircleCheck :size="24"/>Список проверен. Других кандидатов нет.</div>

  <WlDialog v-model:visible="visible" width="465px" header="Завершить процесс?" initial-focus="#keep">
    <div v-if="confirmation" class="details">
      <strong>{{ confirmation.project.name }} · {{ confirmation.job.name }} · PID {{ confirmation.job.pid }}</strong>
      <p>{{ folder(confirmation.project) }} · порт {{ confirmation.job.port }}</p>
      <p class="row"><AlertTriangle :size="18"/>При принудительном завершении можно потерять несохранённые данные. Смена режима не запустит сервер заново.</p>
      <p>В прототипе процесс исчезнет только из примера.</p>
    </div>
    <template #footer>
      <WlButton id="keep" @click="visible = false">Нет, оставить</WlButton>
      <WlButton variant="primary" tone="danger" :disabled="game" @click="confirmRemoval">Да, завершить</WlButton>
    </template>
  </WlDialog>
</template>

<style scoped>
.introduction { max-width:660px; margin-bottom:20px }
.entry { padding:20px; margin-bottom:16px }
.entry .muted { font-size:13px }
.entry p { margin:8px 0 17px }
.info { display:grid; grid-template-columns:repeat(4,1fr); gap:12px; background:var(--wl-bg-soft); border-radius:8px; padding:14px 16px; font-weight:550 }
.info small { display:block; color:var(--wl-text-2); font-size:12px; font-weight:400; margin-bottom:3px }
.foot { margin-top:16px; flex-wrap:wrap }
.foot svg,.details svg { color:var(--amber) }
.details p { margin-top:13px; font-size:14px; line-height:1.5; color:var(--wl-text-2) }
.empty svg { margin:0 auto 12px; color:var(--wl-success) }
@media (max-width:580px) { .info { grid-template-columns:repeat(2,1fr) } .entry>.row { flex-wrap:wrap } }
</style>
