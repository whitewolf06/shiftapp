<script setup lang="ts">
import { ArrowRight, BriefcaseBusiness, Check, Gamepad2, Gpu } from '@lucide/vue'
import { WlSegmented } from 'legato-ui'
import { computed, ref } from 'vue'
import Background from './Background.vue'
import Graph from './Graph.vue'
import { busy, current, game, hasRules, inventoryError, navigate, policies, run, selected, watched } from './model'
import { percent, processes } from './selection'
import Wave from './Wave.vue'

const period = ref('5')
const periods = ['1', '5', '15'].map(value => ({ label: `${value} мин`, value }))
const target = computed(() => Boolean(current.value?.apps?.rules.length || current.value?.agents?.enabled || hasRules.value || selected.value.length || watched.value.length || current.value?.docker?.items.length))
const gpu = computed(() => current.value?.diagnostics?.latest?.gpu_pct)
const summary = computed(() => {
  const state = current.value
  if (!state)
    return 'Получаем настройки…'
  const count = game.value ? state.pending_count : selected.value.length
  const docker = game.value ? state.docker?.pending : state.docker?.items.length
  const parts = []
  if (!game.value && policies.value?.node.enabled)
    parts.push('Снизить приоритет Node.js')
  else if (count)
    parts.push(processes(count))
  else if (watched.value.length)
    parts.push(`Проектов под наблюдением · ${watched.value.length}`)
  if (!game.value && policies.value?.docker.enabled)
    parts.push('Docker на паузу')
  else if (docker)
    parts.push(`Docker · ${docker}`)
  if (state.apps?.rules.length) {
    const applied = Object.values(state.apps.applied).reduce((sum, value) => sum + value, 0)
    parts.push(game.value ? applied ? `Фоновых процессов · ${applied}` : 'Следим за приложениями' : `Правил приложений · ${state.apps.rules.length}`)
    return parts.join(' · ')
  }
  if (!parts.length && state.agents?.enabled)
    return game.value ? 'Агенты откладывают тяжёлые задачи' : 'Отложить тяжёлые задачи агентов'
  if (!parts.length)
    return game.value ? 'Сейчас нет ограниченных процессов' : 'Настрой фоновые задачи'
  if (game.value && !state.error && !state.report?.some(row => !row.ok)) {
    if (docker && policies.value?.docker.enabled)
      return [count ? processes(count) : '', `Docker на паузе · ${docker}`].filter(Boolean).join(' · ')
    if (count && !docker)
      return `Приоритет снижен · ${processes(count)}`
  }
  if (!game.value && hasRules.value)
    return parts.join(' · ')
  return `${game.value ? 'К восстановлению' : 'В игровой группе'} · ${parts.join(' · ')}`
})
const modes = computed(() => [
  {
    key: 'work', label: 'Работа', icon: BriefcaseBusiness, selected: !game.value,
    action: 'Вернуться к работе', hint: game.value ? 'Вернуть исходные настройки' : 'Обычный приоритет процессов',
    hotkey: current.value?.keys[1] ? 'Ctrl + Alt + F9' : '',
  },
  {
    key: 'game', label: 'Игра', icon: Gamepad2, selected: game.value,
    action: target.value ? 'Включить игровой режим' : 'Выбрать проекты', hint: summary.value,
    hotkey: target.value && current.value?.keys[2] ? 'Ctrl + Alt + F11' : '',
  },
] as const)

function toggle() {
  if (game.value || target.value)
    void run(game.value ? 'work' : 'game')
  else
    navigate('projects')
}
</script>

<template>
  <div class="overview">
    <div class="modes" role="group" aria-label="Режим работы">
      <button
        v-for="item in modes" :key="item.key"
        class="mode surface" :class="[item.key, { selected: item.selected }]"
        :data-testid="item.key === 'game' && !target && !game ? 'choose' : item.key"
        :aria-label="item.selected ? item.label : item.action" :aria-pressed="item.selected"
        :disabled="busy || item.selected" @click="toggle"
      >
        <Wave :mode="item.key" />
        <span class="row spread top">
          <span class="symbol"><component :is="item.icon" :size="32" /></span>
          <span v-if="item.selected && current" class="row badge"><Check :size="15" />Активен</span>
          <ArrowRight v-else class="arrow" :size="23" />
        </span>
        <span class="title">{{ item.label }}</span>
        <span class="hint">{{ item.hint }}</span>
        <span v-if="item.key === 'game' && current?.automatic" class="extra">Подхвачено автоматически · {{ current.automatic }}</span>
        <span v-else class="extra">{{ item.hotkey }}</span>
      </button>
    </div>
    <div v-if="current && !game && !target" class="row empty-group">
      <span class="muted">Настрой режим «Игра»</span>
      <button class="link" @click="navigate('projects')">
        Выбрать проекты
      </button>
      <button class="link" @click="navigate('docker')">
        Выбрать контейнеры
      </button>
      <button class="link" @click="navigate('apps')">
        Выбрать приложения
      </button>
    </div>
    <button v-if="inventoryError" class="link notice" @click="navigate('projects')">
      <span role="status">{{ inventoryError }}</span> · Открыть проекты
    </button>
    <div class="row spread section-head">
      <h2>Нагрузка</h2>
      <WlSegmented
        size="sm" density="compact" aria-label="Период графиков"
        :options="periods" :model-value="period" @update:model-value="v => period = v || period"
      />
    </div>
    <div class="metrics">
      <Graph id="cpu" title="Процессор" color="primary" :period="Number(period)" />
      <Graph id="ram" title="Оперативная память" color="secondary" :period="Number(period)" />
    </div>
    <button v-if="gpu != null" class="row gpu" @click="navigate('diagnostics')">
      <Gpu :size="16" /> GPU {{ percent(gpu) }}
      <span v-if="current?.diagnostics?.latest?.gpu_temp_c != null">· {{ current.diagnostics.latest.gpu_temp_c }} °C</span>
      <span class="link">Диагностика →</span>
    </button>
    <button
      v-if="current?.diagnostics?.latest?.growth" class="surface warning" @click="navigate('diagnostics')"
    >
      Проверь память · {{ current.diagnostics.latest.growth.split('|')[0] }} →
    </button>
    <Background v-if="game" :key="current?.game_since ?? 'game'" />
    <details v-if="current?.report?.length" class="results surface">
      <summary>
        Результаты переключения · {{ current.report.length }}
        <span v-if="current.report.some(r => !r.ok)">Есть пропуски или ошибки</span>
      </summary>
      <div v-for="(r, index) in current.report" :key="index" class="row spread">
        <b>{{ r.target }}</b><span :class="{ ok: r.ok }">{{ r.message }}</span>
      </div>
    </details>
  </div>
