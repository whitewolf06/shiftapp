<script setup lang="ts">
import type { AgentSettings } from './agents'
import { Check, ChevronDown, Copy, Plug } from '@lucide/vue'
import { WlButton, WlSegmented, WlSwitch } from 'legato-ui'
import { computed, ref, watch } from 'vue'
import AgentRequests from './AgentRequests.vue'
import { connection } from './agents'
import { busy, current, game, run } from './model'
import Overload from './Overload.vue'

const state = computed(() => current.value?.agents)
const source = ref('codex')
const formats = [{ label: 'Codex', value: 'codex' }, { label: 'JSON', value: 'json' }, { label: 'Правило', value: 'rule' }]
const levels = [{ label: 'Выкл.', value: 'off' }, { label: 'Кратко', value: 'brief' }, { label: 'Подробно', value: 'detailed' }]
const text = computed(() => connection(source.value, state.value?.executable ?? 'shift-mcp.exe'))
const copied = ref('')
const cpuTarget = ref(100)
watch(() => state.value?.work_cpu_target, value => cpuTarget.value = value ?? 100, { immediate: true })
watch(text, () => copied.value = '')

function save(delta: Partial<AgentSettings>) {
  const s = state.value
  if (s)
    void run({ kind: 'agents', settings: { enabled: s.enabled, log: s.log, ...delta } })
}

async function saveCpuTarget() {
  if (cpuTarget.value !== state.value?.work_cpu_target)
    await run({ kind: 'work_cpu', target: cpuTarget.value })
  cpuTarget.value = state.value?.work_cpu_target ?? 100
}

function setLevel(log: unknown) {
  if (log === 'brief' || log === 'detailed' || log === 'off')
    save({ log })
}

async function copy() {
  try {
    await navigator.clipboard.writeText(text.value)
    copied.value = 'Скопировано'
  }
  catch {
    copied.value = 'Выдели текст и нажми Ctrl+C'
  }
}
</script>

<template>
  <div v-if="state" class="agents">
    <AgentRequests v-if="state.enabled || state.priority?.length" :rows="state.rows" :queue="state.priority" />
    <Overload v-if="state.guard" :guard="state.guard" />
    <section class="surface">
      <div class="row spread">
        <h2 class="row">
          <Plug :size="19" /> Подключение по MCP
        </h2>
        <WlSwitch
          :model-value="state.enabled" :disabled="busy || game"
          aria-label="Разрешить подключение агентов" @update:model-value="on => save({ enabled: on })"
        >
          {{ state.enabled ? 'Включено' : 'Выключено' }}
        </WlSwitch>
      </div>
      <p v-if="game">
        Тяжёлые задачи подождут. Изменить подключение можно в «Работе».
      </p>
      <p v-else>
        Перед сборкой или тестами агент проверит запас CPU и памяти. В «Игре» он отложит тяжёлые задачи.
      </p>
      <details :open="!state.enabled">
        <summary class="row">
          <ChevronDown :size="16" /> Как подключить агента
        </summary>
        <div class="row spread setup">
          <WlSegmented :options="formats" aria-label="Формат настройки" :model-value="source" @update:model-value="v => source = v || source" />
          <WlButton :disabled="!state.executable && source !== 'rule'" @click="copy">
            <Check v-if="copied === 'Скопировано'" :size="15" />
            <Copy v-else :size="15" />
            {{ copied || 'Скопировать' }}
          </WlButton>
        </div>
        <pre data-testid="agent-config">{{ text }}</pre>
        <p v-if="source === 'codex'">
          Добавь блок в config.toml. При первом подключении скилл установится для всех проектов. Твои правки в нём сохранятся.
        </p>
        <p v-else-if="source === 'json'">
          Добавь сервер в настройки MCP клиента с поддержкой stdio. Скилл можно получить через get_skill.
        </p>
        <p v-else>
          Добавь правило в общие инструкции агента. Работает с подключённым сервером ShiftApp.
        </p>
      </details>
    </section>
    <section v-if="state.work_cpu_target !== undefined" class="surface">
      <div class="row spread cpu-setting">
        <label for="work-cpu-target" class="cpu-label">Потолок CPU в «Работе»</label>
        <div class="row cpu-control">
          <input
            id="work-cpu-target" v-model.number="cpuTarget" type="range" min="70" max="100" step="1"
            :disabled="busy || game" :aria-valuetext="`${cpuTarget}%`" @change="saveCpuTarget"
          >
          <output for="work-cpu-target">{{ cpuTarget }}%</output>
        </div>
      </div>
      <p>Отметки подлагиваний и показания CPU, ОЗУ и диска видны в истории перегрузок.</p>
    </section>
    <section class="surface">
      <div class="row spread">
        <h2>Журнал решений</h2>
        <WlSegmented
          aria-label="Запись решений" :options="levels" :model-value="state.log"
          :disabled="busy || !state.enabled" @update:model-value="setLevel"
        />
      </div>
      <p v-if="state.log_error" role="alert">
        Не удалось записать решение. Проверь доступ к папке журнала.
      </p>
      <p v-if="!state.enabled || state.log === 'off'">
        Запись выключена. Список заявок хранится в памяти до выхода из ShiftApp.
      </p>
      <template v-else>
        <p>{{ state.log === 'brief' ? 'Сохраняем решения и причины.' : 'Добавляем замеры CPU, свободной памяти и размер резерва.' }} Тексты команд и переписку не записываем.</p>
        <p class="path">
          %LOCALAPPDATA%\ShiftApp\agents · 2 файла по 2 МиБ · до 7 дней при записи
        </p>
      </template>
    </section>
  </div>
  <p v-else class="muted">
    Для работы с агентами открой ShiftApp версии 0.16 или новее.
  </p>
</template>

<style scoped>
.agents { display:grid; gap:15px; grid-template-columns:minmax(0,1fr) }
section { padding:18px 20px }
h2 svg, summary { color:var(--wl-text-accent) }
p { margin-top:7px; font-size:13px; color:var(--wl-text-2); overflow-wrap:anywhere }
details { margin-top:14px; padding-top:13px; border-top:1px solid var(--line) }
summary { cursor:pointer; font-weight:550; list-style:none; width:fit-content }
details:not([open]) summary svg { transform:rotate(-90deg) }
.setup { margin-top:16px; flex-wrap:wrap }
pre { user-select:text; white-space:pre-wrap; overflow-wrap:anywhere; background:var(--soft); padding:13px; line-height:1.55; font-size:13px; border-radius:var(--wl-radius-sm) }
.cpu-label { font-weight:600 }
.cpu-setting { flex-wrap:wrap; gap:8px 16px }
.cpu-control { gap:8px }
.cpu-control output { min-width:4ch; text-align:right; font-variant-numeric:tabular-nums }
#work-cpu-target { width:140px; accent-color:var(--wl-text-accent) }
.path { user-select:text; font-size:12px }
@media(max-width:900px){ section{padding:14px} }
</style>
