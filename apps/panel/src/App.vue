<script setup lang="ts">
import { Activity, Bot, BriefcaseBusiness, Copy, Gamepad2, Keyboard, Layers, LayoutDashboard, Minus, Moon,
  PanelBottomOpen, Square, Sun, X, Zap } from '@lucide/vue'
import { WlButton, WlDialog } from 'legato-ui'
import { defineAsyncComponent, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import Brand from './Brand.vue'
import { busy, changed, control, current, dark, error, game, leaving, navigate, page,
  pages, reset, run, section, switching, usePanel } from './model'
import Overview from './Overview.vue'

const GameGroup = defineAsyncComponent(() => import('./GameGroup.vue'))
const Diagnostics = defineAsyncComponent(() => import('./Diagnostics.vue'))
const Automation = defineAsyncComponent(() => import('./Automation.vue'))
const Agents = defineAsyncComponent(() => import('./Agents.vue'))
const items = [
  { key: 'overview', icon: LayoutDashboard },
  { key: 'group', icon: Layers },
  { key: 'agents', icon: Bot },
  { key: 'diagnostics', icon: Activity },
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
  if (e.key === 'Escape' && !help.value && !leaving.value && page.value === 'projects' && changed.value && !document.querySelector('[role="dialog"]'))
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
          v-for="item in items" :key="item.key" class="row nav" :class="{ active: section === item.key }"
          :data-testid="item.key" :aria-label="pages[item.key]" :title="pages[item.key]"
          :aria-current="section === item.key ? 'page' : undefined" @click="navigate(item.key)"
        >
          <component :is="item.icon" :size="18" />
          <span>{{ pages[item.key] }}</span>
          <i
            v-if="item.key === 'diagnostics' && current?.diagnostics?.recording"
            class="recording" title="Идёт запись" data-testid="recording"
          />
        </button>
      </nav>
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
          <h1>{{ pages[section] }}</h1>
          <span v-if="switching || current?.busy" class="muted" role="status">Применяем изменения…</span>
        </div>
        <div class="row controls">
          <div id="group-action" />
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
        <GameGroup v-else-if="section === 'group'" />
        <Automation v-else-if="page === 'automation'" />
        <p v-else-if="page === 'agents' && current?.details === false" class="muted" role="status">
          Загружаем заявки и историю перегрузок…
        </p>
        <Agents v-else-if="page === 'agents'" />
        <Diagnostics v-else />
      </main>
    </div>
  </div>
  <WlDialog :visible="!!leaving" header="Сбросить выбор?" width="410px" @update:visible="leaving = undefined">
    <p class="muted">
      Изменения во вкладке «{{ pages[page] }}» ещё не сохранены.
    </p>
    <div class="row hotkey">
      <WlButton variant="secondary" @click="leaving = undefined">
        Остаться
      </WlButton>
      <WlButton @click="leaving && navigate(leaving.next, leaving.focus, true)">
        Сбросить и перейти
      </WlButton>
    </div>
  </WlDialog>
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
aside { background:var(--soft); border-right:1px solid var(--line); padding:0 12px; display:flex; flex-direction:column; overflow:auto }
aside .brand { height:74px; flex:none; padding-left:11px }
.nav { position:relative; padding:0 12px; height:41px; margin:3px 0; width:100%; font-size:13.5px; font-weight:500;
  gap:9px; color:var(--wl-text-2); border-radius:var(--wl-radius); text-align:left }
.nav span { white-space:nowrap; overflow:hidden; text-overflow:ellipsis }
.nav:hover { color:var(--wl-text); background:var(--wl-bg-hover) }
.nav.active { background:var(--wl-accent-soft); color:var(--wl-text-accent) }
.recording { margin-left:auto; width:8px; height:8px; background:var(--third); border-radius:50% }
.tools { margin-top:auto; padding:24px 0 0 }
.state { border-top:1px solid var(--line); margin-top:10px; height:60px; padding:0 12px; color:var(--mode); font-weight:550; gap:12px }
.state i { margin-left:auto; width:7px; height:7px; background:currentColor; border-radius:50%; box-shadow:0 0 9px color-mix(in srgb,currentColor 42%,transparent) }
.panel { min-width:0; display:flex; flex-direction:column; min-height:0 }
header { height:72px; flex:none; padding:0 17px 0 26px }
.title { gap:12px }
#group-action:not(:empty) { margin-right:14px }
.controls { gap:4px }
.separator { width:1px; height:17px; margin:0 7px; background:var(--line) }
.close:hover { background:#bf3951; color:white }
main { padding:0 26px 24px; overflow:auto; flex:1; scrollbar-width:thin; scrollbar-color:var(--wl-border) transparent }
.hotkey { margin-top:16px }
kbd { padding:4px 8px; background:var(--wl-bg-soft); border-radius:6px; font:500 13px var(--wl-font) }
@media (max-width:1000px) {
  .window { width:100%; height:100dvh; grid-template-columns:62px minmax(0,1fr); border-radius:0; border:none }
  .nav span,.state span,.state i,.separator { display:none }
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
