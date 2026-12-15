<script setup lang="ts">
import { onMounted, onUnmounted, watchEffect, watch, nextTick } from 'vue'
import { WlDialog } from 'legato-ui'
import { LayoutDashboard, Folders, Clock3, SquarePen, Minus, Square, Copy, X, Moon, Sun,
  Keyboard, PanelBottomOpen, Gamepad2, BriefcaseBusiness } from '@lucide/vue'
import { game, group, pages, page, tray, hidden, maximized, dark, help, candidates, mode,
  changed, confirmation, count, draft, selected, exited, navigate, showTray, type Page } from './model'
import Brand from './Brand.vue'
import Mark from './Mark.vue'
import Overview from './Overview.vue'
import Projects from './Projects.vue'
import Review from './Review.vue'
import Tray from './Tray.vue'

const items = [
  { key: 'overview', icon: LayoutDashboard }, { key: 'projects', icon: Folders }, { key: 'review', icon: Clock3 },
] as const
const shortcuts = [['Работа', 'F9'], ['Сменить режим', 'F10'], ['Игра', 'F11']]
function switchPage(key: Page) { navigate(key) }
function minimize() {
  hidden.value = true
  tray.value = false
}
function keydown(e: KeyboardEvent) {
  if (exited.value || confirmation.value || help.value) return
  if (e.key === 'Escape' && tray.value) { tray.value = false; return }
  if (e.key === 'Escape' && changed.value) draft.value = [...selected.value]

}
onMounted(() => window.addEventListener('keydown', keydown))
onUnmounted(() => window.removeEventListener('keydown', keydown))
watchEffect(() => { document.documentElement.dataset.wlTheme = dark.value ? 'legato-dark' : 'legato' })
watch(page, async () => { await nextTick(); document.querySelector('main')?.scrollTo(0, 0) })
</script>

<template>
  <div class="desktop" :class="{ playing: game }">
    <Tray v-if="hidden"/>
    <div v-else class="window" :class="{ maximized }">
      <aside>
        <Brand/>
        <nav aria-label="Разделы">
          <button v-for="item in items" :key="item.key" class="row nav" :class="{ active: page === item.key }"
            :aria-label="pages[item.key]" :aria-current="page === item.key ? 'page' : undefined"
            @click="switchPage(item.key)">
            <component :is="item.icon" :size="18"/>
            <span>{{ pages[item.key] }}</span>
            <b v-if="item.key === 'review' && candidates.length" class="pill notice">{{ candidates.length }}</b>
          </button>
        </nav>
        <section class="saved">
          <div class="row spread">
            <h3>Игровая группа</h3>
            <button class="icon" aria-label="Состав игровой группы" title="Состав игровой группы"
              @click="navigate('projects')"><SquarePen :size="15"/></button>
          </div>
          <button v-for="p in group" :key="p.name" class="row nav shortcut"
            @click="navigate('projects',p.name)">
            <Mark :project="p" small/><span>{{ p.name }}</span><em>{{ count(selected, p) }}</em>
          </button>
          <button v-if="!group.length" class="link" @click="navigate('projects')">Выбрать проекты</button>
        </section>
        <div class="tools">
          <button class="row nav" aria-label="Горячие клавиши" @click="help = true">
            <Keyboard :size="18"/><span>Горячие клавиши</span>
          </button>
          <button class="row nav" aria-label="Меню в трее" @click="showTray">
            <PanelBottomOpen :size="18"/><span>Меню в трее</span>
          </button>
          <div class="row state">
            <component :is="game ? Gamepad2 : BriefcaseBusiness" :size="17"/>
            <span>{{ mode }}</span><i/>
          </div>
        </div>
      </aside>
      <div class="panel">
        <header class="row spread">
          <div class="row title"><h1>{{ pages[page] }}</h1><span title="Демонстрационные данные. Кнопки меняют только макет.">Демо</span></div>
          <div class="row controls">
            <button class="icon theme" :aria-label="dark ? 'Светлая тема' : 'Тёмная тема'" @click="dark = !dark">
              <Sun v-if="dark" :size="17"/><Moon v-else :size="17"/>
            </button>
            <span class="separator"/>
            <button class="icon" aria-label="Свернуть" @click="minimize"><Minus :size="16"/></button>
            <button class="icon scale" :aria-label="maximized ? 'Восстановить размер' : 'Развернуть'" @click="maximized = !maximized">
              <Copy v-if="maximized" :size="14"/><Square v-else :size="13"/>
            </button>
            <button class="icon close" aria-label="Закрыть панель" @click="showTray"><X :size="17"/></button>
          </div>
        </header>
        <main>
          <Overview v-if="page === 'overview'"/>
          <Projects v-else-if="page === 'projects'"/>
          <Review v-else/>
        </main>
      </div>
    </div>
    <WlDialog v-model:visible="help" header="Горячие клавиши" width="410px" dismissible>
      <p class="muted">Это сочетания установленного ShiftApp. Для проверки макета используй кнопки, чтобы случайно не переключить настоящий режим.</p>
      <div v-for="[name, key] in shortcuts" :key="name" class="row spread hotkey">
        {{ name }} <kbd>Ctrl + Alt + {{ key }}</kbd>
      </div>
    </WlDialog>
  </div>
