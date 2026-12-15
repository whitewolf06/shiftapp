<script setup lang="ts">
import { ref } from 'vue'
import { WlButton, WlSegmented } from 'legato-ui'
import { ArrowRight, BriefcaseBusiness, Gamepad2, ChevronRight, Clock3 } from '@lucide/vue'
import { amount, game, load, memory, navigate, processes, projects, selected, setMode, sum } from './model'
import Graph from './Graph.vue'
import Mark from './Mark.vue'
import Wave from './Wave.vue'

const period = ref('5')
const periods = ['1', '5', '15'].map(value => ({ label: value + ' мин', value }))
</script>

<template>
  <section class="banner surface">
    <Wave/>
    <h2 class="row">
      <component :is="game ? Gamepad2 : BriefcaseBusiness" :size="23" />
      {{ game ? 'Игровой режим' : 'Рабочий режим' }}
    </h2>
    <p>{{ game ? 'Понижен приоритет группы · ' + processes(selected.length)
      : selected.length ? 'У всех процессов исходные приоритеты' : 'Выбери процессы для игрового режима' }}</p>
    <div class="row action">
      <WlButton variant="primary" @click="selected.length ? setMode(!game) : navigate('projects')">
        <template #icon><component :is="game ? BriefcaseBusiness : Gamepad2" :size="18"/></template>
        {{ !selected.length ? 'Выбрать проекты' : game ? 'Вернуться к работе' : 'Включить игровой режим' }}
      </WlButton>
      <span class="keys" title="Сочетание для установленного приложения" v-if="selected.length">Ctrl + Alt + {{ game ? 'F9' : 'F11' }}</span>
    </div>
  </section>

  <div class="row spread section-head">
    <h2>Нагрузка</h2>
    <WlSegmented size="sm" density="compact" aria-label="Период графиков"
      :options="periods" :model-value="period" @update:model-value="v => period = v || period"/>
  </div>
  <div class="metrics">
    <Graph id="cpu" title="Процессор" color="primary" :value="load.cpu" :period="period"/>
    <Graph id="memory" title="Оперативная память" color="secondary" :value="load.ram" :period="period"/>
    <Graph id="gpu" title="Видеокарта" color="third" :value="load.gpu" :period="period"/>
  </div>

  <div class="row spread section-head">
    <h2>Рабочие проекты</h2>
    <button class="link row" @click="navigate('projects')">Управление <ArrowRight :size="15"/></button>
  </div>
  <div class="surface table-shell">
    <div class="grid top"><span>Проект</span><span>Процессы</span><span>CPU</span><span>В ОЗУ</span><span>Выделено</span></div>
    <button v-for="p in projects" :key="p.name" class="grid data" @click="navigate('projects', p.name)">
      <span class="row name"><Mark :project="p"/>{{ p.name }}
        <Clock3 v-if="p.jobs.some(j => j.age)" class="suspect" :size="14" aria-label="Возможно, забыт"/>
      </span>
      <span>{{ p.jobs.length }}</span>
      <span class="row usage">
        <span class="bar"><i :style="{ width: Math.min(sum(p,'cpu') * 10, 100) + '%' }"/></span>
        {{ amount(sum(p,'cpu')) }}%
      </span>
      <span>{{ memory(sum(p,'ram')) }}</span>
      <span>{{ memory(sum(p,'allocated')) }}</span>
      <ChevronRight :size="16"/>
    </button>
  </div>
</template>

<style scoped>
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
.metrics { display:grid; grid-template-columns:repeat(3,minmax(0,1fr)); gap:14px }
.grid { display:grid; grid-template-columns:2.1fr .86fr 1.1fr 1fr 1.1fr 16px; gap:16px; padding:0 18px; align-items:center; text-align:right; width:100% }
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
@media (max-width:680px) {
  .metrics { grid-template-columns:1fr }
  .banner { padding:16px }
  .keys { display:none }
  .banner .wave { opacity:.28 }
  .grid { grid-template-columns:minmax(145px,1fr) 60px 84px; gap:6px }
  .grid>:is(:nth-child(2),:nth-child(4),:nth-child(6)) { display:none }
  .name { font-size:13px; gap:5px }
}
</style>
