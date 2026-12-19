<script setup lang="ts">
import { ArrowRight, BriefcaseBusiness, ChevronRight, Gamepad2 } from '@lucide/vue'
import { WlButton, WlSegmented } from 'legato-ui'
import { computed, ref } from 'vue'
import Empty from './Empty.vue'
import Graph from './Graph.vue'
import Mark from './Mark.vue'
import { busy, current, game, hasRules, inventoryError, navigate, projects, run, selected, watched } from './model'
import Refresh from './Refresh.vue'
import { memory, percent, processes, root } from './selection'
import Wave from './Wave.vue'

const period = ref('5')
const periods = ['1', '5', '15'].map(value => ({ label: `${value  } мин`, value }))

const target = computed(() => hasRules.value || selected.value.length || watched.value.length || current.value?.docker?.items.length)
const summary = computed(() => {
  const state = current.value
  const count = game.value ? state?.pending_count : selected.value.length
  const docker = game.value ? state?.docker?.pending : state?.docker?.items.length
  const parts = [count ? processes(count) : '', docker ? `Docker · ${docker}` : ''].filter(Boolean)
  if (!count && watched.value.length)
    parts.push(`Проектов под наблюдением · ${watched.value.length}`)
  if (state?.automatic)
    parts.push(`Подхвачено автоматически · ${state.automatic}`)
  return parts.length ? parts.join(' · ') : 'Выбери процессы или контейнеры для игрового режима'
})

function toggle() {
  if (game.value || target.value)
    void run(game.value ? 'work' : 'game')
  else
    navigate('projects')
}
</script>

<template>
  <section class="banner surface">
    <Wave />
    <h2 class="row">
      <component :is="game ? Gamepad2 : BriefcaseBusiness" :size="23" />
      {{ !current ? 'Подключение к ShiftApp' : game ? 'Игра' : 'Работа' }}
    </h2>
    <p v-if="!current">
      Получаем состояние профиля…
    </p>
    <p v-else>
      {{ game ? 'К восстановлению · ' : target ? 'В игровой группе · ' : '' }}{{ summary }}
    </p>
    <div class="row action">
      <WlButton variant="primary" :disabled="busy" :data-testid="game ? 'work' : target ? 'game' : 'choose'" @click="toggle">
        <template #icon>
          <component :is="game ? BriefcaseBusiness : Gamepad2" :size="18" />
        </template>
        {{ game ? 'Вернуться к работе' : target ? 'Включить игровой режим' : 'Выбрать проекты' }}
      </WlButton>
      <span v-if="(game || target) && current?.keys[game ? 1 : 2]" class="keys">
        Ctrl + Alt + {{ game ? 'F9' : 'F11' }}
      </span>
      <button v-else-if="current && !game && !target" class="link" @click="navigate('docker')">
        Выбрать контейнеры
      </button>
    </div>
  </section>

  <button
    v-if="current?.diagnostics?.latest?.growth" class="surface warning" @click="navigate('diagnostics')"
  >
    Проверь память · {{ current.diagnostics.latest.growth.split('|')[0] }} →
  </button>
  <details v-if="current?.report?.length" class="results surface">
    <summary>
      Результаты переключения · {{ current.report.length }}
      <span v-if="current.report.some(r => !r.ok)">Есть пропуски или ошибки</span>
    </summary>
    <div v-for="(r, index) in current.report" :key="index" class="row spread">
      <b>{{ r.target }}</b><span :class="{ ok: r.ok }">{{ r.message }}</span>
    </div>
  </details>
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

  <div class="row spread section-head">
    <h2>Рабочие проекты</h2>
    <div class="row">
      <Refresh />
      <button class="link row" @click="navigate('projects')">
        Управление <ArrowRight :size="15" />
      </button>
    </div>
  </div>
  <div class="surface table-shell">
    <div class="grid top">
      <span>Проект</span><span>Процессы</span><span>CPU</span><span>В ОЗУ</span><span>Выделено</span>
    </div>
    <Empty v-if="inventoryError || !projects.length" />
    <template v-else>
      <button
        v-for="p in projects" :key="root(p)" class="grid data"
        :title="p.root ?? p.name" @click="navigate('projects', root(p))"
      >
        <span class="row name"><Mark :project="p" /><span>{{ p.name }}</span></span>
        <span>{{ p.members.length }}</span>
        <span class="row usage">
          <span v-if="p.cpu_percent !== null" class="bar"><i :style="{ width: `${Math.min(p.cpu_percent, 100) }%` }" /></span>
          {{ percent(p.cpu_percent) }}
        </span>
        <span>{{ memory(p.working_set) }}</span>
        <span>{{ memory(p.private_bytes) }}</span>
        <ChevronRight :size="16" />
      </button>
    </template>
  </div>
</template>

<style scoped>
.warning { color:var(--amber); width:100%; text-align:left; padding:12px 18px; margin-top:12px; overflow-wrap:anywhere; font-size:13px }
.results { margin-top:12px; padding:12px 18px; font-size:13px; overflow-wrap:anywhere }
.results summary { cursor:pointer; font-weight:550 }
.results .row { margin-top:9px; border-top:1px solid var(--line); padding-top:9px }
.results span { color:var(--amber); margin-left:11px }
.results .ok { color:var(--mode) }
.name > span:last-child { white-space:nowrap; overflow:hidden; text-overflow:ellipsis }

.banner { isolation:isolate; position:relative; padding:21px 24px; overflow:hidden;
  background:radial-gradient(ellipse 40% 170% at 95% 45%, color-mix(in srgb, var(--mode) 18%, transparent), transparent),
    linear-gradient(112deg,var(--wl-bg-raised) 22%,var(--wl-accent-soft) 67%,var(--wl-bg-raised)) }
.banner .wave { right:-11%; width:75%; height:106%; top:-3%; z-index:-1; mask-image:linear-gradient(90deg,transparent,#000 39%) }
.banner h2 { font-size:23px; font-weight:600; letter-spacing:-.65px; gap:11px }
.banner h2 svg { color:var(--mode) }
.banner p { color:var(--wl-text-2); margin:6px 0 18px }
.action { gap:14px }
.keys { font-size:12px; font-weight:500; color:var(--wl-text-2) }
.section-head { margin:21px 0 12px; min-height:28px }
.metrics { display:grid; grid-template-columns:repeat(2,minmax(0,1fr)); gap:14px }
.grid { display:grid; grid-template-columns:minmax(0,2.1fr) .86fr 1.1fr 1fr 1.1fr 16px; gap:14px; padding:0 18px; align-items:center; text-align:right; width:100% }
.grid>:first-child { text-align:left }
.grid>:nth-child(2) { text-align:center }
.grid>:last-child { color:var(--wl-text-3) }
.top { min-height:35px; background:var(--wl-bg-soft); font-size:12px; color:var(--wl-text-2) }
.data { height:49px; border-top:1px solid var(--line); font-size:13px }
.data:hover { background:var(--wl-bg-hover) }
.name { font-size:14px; font-weight:550; gap:10px; letter-spacing:-.1px }
.suspect { color:var(--amber) }
.usage { justify-content:flex-end; white-space:nowrap; gap:9px }
.bar { height:4px; width:40%; background:var(--line); border-radius:3px }
.bar i { display:block; height:100%; background:var(--wl-accent); border-radius:3px }
@media (max-width:950px) { .grid { gap:9px; padding:0 12px } .bar { display:none } }
</style>
