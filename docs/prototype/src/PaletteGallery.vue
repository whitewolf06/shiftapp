<script setup lang="ts">
import { ref, onMounted } from 'vue'
import { WlSegmented } from 'legato-ui'
import { Moon, Sun, X, ArrowUpRight } from '@lucide/vue'
import { dark } from './model'
import { colors, comparing, palette, palettes } from './palettes'
import TrayPopup from './TrayPopup.vue'

const dialog = ref<HTMLDialogElement>()
// Previewing a profile must never switch the profile behind the gallery.
const preview = ref<'game' | 'work'>('game')
const modes = [
  { value: 'work', label: 'Работа', icon: 'briefcase' },
  { value: 'game', label: 'Игра', icon: 'lightning' },
] as const
onMounted(() => dialog.value?.showModal())
function choose(item: typeof palettes[number]) {
  palette.value = item
  dialog.value?.close()
}
</script>

<template>
  <dialog ref="dialog" aria-labelledby="palette-title" @close="comparing = false" @keydown.esc.stop>
    <div class="board">
      <div class="row spread head">
        <div>
          <h1 id="palette-title" autofocus tabindex="-1">Палитры ShiftApp</h1>
          <p>Нажми на вариант, чтобы примерить его в прототипе.</p>
        </div>
        <div class="row controls">
          <WlSegmented :options="modes" aria-label="Режим для сравнения" :model-value="preview"
            @update:model-value="v => preview = v || preview"/>
          <button class="icon" :aria-label="dark ? 'Светлая тема' : 'Тёмная тема'" @click="dark = !dark">
            <Sun v-if="dark" :size="18"/><Moon v-else :size="18"/>
          </button>
          <button class="icon" aria-label="Закрыть сравнение" @click="dialog?.close()"><X :size="18"/></button>
        </div>
      </div>
      <div class="samples">
        <article v-for="item in palettes" :key="item.id" :style="colors(item, dark, preview === 'game')">
          <div class="row spread label">
            <h2>{{ item.name }}</h2>
            <div class="row chips" aria-hidden="true"><i/><i/><i/></div>
          </div>
          <TrayPopup inert aria-hidden="true" preview :playing="preview === 'game'" />
          <button class="select" :aria-label="'Применить палитру «' + item.name + '»'" @click="choose(item)">
            <span class="row">Применить <ArrowUpRight :size="15"/></span>
          </button>
        </article>
      </div>
    </div>
  </dialog>
</template>

<style scoped>
dialog { box-sizing:border-box; width:100%; height:100dvh; max-width:none; max-height:none; padding:0; border:0;
  inset:0; background:var(--wl-bg); color:var(--wl-text); overflow-y:auto; overscroll-behavior:contain }
dialog[open] { display:grid; align-content:safe center }
dialog::backdrop { background:var(--wl-bg) }
.board { width:min(100%,1548px); padding:34px 32px; margin:auto }
.head { padding:0 2px 24px; flex-wrap:wrap; gap:16px; border-bottom:1px solid var(--line) }
h1 { outline:none; font-size:27px; letter-spacing:-.85px }
p { margin-top:5px; color:var(--wl-text-2); font-size:14px }
.controls { gap:12px }
.controls :deep([aria-pressed="true"]) { background:var(--wl-accent); color:var(--wl-on-accent) }
.samples { display:grid; grid-template-columns:repeat(4,minmax(0,1fr)); gap:22px; margin-top:27px }
article { position:relative; min-width:0 }
.label { padding:0 3px; margin-bottom:14px }
.chips { gap:5px }
.chips i { width:17px; height:17px; border-radius:50%; background:var(--primary) }
.chips i:nth-child(2) { background:var(--secondary) }
.chips i:last-child { background:var(--third) }
.popup { box-shadow:0 12px 24px #020a1014; background:var(--wl-bg-raised) }
.select { position:absolute; inset:0; width:100%; border-radius:15px }
.select span { position:absolute; top:-2px; right:0; padding:6px 9px; font-weight:550;
  border-radius:7px; background:var(--primary); color:var(--wl-on-accent); font-size:12px; opacity:0 }
article:is(:hover,:focus-within) .chips { opacity:0 }
article:is(:hover,:focus-within) .popup { border-color:var(--primary) }
.select:is(:hover,:focus-visible) span { opacity:1 }
.select:focus-visible { outline:2px solid var(--primary); outline-offset:5px }
@media (max-width:1220px) { .board { max-width:805px } .samples { grid-template-columns:repeat(2,minmax(0,1fr)) } }
@media (max-width:725px) {
  .board { max-width:400px; padding:22px 14px }
  .samples { grid-template-columns:1fr; gap:26px }
  .controls { width:100%; justify-content:space-between; gap:3px }
  .head { padding-bottom:16px }
}
</style>
