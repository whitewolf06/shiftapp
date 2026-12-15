<script setup lang="ts">
import { BriefcaseBusiness, Clock3, Folders, Gamepad2, ArrowUpRight,
  X, Power, ChevronRight, Monitor, Cpu, MemoryStick } from '@lucide/vue'
import { tray, changed, group, projects, load, candidates, page, processes, selected,
  navigate, setMode, endDemo } from './model'
import Brand from './Brand.vue'

defineProps<{ playing: boolean; preview?: boolean }>()
</script>

<template>
  <section aria-label="Меню ShiftApp" class="popup surface">
    <div class="row spread heading">
      <Brand/>
      <div class="row">
        <button class="icon" title="Открыть панель" aria-label="Открыть панель" @click="navigate(page)">
          <ArrowUpRight :size="19"/>
        </button>
        <button class="icon" aria-label="Скрыть меню" @click="tray = false"><X :size="17"/></button>
      </div>
    </div>
    <div class="switcher row" role="group" aria-label="Режим">
      <button class="row" :class="{ chosen: !playing }" :aria-pressed="!playing"
        title="Ctrl + Alt + F9" @click="setMode(false)">
        <BriefcaseBusiness :size="18"/>Работа
      </button>
      <button class="row" :class="{ chosen: playing }" :aria-pressed="playing"
        :disabled="!preview && (!selected.length || changed)" title="Ctrl + Alt + F11" @click="setMode(true)">
        <Gamepad2 :size="20"/>Игра
      </button>
    </div>
    <p class="row status" aria-live="polite"><i/>
      {{ !preview && changed ? 'Примени выбор в проектах' : playing ? 'Приоритет снижен · ' + processes(preview ? 9 : selected.length)
        : preview || selected.length ? 'Исходные приоритеты' : 'Выбери проекты для игры' }}
    </p>
    <div class="meters">
      <div v-for="(value, key) in { CPU: load.cpu, ОЗУ: Math.round(load.ram / 64 * 100) }" :key="key">
        <div class="row"><component :is="key === 'CPU' ? Cpu : MemoryStick" :size="15"/>{{ key }}
          <b>{{ value }}%</b>
        </div>
        <div class="track"><i :style="{ width: value + '%' }"/></div>
      </div>
    </div>
    <div class="menu">
      <button class="row" @click="navigate('overview')">
        <Monitor :size="17"/>Открыть ShiftApp<ArrowUpRight class="end" :size="16"/>
      </button>
      <button class="row" @click="navigate('projects')">
        <Folders :size="17"/>Игровая группа<span class="end">{{ group.length }} из {{ projects.length }}</span>
        <ChevronRight :size="15"/>
      </button>
      <button class="row" @click="navigate('review')">
        <Clock3 :size="17"/>Забытые серверы
        <span v-if="candidates.length" class="end pill notice">{{ candidates.length }}</span>
        <ChevronRight :class="{ end: !candidates.length }" :size="15"/>
      </button>
    </div>
    <button class="row exit" @click="endDemo"><Power :size="16"/>
      {{ playing ? 'Вернуть приоритет и выйти' : 'Выйти из ShiftApp' }}
    </button>
  </section>
</template>

<style scoped>
.popup { padding:17px 18px 10px; border-radius:16px; border-color:var(--wl-border);
  background:color-mix(in srgb,var(--wl-bg-raised) 95%,transparent);
  backdrop-filter:blur(30px); box-shadow:0 20px 65px #02080c65, 0 2px 10px #060c103d }
.heading { margin-bottom:15px }
.heading .row { gap:1px }
.heading .brand { font-size:18px }
.heading :deep(svg[viewBox="0 0 32 32"]) { width:25px }
.switcher { background:var(--wl-bg); border:1px solid var(--line); padding:4px; gap:4px; border-radius:11px }
.switcher button { flex:1; border-radius:8px; justify-content:center; height:40px;
  font-size:14px; font-weight:550; color:var(--wl-text-2); border:1px solid transparent }
.switcher button:hover:not(:disabled),.menu button:hover,.exit:hover { background:var(--wl-bg-hover) }
.switcher .chosen { color:var(--mode); background:color-mix(in srgb,var(--mode) 12%,var(--wl-bg));
  border-color:color-mix(in srgb,var(--mode) 35%,transparent) }
.status { margin:11px 3px 17px; font-size:12.5px; color:var(--wl-text-2) }
.status i { width:6px; height:6px; border-radius:50%; background:var(--mode) }
.meters { display:grid; gap:25px; grid-template-columns:1fr 1fr; margin:0 3px 18px }
.meters .row { font-size:12px; font-weight:500; color:var(--wl-text-2); gap:6px }
.meters b { margin-left:auto; font-size:13px; font-weight:550; color:var(--wl-text) }
.track { height:5px; background:var(--wl-bg-hover); margin-top:8px; border-radius:5px }
.track i { display:block; height:100%; border-radius:5px; background:var(--primary) }
.meters>div+div i { background:var(--secondary) }
.menu { padding:7px 0; border-block:1px solid var(--line); margin:0 -5px }
.menu button,.exit { width:100%; padding:0 9px; height:40px; gap:11px; border-radius:8px; font-size:13.5px; font-weight:500 }
.menu svg { color:var(--wl-text-2) }
.end { margin-left:auto }
.menu span.end:not(.notice) { color:var(--wl-text-3); font-size:12px }
.exit { color:var(--wl-text-2); margin:7px -5px 0; width:calc(100% + 10px); font-size:13px }
</style>
