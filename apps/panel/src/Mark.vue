<script setup lang="ts">
import type { Project } from './client'
import { Activity, Box, FolderSearch, Layers3, Orbit, Terminal } from '@lucide/vue'
import { computed } from 'vue'

const props = defineProps<{ project: Project, small?: boolean }>()
const icons = [Layers3, Box, Orbit, Activity, Terminal]
const colors = ['primary', 'secondary', 'third']
const hash = computed(() => Array.from(props.project.root ?? '')
  .reduce((value, ch) => (value * 31 + ch.charCodeAt(0)) >>> 0, 0))
</script>

<template>
  <span class="mark" :class="{ small }" :style="{ color: `var(--${colors[hash % colors.length] })` }">
    <component :is="project.root ? icons[hash % icons.length] : FolderSearch" :size="small ? 16 : 18" />
  </span>
</template>

<style scoped>
.mark { display:grid; place-items:center; flex:none; background:color-mix(in srgb, currentColor 12%, transparent);
  width:31px; height:31px; border-radius:var(--wl-radius) }
.small { width:22px; height:22px; border-radius:6px }
</style>