</template>

<style scoped>
.desktop { --mode:var(--mint); display:grid; place-items:center; min-height:100dvh; padding:22px;
  background:radial-gradient(ellipse 70% 100% at 100% 20%,#214250,transparent),
    radial-gradient(ellipse 70% 100% at 0 90%,#392e61,transparent),#121828 }
.desktop.playing { --mode:var(--amber) }
.window { display:grid; grid-template-columns:228px minmax(0,1fr); width:min(1144px,100%);
  height:min(808px,calc(100dvh - 44px)); min-height:590px; background:var(--wl-bg);
  border-radius:15px; border:1px solid var(--wl-border); overflow:hidden;
  box-shadow:0 32px 80px #05051659,0 3px 15px #080a1c38 }
.window.maximized { position:fixed; inset:0; width:100%; height:100dvh; border:0; border-radius:0 }
aside { background:var(--soft); border-right:1px solid var(--line); padding:0 12px; display:flex; flex-direction:column; overflow:auto }
aside .brand { height:74px; flex:none; padding-left:11px }
.nav { padding:0 12px; height:41px; margin:3px 0; width:100%; font-size:13.5px; font-weight:500;
  gap:9px; color:var(--wl-text-2); border-radius:var(--wl-radius); text-align:left }
.nav span { white-space:nowrap; overflow:hidden; text-overflow:ellipsis }
.nav:hover { color:var(--wl-text); background:var(--wl-bg-hover) }
.nav.active { background:var(--wl-accent-soft); color:var(--wl-text-accent) }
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
.title span { padding:2px 7px; border:1px solid var(--wl-border); font-size:11px; color:var(--wl-text-3); border-radius:6px }
.controls { gap:4px }
.separator { width:1px; height:17px; margin:0 7px; background:var(--line) }
.close:hover { background:#bf3951; color:white }
main { padding:0 26px 24px; overflow:auto; flex:1; scrollbar-width:thin; scrollbar-color:var(--wl-border) transparent }
.hotkey { margin-top:16px }
kbd { padding:4px 8px; background:var(--wl-bg-soft); border-radius:6px; font:500 13px var(--wl-font) }
@media (max-width:1000px) {
  .desktop { padding:0 }
  .window { width:100%; height:100dvh; grid-template-columns:62px minmax(0,1fr); border-radius:0; border:none }
  .nav span,.nav b,.saved,.state span,.state i,.separator,.scale { display:none }
  .nav,.state,aside .brand { padding:0; justify-content:center }
  aside { padding:0 8px }
  aside :deep(.brand span) { display:none }
  main { padding:0 14px 16px }
  header { padding:0 12px 0 14px; height:62px }
}
@media (max-width:600px) {
  .window { grid-template-columns:minmax(0,1fr); grid-template-rows:1fr 55px; min-height:0 }
  aside { grid-row:2; flex-direction:row; border-top:1px solid var(--line); overflow:hidden }
  aside .brand,.state { display:none }
  nav,.tools { display:flex; flex:1; padding:0; margin:0; align-items:center }
  nav { flex:1.5 }
  .controls { gap:0 }
  .title { gap:7px }
  h1 { font-size:18px }
}
</style>
