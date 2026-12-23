<script setup lang="ts">
import { Activity, Bot, BriefcaseBusiness, Clock3, Container, Copy, Folders, Gamepad2, Keyboard, LayoutDashboard, Minus, Moon,
  PanelBottomOpen, PanelsTopLeft, Square, SquarePen, Sun, X, Zap } from '@lucide/vue'
import { WlDialog } from 'legato-ui'
import { defineAsyncComponent, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import Brand from './Brand.vue'
import Mark from './Mark.vue'
import { busy, changed, chosen, control, current, dark, error, game, group, navigate, page,
  pages, policies, reset, run, selected, switching, usePanel, watched } from './model'
import Overview from './Overview.vue'
import { root } from './selection'

const Diagnostics = defineAsyncComponent(() => import('./Diagnostics.vue'))
const Docker = defineAsyncComponent(() => import('./Docker.vue'))
const Projects = defineAsyncComponent(() => import('./Projects.vue'))
const Applications = defineAsyncComponent(() => import('./Applications.vue'))
const Servers = defineAsyncComponent(() => import('./Servers.vue'))
const Automation = defineAsyncComponent(() => import('./Automation.vue'))
const Agents = defineAsyncComponent(() => import('./Agents.vue'))
const items = [
  { key: 'overview', icon: LayoutDashboard },
  { key: 'projects', icon: Folders },
  { key: 'apps', icon: PanelsTopLeft },
  { key: 'docker', icon: Container },
  { key: 'agents', icon: Bot },
  { key: 'diagnostics', icon: Activity },
  { key: 'servers', icon: Clock3 },
  { key: 'automation', icon: Zap },
] as const
const shortcuts = [['Работа', 'F9', 1], ['Сменить режим', 'F10', 0], ['Игра', 'F11', 2]] as const
const maximized = ref(false)
const help = ref(false)

async function checkMaximized() {
  maximized.value = Boolean(await control('isMaximized'))
}
let resizeTimer: number | undefined
function resize() {
  window.clearTimeout(resizeTimer)
  if (!document.hidden)
    resizeTimer = window.setTimeout(checkMaximized, 80)
}
function keydown(e: KeyboardEvent) {
  if (e.key === 'Escape' && !help.value && changed.value)
    reset()
}

usePanel()
watch(page, async () => {
  await nextTick()
  document.querySelector('main')?.scrollTo(0, 0)
})
onMounted(() => {
  void checkMaximized()
  document.addEventListener('visibilitychange', resize)
  window.addEventListener('resize', resize)
  window.addEventListener('keydown', keydown)
})
onUnmounted(() => {
  window.clearTimeout(resizeTimer)
  document.removeEventListener('visibilitychange', resize)
  window.removeEventListener('resize', resize)
  window.removeEventListener('keydown', keydown)
})
</script>

<template>
  <div class="window">
    <aside>
      <Brand :version="current?.version" data-tauri-drag-region />
      <nav aria-label="Разделы">
        <button
          v-for="item in items" :key="item.key" class="row nav" :class="{ active: page === item.key }"
          :data-testid="item.key" :aria-label="pages[item.key]" :title="pages[item.key]"
          :aria-current="page === item.key ? 'page' : undefined" @click="navigate(item.key)"
        >
          <component :is="item.icon" :size="18" />
          <span>{{ pages[item.key] }}</span>
          <em v-if="(item.key === 'docker' && policies?.docker.enabled) || (item.key === 'projects' && policies?.node.enabled)">Авто</em>
          <em v-else-if="item.key === 'docker' && current?.docker?.items.length">{{ current.docker.items.length }}</em>
          <em v-else-if="item.key === 'apps' && current?.apps?.rules.length">{{ current.apps.rules.length }}</em>
          <i
            v-if="item.key === 'diagnostics' && current?.diagnostics?.recording"
            class="recording" title="Идёт запись" data-testid="recording"
          />
        </button>
      </nav>
      <section class="saved">
        <div class="row spread">
          <h3>Игровая группа</h3>
          <button
            class="icon" aria-label="Состав игровой группы" title="Состав игровой группы"
            @click="navigate(current?.apps?.rules.length && !selected.length && !watched.length && !policies?.node.enabled ? 'apps' : 'projects')"
          >
            <SquarePen :size="15" />
          </button>
        </div>
        <button
          v-for="p in policies?.node.enabled ? [] : group" :key="root(p)" class="row nav shortcut" :title="p.root ?? p.name"
          @click="navigate('projects', root(p))"
        >
          <Mark :project="p" small /><span>{{ p.name }}</span><em>{{ p.members.filter(chosen).length }}</em>
        </button>
        <button v-if="policies?.node.enabled" class="link" @click="navigate('projects')">
          Node.js · {{ policies.node.except.length ? `кроме ${policies.node.except.length}` : 'все проекты' }}
        </button>
        <button v-else-if="!group.length && (selected.length || watched.length || !current?.apps?.rules.length)" class="link" @click="navigate('projects')">
          {{ selected.length || watched.length ? current?.title : 'Выбрать проекты' }}
        </button>
        <button v-if="current?.apps?.rules.length" class="link" @click="navigate('apps')">
          Приложения · {{ current.apps.rules.length }}
        </button>
        <button v-if="policies?.docker.enabled" class="link" @click="navigate('docker')">
          Docker · {{ policies.docker.except.length ? `кроме ${policies.docker.except.length}` : 'пауза всем' }}
        </button>
      </section>
      <div class="tools">
        <button class="row nav" title="Горячие клавиши" aria-label="Горячие клавиши" @click="help = true">
          <Keyboard :size="18" /><span>Горячие клавиши</span>
        </button>
        <button class="row nav" title="Закрыть панель и оставить ShiftApp в трее" aria-label="В трей" @click="control('close')">
          <PanelBottomOpen :size="18" /><span>В трей</span>
        </button>
        <div class="row state">
          <component :is="game ? Gamepad2 : BriefcaseBusiness" :size="17" />
          <span>{{ !current ? 'Подключение…' : game ? 'Игра' : 'Работа' }}</span><i />
        </div>
      </div>
    </aside>
    <div class="panel">
      <header class="row spread" data-tauri-drag-region>
        <div class="row title">
          <h1>{{ pages[page] }}</h1>
          <span v-if="switching || current?.busy" class="muted" role="status">Применяем изменения…</span>
        </div>
        <div class="row controls">
          <button
            class="icon theme" :aria-label="dark ? 'Светлая тема' : 'Тёмная тема'"
            :title="dark ? 'Светлая тема' : 'Тёмная тема'" :disabled="busy" @click="run('theme')"
          >
            <Sun v-if="dark" :size="17" /><Moon v-else :size="17" />
          </button>
          <span class="separator" />
          <button class="icon" aria-label="Свернуть" @click="control('minimize')">
            <Minus :size="16" />
          </button>
          <button class="icon" :aria-label="maximized ? 'Восстановить размер' : 'Развернуть'" @click="control('toggleMaximize')">
            <Copy v-if="maximized" :size="14" /><Square v-else :size="13" />
          </button>
          <button class="icon close" aria-label="Закрыть панель" @click="control('close')">
            <X :size="17" />
          </button>
        </div>
      </header>
      <div v-if="error" role="alert">
        {{ error }}
      </div>
      <main>
        <Overview v-if="page === 'overview'" />
        <Projects v-else-if="page === 'projects'" />
        <Applications v-else-if="page === 'apps'" />
        <Docker v-else-if="page === 'docker'" />
        <Servers v-else-if="page === 'servers'" :key="current?.navigation" />
        <Automation v-else-if="page === 'automation'" />
        <Agents v-else-if="page === 'agents'" />
        <Diagnostics v-else />
      </main>
    </div>
  </div>
  <WlDialog v-model:visible="help" header="Горячие клавиши" width="410px" dismissible>
    <p class="muted">
      Можно переключать режимы, даже когда панель закрыта.
    </p>
    <div class="row spread hotkey">
      Аварийный сброс
      <kbd v-if="current?.agents?.guard?.key_registered">Ctrl + Alt + Shift + Del</kbd>
      <span v-else class="muted">{{ current?.agents?.guard?.settings?.hotkey === false ? 'Выключено' : 'Недоступно' }}</span>
    </div>
    <div class="row spread hotkey">
      Отметить зависание при записи
      <kbd v-if="current?.mark_key">Ctrl + Alt + F8</kbd>
      <span v-else class="muted">Недоступно</span>
    </div>
    <div v-for="[name, key, index] in shortcuts" :key="name" class="row spread hotkey">
      {{ name }}
      <kbd v-if="current?.keys[index]">Ctrl + Alt + {{ key }}</kbd>
      <span v-else class="muted">Недоступно</span>
    </div>
  </WlDialog>
</template>

<style scoped>
.window { display:grid; grid-template-columns:228px minmax(0,1fr); width:100%; height:100dvh; overflow:hidden }
[role=alert] { margin:0 26px 12px; padding:10px 14px; color:var(--amber);
  background:var(--wl-bg-raised); border-radius:var(--wl-radius); overflow-wrap:anywhere }
header .title, aside :deep(.brand > *) { pointer-events:none }
.saved .link { display:block; padding:4px 11px; text-align:left; overflow-wrap:anywhere }
aside { background:var(--soft); border-right:1px solid var(--line); padding:0 12px; display:flex; flex-direction:column; overflow:auto }
aside .brand { height:74px; flex:none; padding-left:11px }
.nav { position:relative; padding:0 12px; height:41px; margin:3px 0; width:100%; font-size:13.5px; font-weight:500;
  gap:9px; color:var(--wl-text-2); border-radius:var(--wl-radius); text-align:left }
.nav span { white-space:nowrap; overflow:hidden; text-overflow:ellipsis }
.nav:hover { color:var(--wl-text); background:var(--wl-bg-hover) }
.nav.active { background:var(--wl-accent-soft); color:var(--wl-text-accent) }
.recording { margin-left:auto; width:8px; height:8px; background:var(--third); border-radius:50% }
.nav b, .nav em { margin-left:auto }
.nav em { font-size:12px; font-weight:400; font-style:normal; color:var(--wl-text-3) }
.saved { margin-top:19px; padding-top:15px; border-top:1px solid var(--line) }
.saved>div { margin:0 3px 5px 11px }
.saved h3 { font-size:11px; color:var(--wl-text-3); text-transform:uppercase; letter-spacing:1px; font-weight:600 }
.shortcut { height:35px; font-weight:450; gap:9px; padding-left:10px }
.tools { margin-top:auto; padding:24px 0 0 }
.state { border-top:1px solid var(--line); margin-top:10px; height:60px; padding:0 12px; color:var(--mode); font-weight:550; gap:12px }
.state i { margin-left:auto; width:7px; height:7px; background:currentColor; border-radius:50%; box-shadow:0 0 9px color-mix(in srgb,currentColor 42%,transparent) }
.panel { min-width:0; display:flex; flex-direction:column; min-height:0 }
header { height:72px; flex:none; padding:0 17px 0 26px }
.title { gap:12px }
.controls { gap:4px }
.separator { width:1px; height:17px; margin:0 7px; background:var(--line) }
.close:hover { background:#bf3951; color:white }
main { padding:0 26px 24px; overflow:auto; flex:1; scrollbar-width:thin; scrollbar-color:var(--wl-border) transparent }
.hotkey { margin-top:16px }
kbd { padding:4px 8px; background:var(--wl-bg-soft); border-radius:6px; font:500 13px var(--wl-font) }
@media (max-width:1000px) {
  .window { width:100%; height:100dvh; grid-template-columns:62px minmax(0,1fr); border-radius:0; border:none }
  .nav span,.nav b,.nav em,.saved,.state span,.state i,.separator { display:none }
  .nav,.state,aside .brand { padding:0; justify-content:center }
  .recording { position:absolute; right:5px; top:6px }
  aside { padding:0 8px }
  aside :deep(.brand span) { display:none }
  main { padding:0 14px 16px }
  header { padding:0 12px 0 14px; height:62px }
}
@media (max-height:620px) {
  aside .brand { height:62px }
  .nav { height:34px; margin:1px 0 }
  .tools { padding-top:8px }
  .state { height:40px; margin-top:4px }
}
</style>
