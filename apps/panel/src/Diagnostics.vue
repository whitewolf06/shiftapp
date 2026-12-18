<script setup lang="ts">
import { Activity, Circle, Cpu, FolderOpen, Gpu, HardDrive, MemoryStick, Play, Square } from '@lucide/vue'
import { WlButton, WlSwitch } from 'legato-ui'
import { computed } from 'vue'
import History from './History.vue'
import LoadDetails from './LoadDetails.vue'
import { busy, current, run } from './model'
import { amount, percent } from './selection'

const log = computed(() => current.value?.diagnostics)
const data = computed(() => log.value?.recording ? log.value.latest : null)
const forms = new Intl.PluralRules('ru-RU')
function files(count: number) {
  const form = forms.select(count)
  return `${amount(count)} ${form === 'one' ? 'файл' : form === 'few' ? 'файла' : 'файлов'}`
}
const sources = computed(() => [
  { label: 'WSL', cpu: data.value?.wsl_cpu_pct, ram: data.value?.wsl_ws_mib },
  { label: 'Все Node.js', cpu: data.value?.node_cpu_pct, ram: data.value?.node_ws_mib },
  { label: 'Игровая группа', cpu: data.value?.group_cpu_pct, ram: data.value?.group_ws_mib },
  { label: 'Активное окно', cpu: data.value?.foreground_cpu_pct, ram: data.value?.foreground_ws_mib },
])
const note = computed(() => {
  if (!log.value?.recording)
    return 'Во время записи ShiftApp сохраняет показатели в CSV раз в секунду.'
  return log.value.automatic
    ? 'Запись закончится при возврате в «Работу».'
    : 'Запись идёт и при закрытой панели. Останови её здесь или в трее.'
})

function size(bytes: number) {
  if (bytes >= 1024 ** 3)
    return `${amount(bytes / 1024 ** 3)} ГиБ`
  if (bytes >= 1024 ** 2)
    return `${amount(bytes / 1024 ** 2)} МиБ`
  return bytes >= 1024 ? `${amount(bytes / 1024)} КиБ` : `${bytes} Б`
}
function memory(mib?: number | null) {
  return mib == null ? '—' : size(mib * 1024 ** 2)
}
function temperature(value?: number | null) {
  return value == null ? '—' : `${amount(value)} °C`
}
</script>

<template>
  <p v-if="!log" class="surface empty">
    {{ current ? 'Для диагностики обнови ShiftApp.' : 'Получаем данные…' }}
  </p>
  <div v-else class="diagnostics">
    <section class="surface controls">
      <div class="row spread">
        <div>
          <h2 class="row" role="status">
            <Circle v-if="log.recording" class="live" :size="12" fill="currentColor" />
            <Activity v-else :size="20" />
            {{ log.recording ? 'Идёт запись' : 'Запись выключена' }}
          </h2>
          <p class="muted">
            {{ note }}
          </p>
        </div>
        <WlButton
          :variant="log.recording ? 'secondary' : 'primary'" :disabled="busy"
          @click="run(log.recording ? 'stoprecord' : 'record')"
        >
          <template #icon>
            <component :is="log.recording ? Square : Play" :size="15" />
          </template>
          {{ log.recording ? 'Остановить запись' : 'Начать запись' }}
        </WlButton>
      </div>
      <div class="row auto spread">
        <WlSwitch
          :model-value="log.auto" :disabled="busy"
          @update:model-value="value => run(value ? 'autoenable' : 'autodisable')"
        >
          Записывать при переходе в «Игру»
        </WlSwitch>
        <div v-if="log.recording" class="row">
          <WlButton size="sm" :disabled="busy" @click="run('mark')">
            Отметить зависание
          </WlButton>
          <span class="muted">{{ current?.mark_key ? 'Ctrl + Alt + F8' : 'Клавиша недоступна' }} · Меток {{ log.marks ?? 0 }}</span>
        </div>
      </div>
      <p v-if="log.error" role="alert">
        {{ log.error }}
      </p>
    </section>

    <div class="row spread section-head">
      <h2>Нагрузка</h2>
      <span v-if="log.recording || log.samples" class="muted">
        {{ log.recording ? 'Замеров' : 'Замеров за последний сеанс' }} · {{ amount(log.samples) }}
      </span>
    </div>
    <div class="metrics">
      <section class="surface readings">
        <h3 class="row">
          <Cpu :size="17" />Процессор
          <strong>{{ percent(data?.cpu_pct ?? null) }}</strong>
        </h3>
        <div class="row spread">
          Температура <span>{{ temperature(data?.cpu_temp_c) }}</span>
        </div>
        <h3 class="row">
          <Gpu :size="17" />Видеокарта
          <strong>{{ percent(data?.gpu_pct ?? null) }}</strong>
        </h3>
        <div class="row spread">
          Температура <span>{{ temperature(data?.gpu_temp_c) }}</span>
        </div>
        <div class="row spread">
          Видеопамять
          <span>{{ memory(data?.vram_used_mib) }}<template v-if="data?.vram_total_mib"> из {{ memory(data.vram_total_mib) }}</template></span>
        </div>
        <h3 class="row">
          <MemoryStick :size="17" />Оперативная память
        </h3>
        <div class="row spread">
          Доступно
          <span>{{ memory(data?.ram_available_mib) }}<template v-if="data?.ram_total_mib"> из {{ memory(data.ram_total_mib) }}</template></span>
        </div>
        <div class="row spread">
          До лимита выделения <span>{{ memory(data?.commit_free_mib) }}</span>
        </div>
      </section>
      <section class="surface sources">
        <table>
          <thead>
            <tr>
              <th scope="col">
                Источник
              </th>
              <th scope="col">
                CPU
              </th>
              <th scope="col">
                В ОЗУ
              </th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="row in sources" :key="row.label">
              <th scope="row">
                {{ row.label }}
              </th>
              <td>{{ percent(row.cpu ?? null) }}</td><td>{{ memory(row.ram) }}</td>
            </tr>
          </tbody>
        </table>
        <p class="muted">
          {{ !log.recording ? 'Показатели появятся во время записи.'
            : !data ? 'Ждём первый замер…' : 'Один процесс может входить в несколько строк. Прочерк означает, что данных нет.' }}
        </p>
      </section>
    </div>

    <section class="row spread surface storage">
      <div>
        <h3 class="row">
          <HardDrive :size="17" />Журналы
          <span>{{ size(log.bytes) }} из {{ size(log.limit) }} · {{ files(log.files) }}</span>
        </h3>
        <p class="muted">
          До 32 МиБ на файл. При достижении лимита удаляем самые старые файлы.
        </p>
      </div>
      <WlButton :disabled="busy" @click="run('logfolder')">
        <template #icon>
          <FolderOpen :size="16" />
        </template>
        Открыть папку
      </WlButton>
    </section>
    <section v-if="data?.cores || data?.growth || data?.top_cpu" class="surface storage-live">
      <h3>Сейчас на компьютере</h3>
      <LoadDetails :data="data" />
    </section>
    <History />
  </div>
