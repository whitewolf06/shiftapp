<script setup lang="ts">
import { game } from './model'
defineProps<{ small?: boolean }>()
</script>

<template>
  <div class="brand">
    <svg viewBox="0 0 32 32" :width="small ? 21 : 30" aria-hidden="true">
      <path d="M2 16 13 3q1-1 3-1h11l-9 10h-4L5 22Z" :fill="game ? 'var(--amber)' : 'var(--mint)'"/>
      <path d="M30 16 19 29q-1 1-3 1H5l9-10h4l9-10Z" fill="var(--wl-accent)"/>
    </svg>
    <span v-if="!small">ShiftApp</span>
  </div>
</template>

<style scoped>
.brand { display:flex; align-items:center; gap:9px; font-size:21px; font-weight:700; letter-spacing:-.75px }
</style>