</template>

<style scoped>
.overview { max-width:1160px; margin-inline:auto }
.modes, .metrics { display:grid; grid-template-columns:repeat(2,minmax(0,1fr)); gap:16px }
.mode {
  --tone:var(--wl-text-2);
  position:relative; isolation:isolate; overflow:hidden;
  display:flex; flex-direction:column; align-items:flex-start; text-align:left;
  min-height:clamp(212px,37vh,324px); padding:clamp(20px,2.35vw,34px); border-radius:20px;
  background:radial-gradient(ellipse 80% 95% at 94% 10%,color-mix(in srgb,var(--tone) 7%,transparent),transparent),var(--wl-bg-raised);
  transition:background-color .16s, border-color .16s;
}
.mode.selected {
  --tone:var(--mode);
  opacity:1; border-color:color-mix(in srgb,var(--tone) 72%,var(--wl-bg));
  background:radial-gradient(ellipse 85% 93% at 92% 8%,color-mix(in srgb,var(--tone) 19%,transparent),transparent),
    linear-gradient(125deg,color-mix(in srgb,var(--tone) 10%,var(--wl-bg-raised)),var(--wl-bg-raised));
}
.mode.work:hover:enabled { --tone:var(--work) }
.mode.game:hover:enabled { --tone:var(--game) }
.mode:hover:enabled { border-color:var(--tone) }
.mode .wave { z-index:-1; right:0; width:84%; height:60%; top:1%; opacity:.28; transition:opacity .16s }
.mode.selected .wave { opacity:.95 }
.mode:hover:enabled .wave { opacity:.58 }
.top { width:100%; align-items:flex-start; margin-bottom:auto }
.symbol {
  display:grid; place-items:center; width:60px; height:60px; border-radius:18px;
  background:color-mix(in srgb,var(--tone) 10%,var(--wl-bg-raised)); color:var(--tone);
  border:1px solid color-mix(in srgb,var(--tone) 23%,transparent)
}
.selected .symbol { background:var(--tone); color:var(--wl-on-accent,var(--wl-palette-on-accent)) }
.badge, .arrow { color:var(--tone) }
.badge { font-size:13px; font-weight:600; gap:4px; border-radius:20px; padding:5px 10px;
  background:color-mix(in srgb,var(--tone) 10%,var(--wl-bg)); border:1px solid color-mix(in srgb,var(--tone) 32%,transparent) }
.arrow { transform:rotate(-45deg); transition:transform .16s }
.mode:hover:enabled .arrow { transform:translate(2px,-2px) rotate(-45deg) }
.mode .title { font-size:clamp(28px,3vw,40px); letter-spacing:-1.1px; font-weight:650; line-height:1.2; margin:22px 0 6px }
.mode.selected .title { color:var(--tone) }
.hint { font-size:14px; color:var(--wl-text-2) }
.extra { margin-top:14px; color:var(--wl-text-3); font-size:12px; min-height:17px }
.empty-group, .gpu, .notice { margin-top:14px; gap:14px; font-size:13px }
.gpu { gap:8px; color:var(--wl-text-2) }
.section-head { margin:clamp(20px,4vh,36px) 0 12px }
.warning { color:var(--amber); width:100%; text-align:left; padding:12px 18px; margin-top:12px; overflow-wrap:anywhere; font-size:13px }
.results { margin-top:12px; padding:12px 18px; font-size:13px; overflow-wrap:anywhere }
.results summary { cursor:pointer; font-weight:550 }
.results .row { margin-top:9px; border-top:1px solid var(--line); padding-top:9px }
.results span { color:var(--amber); margin-left:11px }
.results .ok { color:var(--mode) }
@media (max-height:650px) {
  .mode { padding:17px 20px; min-height:180px; border-radius:16px }
  .symbol { width:42px; height:42px; border-radius:12px }
  .symbol svg { width:25px }
  .mode .title { margin-top:13px; font-size:27px }
  .extra { margin-top:6px }
  .section-head { margin:14px 0 8px }
}
</style>
