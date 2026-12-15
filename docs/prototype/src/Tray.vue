<script setup lang="ts">
import { nextTick, watch, onMounted } from 'vue'
import { WlButton } from 'legato-ui'
import { Wifi, ChevronUp, Volume2 } from '@lucide/vue'
import { tray, game, exited, navigate } from './model'
import TrayPopup from './TrayPopup.vue'
import PaletteButton from './PaletteButton.vue'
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
    <PaletteButton v-if="!exited" class="tray-colors"/>
    <TrayPopup v-if="tray" :playing="game"/>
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
  background:var(--wallpaper) }
.workspace .wave { width:130%; height:67%; top:7%; right:-27%; opacity:.66; transform:rotate(-14deg);
  filter:drop-shadow(0 0 14px var(--glow)) }
.popup { position:absolute; right:22px; bottom:62px; width:min(352px,calc(100% - 28px));
  max-height:calc(100dvh - 78px); overflow:auto }
.tray-colors { position:absolute; top:18px; left:18px; background:var(--wl-bg-raised); box-shadow:var(--wl-shadow-card) }
@media (max-width:575px) and (max-height:540px) { .tray-colors { display:none } }
.taskbar { position:absolute; bottom:0; width:100%; height:49px; justify-content:flex-end; gap:13px; padding:0 18px;
  border-top:1px solid #ffffff21; color:#f6fafc; backdrop-filter:blur(32px); background:#141c23df; font:12px/1.42 'Segoe UI',sans-serif }
.demo-label { margin-right:auto; color:#b8c3ca }
.tray-icon { padding:7px; border-radius:5px; margin:0 -5px }
.tray-icon:hover,.lit { background:#ffffff1f }
.tray-icon .brand { --mode:var(--mode-bright); --brand-tail:var(--tail-bright) }
.date { text-align:right }
.restart { z-index:1 }
@media (max-width:440px) { .popup { right:14px } .demo-label { display:none } }
</style>
