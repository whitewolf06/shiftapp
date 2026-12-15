<script setup lang="ts">
import type { Project } from './model'
defineProps<{ project: Project; small?: boolean }>()
</script>

<template>
  <span class="mark" :class="{ small }" :style="{ color: 'var(--' + project.color + ')' }">
    <component :is="project.icon" :size="small ? 16 : 18" />
  </span>
</template>

<style scoped>
.mark { display:grid; place-items:center; flex:none; background:color-mix(in srgb, currentColor 12%, transparent);
  width:31px; height:31px; border-radius:var(--wl-radius) }
.small { width:22px; height:22px; border-radius:6px }
</style>
