<script setup lang="ts">
import type { Guard, Reading } from './guard'
import { Activity, ChevronDown, ShieldAlert, ShieldCheck } from '@lucide/vue'
import { computed } from 'vue'
import { localDateTime as date } from './agents'
import { causes, outcomes, stages } from './guard'
import GuardTrace from './GuardTrace.vue'
import { busy, navigate, run } from './model'

const props = defineProps<{ guard: Guard }>()
const sample = computed(() => props.guard.sample)
const manual = computed(() => props.guard.active === 'manual' && props.guard.incidents[0]?.cause === 'manual' && props.guard.incidents[0]?.outcome === 'active' ? props.guard.incidents[0] : null)
const disk = computed(() => sample.value.disk)
function signals(list: boolean[]) {
  return ['CPU', 'ОЗУ', 'диск C:', 'отклик трея'].filter((_, i) => list[i]).join(', ')
}
const fmt = new Intl.NumberFormat('ru-RU', { maximumFractionDigits: 2 })
function number(n: number | null | undefined, unit = '') {
  return n == null ? '—' : fmt.format(n) + unit
}
function metrics(s: Reading) {
  return [
    ['CPU', number(s.cpu, '%')],
    ['Свободно ОЗУ', number(s.free_mib == null ? null : s.free_mib / 1024, ' ГиБ')],
    ['Диск C:', number(s.disk?.busy, '%')],
    ['Чтение', number(s.disk?.read_ms, ' мс')],
    ['Запись', number(s.disk?.write_ms, ' мс')],
    ['Очередь', number(s.disk?.queue)],
  ]
}
</script>

<template>
  <section class="surface guard" :class="{ active: guard.active }" data-testid="guard">
    <div class="row spread">
      <h2 class="row">
        <component :is="guard.active ? ShieldAlert : ShieldCheck" :size="19" />
        Защита от перегрузки
      </h2>
      <b class="status" role="status">{{ manual ? 'Ручной сброс активен' : guard.active ? `Перегрузка · ${ causes[guard.active]}` : 'Наблюдение' }}</b>
    </div>
    <p v-if="guard.active">
      <template v-if="manual && !manual.limited && !manual.failed">
        Ни одна группа не ограничена.
      </template>
      Тяжёлые заявки через MCP отложены до снижения нагрузки.
    </p>
    <div v-if="guard.settings" class="row spread action">
      <span>{{ manual && !manual.limited ? 'Без лимита CPU' : guard.stage ? stages[guard.stage] : guard.settings.mode === 'off' ? 'Только ручной сброс' : guard.settings.mode === 'ask' ? 'Спросить перед сбросом' : 'Автоматический сброс' }} · Отклик трея {{ number(sample.lag_ms, ' мс') }}</span>
      <button v-if="manual" class="link" :disabled="busy" @click="run({ kind: 'releaseload', at_ms: manual.at_ms })">
        Отменить сброс
      </button>
      <button v-else class="link" @click="navigate('automation')">
        Настроить сброс
      </button>
    </div>
    <div class="metrics">
      <div v-for="[label, value] in metrics(sample)" :key="label">
        <span>{{ label }}</span>
        <strong>{{ value }}</strong>
      </div>
    </div>
    <p v-if="!disk">
      Ждём показаний диска C: · CPU и память проверяем отдельно.
    </p>
    <p v-if="guard.log_error" role="alert">
      Не удалось прочитать или сохранить журнал перегрузок.
    </p>
    <details v-if="guard.incidents.length">
      <summary class="row">
        <ChevronDown :size="16" /> Перегрузки · {{ guard.incidents.length }}
        <span>Последняя · {{ date.format(guard.incidents[0]!.at_ms) }}</span>
      </summary>
      <article v-for="item in guard.incidents" :key="item.at_ms">
        <div class="row spread">
          <b>{{ date.format(item.at_ms) }} · {{ item.outcome === 'reported' ? 'Подлагивание' : causes[item.cause] }} · {{ item.game ? 'Игра' : 'Работа' }}</b>
          <span>{{ item.cause === 'manual' && item.outcome === 'released' ? 'Сброс отменён' : outcomes[item.outcome] }} {{ item.end_ms ? `· ${ Math.max(0, Math.round((item.end_ms - item.at_ms) / 1000)) } с` : '' }}</span>
        </div>
        <p>{{ metrics(item.sample).map(([name, value]) => `${name } ${ value}`).join(' · ') }}</p>
        <p v-if="item.stage && item.outcome !== 'reported'">
          {{ item.cause === 'manual' && !item.limited ? 'Без лимита CPU' : stages[item.stage] }} · Отклик трея {{ number(item.sample.lag_ms, ' мс') }}
          <span v-if="item.signals?.some(Boolean)"> · Признаки — {{ signals(item.signals) }}</span>
        </p>
        <p v-if="item.feedback">
          <b>Отмечено подлагивание.</b>
          {{ signals(item.feedback.signals) ? 'Признаки перед сбросом — ' + signals(item.feedback.signals) + '.' : 'По доступным замерам признаков перегрузки нет.' }}
          {{ item.feedback.cpu_target == null ? 'Потолок CPU прежний.' : 'Потолок CPU снижен до ' + item.feedback.cpu_target + '%.' }}
        </p>
        <p v-if="item.outcome !== 'reported'">Групп с лимитом CPU на пике · {{ item.limited }}<span v-if="item.failed"> · Ошибок при смене лимитов · {{ item.failed }}</span></p>
        <GuardTrace v-if="item.points" :incident="item" />
      </article>
    </details>
    <p v-else class="row">
      <Activity :size="14" /> Перегрузок пока не было
    </p>
  </section>
</template>

<style scoped>
.guard { padding:18px 20px; font-variant-numeric:tabular-nums; font-size:13px }
.guard .row { flex-wrap:wrap; gap:8px }
.action { margin-top:10px }
.status, h2 svg { color:var(--mode) }
.active .status, .active h2 svg, [role=alert] { color:#dd803b }
p, span { color:var(--wl-text-2); line-height:1.5 }
p { margin:8px 0 0 }
.metrics { display:grid; grid-template-columns:repeat(6,minmax(0,1fr)); gap:12px; margin:16px 0; padding:14px; border-radius:12px; background:var(--wl-bg) }
.metrics span { font-size:12px }
strong { display:block; margin-top:4px; font-size:15px; overflow-wrap:anywhere }
summary { cursor:pointer; color:var(--wl-text-accent); list-style:none; font-weight:550 }
summary span { margin-left:auto; font-weight:400 }
details:not([open]) svg { transform:rotate(-90deg) }
article { border-top:1px solid var(--line); margin-top:12px; padding-top:12px }
@media(max-width:1000px){ .metrics { grid-template-columns:repeat(3,minmax(0,1fr)) } }
</style>
