<script setup lang="ts">
import type { Guard, Protection } from './guard'
import { ArrowUpRight, ShieldAlert, ShieldCheck } from '@lucide/vue'
import { WlButton, WlSegmented, WlSwitch } from 'legato-ui'
import { computed } from 'vue'
import { isMode, stages } from './guard'
import { busy, current, navigate, run } from './model'

const props = defineProps<{ guard: Guard }>()
const cfg = computed(() => props.guard.settings!)
const incident = computed(() => props.guard.active && props.guard.incidents[0])
const limited = computed(() => props.guard.stage === 'gentle' || props.guard.stage === 'limited')
const options = [
  { label: 'Выкл.', value: 'off' },
  { label: 'Спросить', value: 'ask' },
  { label: 'Авто', value: 'auto' },
]
const hints = {
  off: 'Снизить нагрузку можно вручную. Проверки перед новыми запусками остаются.',
  ask: 'При нескольких признаках перегрузки покажем окно. Без ответа лимит не включится.',
  auto: 'При нескольких признаках перегрузки снизим нагрузку и покажем результат.',
}
function save(delta: Partial<Protection>) {
  void run({ kind: 'protection', settings: { ...cfg.value, ...delta } })
}
function change(value: unknown) {
  if (isMode(value))
    save({ mode: value })
}
</script>

<template>
  <section class="surface relief" data-testid="protection">
    <div class="row spread">
      <h2 class="row">
        <component :is="guard.active ? ShieldAlert : ShieldCheck" :size="19" />
        Аварийный сброс
      </h2>
      <WlButton v-if="incident && limited" size="sm" variant="secondary" :disabled="busy" @click="run({ kind: 'releaseload', at_ms: incident.at_ms })">
        {{ incident.cause === 'manual' ? 'Отменить сброс' : 'Снять лимит' }}
      </WlButton>
      <WlButton v-else size="sm" variant="secondary" :disabled="busy" @click="run({ kind: 'relieve' })">
        Снизить нагрузку
      </WlButton>
    </div>
    <p>Временно ограничим CPU сборок и тестов, запущенных через ShiftApp. Все программы останутся открыты. Когда нагрузка снизится, снимем лимиты.</p>
    <div v-if="incident && guard.stage" class="banner" role="status">
      <strong v-if="incident.cause === 'manual'">Ручной сброс активен. </strong>
      <template v-if="limited && !incident.limited && !incident.failed">
        Сборок и тестов под управлением ShiftApp нет. Новые тяжёлые заявки отложены.
      </template>
      <template v-else>
        {{ stages[guard.stage] }} · Групп с лимитом на пике {{ incident.limited }}
      </template>
      <span v-if="incident.failed"> · Ошибок {{ incident.failed }}</span>
    </div>
    <div class="setting">
      <div class="row spread">
        <b>При перегрузке</b>
        <WlSegmented size="sm" :options="options" aria-label="Действие при перегрузке" :disabled="busy" :model-value="cfg.mode" @update:model-value="change" />
      </div>
      <p>{{ hints[cfg.mode] }}</p>
      <p v-if="cfg.mode !== 'off'">
        Учитываем CPU, свободную память, диск C: и отклик трея. Если загружен только процессор, отложим новые тяжёлые запуски.
      </p>
    </div>
    <div class="setting">
      <div class="row spread">
        <WlSwitch :model-value="cfg.hotkey" :disabled="busy" @update:model-value="hotkey => save({ hotkey })">
          Сброс по горячей клавише
        </WlSwitch>
        <kbd>Ctrl + Alt + Shift + Del</kbd>
      </div>
      <p v-if="cfg.hotkey && !guard.key_registered" role="alert">
        Сочетание недоступно. Используй кнопку или освободи клавиши и включи их снова.
      </p>
      <p v-else-if="cfg.hotkey">
        Срабатывает сразу, даже при закрытом окне и выключенной автоматике.
      </p>
    </div>
    <div class="setting">
      <WlSwitch :model-value="cfg.telemetry" :disabled="busy" @update:model-value="telemetry => save({ telemetry })">
        Сохранять замеры до и после сброса
      </WlSwitch>
      <p>{{ cfg.telemetry ? 'До 12 секунд с каждой стороны. Полную диагностику можно включить отдельно.' : 'В журнале останется только сводка события. Старые записи сохранятся.' }}</p>
    </div>
    <div class="row spread foot">
      <span v-if="!current?.agents?.enabled">Подключи агентов, чтобы ограничивать их задачи.</span>
      <span v-else>Групп под защитой · {{ current.agents.rows.filter(r => r.managed).length }}</span>
      <button class="link row" @click="navigate('agents')">
        Журнал перегрузок <ArrowUpRight :size="15" />
      </button>
    </div>
  </section>
</template>

<style scoped>
.relief { padding:18px 22px; background:linear-gradient(110deg,var(--wl-bg-raised) 65%,var(--wl-accent-soft)); font-size:14px }
.row { gap:10px; flex-wrap:wrap }
h2 svg,.banner,[role=alert] { color:var(--mode) }
.setting,.foot { margin-top:14px; padding-top:14px; border-top:1px solid var(--line) }
.banner { margin-top:10px; padding:10px 12px; background:var(--soft); border-radius:9px }
.foot,p { color:var(--wl-text-2); font-size:13px; line-height:1.5 }
p { margin-top:6px }
kbd { font:inherit; font-size:12px; font-weight:600; border:1px solid var(--line); border-radius:7px; padding:5px 8px; background:var(--soft) }
@media(max-height:640px){ .relief { padding:12px 16px } .setting,.foot { margin-top:9px; padding-top:9px } }
</style>