</template>

<style scoped>
.controls, .storage, .readings, .sources { padding:17px 20px }
.storage-live { padding:16px; margin-top:14px }
.controls .auto { flex-wrap:wrap; gap:6px; font-size:13px }
.controls { background:linear-gradient(105deg,var(--wl-bg-raised) 55%,var(--wl-accent-soft)) }
.controls .row, .storage { gap:14px }
.controls .wl-btn, .storage .wl-btn { flex:none }
.live { color:var(--third) }
p, .section-head span, .storage span { font-size:13px }
p { margin-top:5px; line-height:1.5 }
.auto { margin-top:14px; padding-top:14px; border-top:1px solid var(--line); display:flex }
[role=alert] { color:var(--amber); overflow-wrap:anywhere; margin-top:10px }
.section-head { margin:19px 0 12px }
.metrics { display:grid; grid-template-columns:repeat(2,minmax(0,1fr)); gap:14px }
h3 { font-size:15px }
h3 svg, .controls h2 .lucide-activity { color:var(--mode) }
.readings h3:not(:first-child) { margin-top:11px; border-top:1px solid var(--line); padding-top:11px }
strong { margin-left:auto; font-weight:600; font-size:17px }
.readings div { margin-top:5px; font-size:13px; color:var(--wl-text-2) }
.readings span { color:var(--wl-text); font-weight:500; text-align:right }
table { width:100%; border-collapse:collapse; text-align:right }
th { font-weight:500 }
thead th { font-size:13px; color:var(--wl-text-2); padding:2px 0 10px }
th:first-child { text-align:left }
tbody tr { border-top:1px solid var(--line); height:43px }
.sources p { margin-top:13px }
.storage { margin-top:14px }
.storage span { font-weight:450; color:var(--wl-text-2); margin-left:6px }
@media (max-width:1000px), (max-height:680px) {
  .controls, .storage, .readings, .sources { padding:12px 15px }
  .auto, .readings h3:not(:first-child) { margin-top:9px; padding-top:9px }
  .section-head { margin:11px 0 8px }
  tbody tr { height:37px }
}
@media (max-height:600px) {
  .controls, .storage, .readings, .sources { padding:9px 14px }
  .auto, .readings h3:not(:first-child) { margin-top:6px; padding-top:6px }
  .section-head { margin:8px 0 5px }
  .storage { margin-top:7px; padding-block:6px }
  .storage p { font-size:12px; margin-top:1px }
  .controls .auto .row { gap:8px; font-size:12px }
  .controls .auto .wl-btn { height:26px }
  .sources p { margin-top:7px }
  tbody tr { height:34px }
}
</style>
