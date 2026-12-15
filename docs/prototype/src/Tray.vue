<script setup lang="ts">
import { nextTick, watch, onMounted } from 'vue'
import { WlButton } from 'legato-ui'
import { Wifi, ChevronUp, Volume2, BriefcaseBusiness, Clock3, Folders, Gamepad2,
  ArrowUpRight, X, Power, ChevronRight, Monitor, Cpu, MemoryStick } from '@lucide/vue'
import { tray, game, changed, group, projects, load, candidates, page, processes, selected, exited,
  navigate, setMode, endDemo } from './model'
import Brand from './Brand.vue'
import Wave from './Wave.vue'

async function focusCurrent() {
  await nextTick()
  const selector = tray.value ? '.switcher .chosen' : '.tray-icon'
  document.querySelector<HTMLElement>(selector)?.focus({ preventScroll:true })
}
onMounted(focusCurrent)
watch(tray, focusCurrent)
</script>

<template>
  <div class="workspace" @click.self="tray = false">
    <Wave/>
    <section v-if="tray" aria-label="Меню ShiftApp" class="popup surface">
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
        <button class="row" :class="{ chosen: !game }" :aria-pressed="!game"
          title="Ctrl + Alt + F9" @click="setMode(false)">
          <BriefcaseBusiness :size="18"/>Работа
        </button>
        <button class="row" :class="{ chosen: game }" :aria-pressed="game"
          :disabled="!selected.length || changed" title="Ctrl + Alt + F11" @click="setMode(true)">
          <Gamepad2 :size="20"/>Игра
        </button>
      </div>
      <p class="row status" aria-live="polite"><i/>
        {{ changed ? 'Примени выбор в проектах' : game ? 'Приоритет снижен · ' + processes(selected.length)
          : selected.length ? 'Исходные приоритеты' : 'Выбери проекты для игры' }}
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
        {{ game ? 'Вернуть приоритет и выйти' : 'Выйти из ShiftApp' }}
      </button>
    </section>
    <WlButton v-if="exited" class="restart" @click="navigate('overview')">Открыть прототип снова</WlButton>
    <div class="taskbar row" @click.self="tray = false">
      <span class="demo-label">ShiftApp · Демо</span>
      <ChevronUp :size="15"/>
      <button v-if="!exited" aria-label="Значок ShiftApp" class="tray-icon" :class="{ lit: tray }"
        @click="tray = !tray" @contextmenu.prevent="tray = !tray">
        <Brand small/>
      </button>
      <span>РУС</span><Wifi :size="17"/><Volume2 :size="17"/>
      <div class="date">21:35<br>15.12.2026</div>
    </div>
  </div>
</template>

<style scoped>
.workspace { position:fixed; inset:0; overflow:hidden; display:grid; place-items:center;
  background:radial-gradient(ellipse at 80% 90%, #28275c, transparent 63%),
    radial-gradient(ellipse at 20% 65%, #294678,transparent 65%), #101427 }
.workspace .wave { width:130%; height:67%; top:7%; right:-27%; opacity:.66; transform:rotate(-14deg);
  filter:drop-shadow(0 0 14px #8d8af891) }
.popup { position:absolute; right:22px; bottom:62px; width:min(352px,calc(100% - 28px)); padding:17px 18px 10px;
  max-height:calc(100dvh - 78px); overflow:auto; border-radius:16px; border-color:var(--wl-border);
  background:color-mix(in srgb,var(--wl-bg-raised) 95%,transparent);
  backdrop-filter:blur(30px); box-shadow:0 20px 65px #0306167d, 0 2px 10px #080b203d }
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
.track i { display:block; height:100%; border-radius:5px; background:var(--wl-accent) }
.meters>div+div i { background:var(--mint) }
.menu { padding:7px 0; border-block:1px solid var(--line); margin:0 -5px }
.menu button,.exit { width:100%; padding:0 9px; height:40px; gap:11px; border-radius:8px; font-size:13.5px; font-weight:500 }
.menu svg { color:var(--wl-text-2) }
.end { margin-left:auto }
.menu span.end:not(.notice) { color:var(--wl-text-3); font-size:12px }
.exit { color:var(--wl-text-2); margin:7px -5px 0; width:calc(100% + 10px); font-size:13px }
.taskbar { position:absolute; bottom:0; width:100%; height:49px; justify-content:flex-end; gap:13px; padding:0 18px;
  border-top:1px solid #ffffff21; color:#f8f7ff; backdrop-filter:blur(32px); background:#131421d9; font:12px/1.42 'Segoe UI',sans-serif }
.demo-label { margin-right:auto; color:#bbbacc }
.tray-icon { padding:7px; border-radius:5px; margin:0 -5px }
.tray-icon:hover,.lit { background:#ffffff1f }
.tray-icon .brand { --mint:#59dac1; --amber:#ffb36b; --wl-accent:#b9b4ff }
.date { text-align:right }
.restart { z-index:1 }
@media (max-width:440px) { .popup { right:14px } .demo-label { display:none } }
</style>
