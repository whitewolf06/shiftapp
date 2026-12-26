<script setup lang="ts">
import type { AgentSettings } from './agents'
import { Check, ChevronDown, Copy, ListChecks, Plug, Timer } from '@lucide/vue'
import { WlButton, WlSegmented, WlSwitch } from 'legato-ui'
import { computed, ref, watch } from 'vue'
import { connection, localDateTime, operations, reasons } from './agents'
import { busy, current, game, run } from './model'
import Overload from './Overload.vue'
import PriorityBuilds from './PriorityBuilds.vue'

const state = computed(() => current.value?.agents)
const rows = computed(() => state.value?.rows ?? [])
const waiting = computed(() => rows.value.filter(row => row.decision === 'defer').length)
const source = ref('codex')
const formats = [{ label: 'Codex', value: 'codex' }, { label: 'JSON', value: 'json' }, { label: 'Правило', value: 'rule' }]
const levels = [{ label: 'Выкл.', value: 'off' }, { label: 'Кратко', value: 'brief' }, { label: 'Подробно', value: 'detailed' }]
const text = computed(() => connection(source.value, state.value?.executable ?? 'shift-mcp.exe'))
const copied = ref('')
const cpuTarget = ref(100)
watch(() => state.value?.work_cpu_target, value => cpuTarget.value = value ?? 100, { immediate: true })
const decisions = { allow: 'Разрешено', limit: 'Лимит', defer: 'Отложено' }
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
            :disabled="busy || game" :aria-valuetext="cpuTarget + '%'" @change="saveCpuTarget"
          >
          <output for="work-cpu-target">{{ cpuTarget }}%</output>
        </div>
      </div>
      <p>Отметки подлагиваний и показания CPU, ОЗУ и диска видны в истории перегрузок.</p>
    </section>
    <PriorityBuilds v-if="state.priority" :builds="state.priority" />
    <section v-if="state.enabled" class="surface tasks">
      <div class="row spread">
        <h2 class="row">
          <ListChecks :size="20" /> Заявки
        </h2>
        <span class="muted">С резервом {{ rows.length - waiting }} · Отложено {{ waiting }}</span>
      </div>
      <p v-if="!rows.length" class="idle row">
        <Timer :size="17" /> Пока нет заявок. Они появятся, когда агент запросит ресурсы.
      </p>
      <article v-for="(row, i) in rows" :key="i" class="job">
        <div>
          <div class="job-title">
            <b>{{ row.project }}</b>
            <time v-if="row.requested_at_ms" class="muted" :datetime="new Date(row.requested_at_ms).toISOString()" title="Время заявки по местному времени">
              {{ localDateTime.format(row.requested_at_ms) }}
            </time>
          </div>
          <p>{{ row.agent }} · {{ operations[row.operation] }} · {{ row.job }}</p>
        </div>
        <div>
          <span v-if="row.workers">Воркеры · {{ row.workers }} &nbsp; {{ row.ram_mib }} МиБ</span>
          <p>{{ row.limited ? 'Временно ограничен CPU' : row.managed ? 'Под защитой ShiftApp' : reasons[row.reason] }}</p>
        </div>
        <div class="end">
          <b :class="row.decision">{{ decisions[row.decision] }}</b>
          <p v-if="row.workers">
            Ещё {{ Math.max(1, Math.ceil(row.lease_seconds / 60)) }} мин
          </p>
        </div>
      </article>
      <p v-if="waiting">
        Повторный запуск запрашивает сам агент. ShiftApp не выполняет команды.
      </p>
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
h2 svg, summary, .limit { color:var(--wl-text-accent) }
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
.idle { margin:18px 0 5px }
.job { display:grid; align-items:center; grid-template-columns:minmax(0,1.2fr) minmax(0,1fr) minmax(90px,auto); gap:14px; margin-top:14px; padding-top:14px; border-top:1px solid var(--line); overflow-wrap:anywhere }
.job b { font-weight:600 }
.job-title { display:flex; align-items:baseline; flex-wrap:wrap; gap:2px 10px }
.job time { font-size:12px; font-variant-numeric:tabular-nums; white-space:nowrap }
.job p { margin-top:3px }
.end { text-align:right }
.allow { color:var(--game) }
.defer { color:var(--wl-text-2) }
.path { user-select:text; font-size:12px }
@media(max-width:900px){ section{padding:14px} .job { font-size:13px } }
</style>
