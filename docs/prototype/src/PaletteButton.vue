<script setup lang="ts">
import { Palette } from '@lucide/vue'
import { comparing, galleryBuild, palette } from './palettes'
</script>

<template>
  <button v-if="galleryBuild" class="palette-button row" aria-label="Сравнить палитры" :title="'Палитра · ' + palette.name"
    @click="comparing = true">
    <Palette :size="16"/>
    <span class="chips" aria-hidden="true"><i/><i/><i/></span>
  </button>
</template>

<style scoped>
.palette-button { color:var(--wl-text-2); border-radius:8px; padding:0 9px; height:31px; gap:6px }
.palette-button:hover { background:var(--wl-bg-hover); color:var(--wl-text) }
.chips { display:flex; padding-left:3px }
.chips i { margin-left:-3px; height:12px; width:12px; border-radius:50%; border:1px solid var(--wl-bg);
  background:var(--primary) }
.chips i:nth-child(2) { background:var(--secondary) }
.chips i:last-child { background:var(--third) }
@media (max-width:560px) { .chips { display:none } }
</style>
