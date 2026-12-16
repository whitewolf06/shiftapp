<script setup lang="ts">
defineProps<{ small?: boolean, version?: string }>()
</script>

<template>
  <div class="brand">
    <svg viewBox="0 0 32 32" :width="small ? 21 : 30" aria-hidden="true">
      <path d="M2 16 13 3q1-1 3-1h11l-9 10h-4L5 22Z" fill="var(--mode)" />
      <path d="M30 16 19 29q-1 1-3 1H5l9-10h4l9-10Z" fill="var(--brand-tail)" />
    </svg>
    <span v-if="!small">ShiftApp</span>
    <small v-if="version" data-testid="core-version">v{{ version }}</small>
  </div>
</template>

<style scoped>
.brand { display:flex; align-items:center; gap:9px; font-size:21px; font-weight:700; letter-spacing:-.75px }
small { color:var(--wl-text-2); font-size:12px; font-weight:500; letter-spacing:0; overflow-wrap:anywhere }
@media (max-width:1000px) {
  .brand { flex-direction:column; gap:4px }
  small { font-size:11px; text-align:center }
}
</style>
