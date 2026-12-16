<script setup lang="ts">
const strokes = Array.from({ length: 72 }, (_, n) => {
  const t = n / 71
  return [
    'M-8', 136 - 91 * t,
    'C105', 120 - 110 * t, '124', 25 + t * 110, '234', 53 + 72 * t,
    'S369', 172 - 182 * t, '462', 97 - 112 * t,
    'S608', 32 + 172 * t, '670', 10 + 100 * t,
  ].join(' ')
})
</script>

<template>
  <svg class="wave" viewBox="0 0 600 158" preserveAspectRatio="none" aria-hidden="true">
    <defs>
      <linearGradient id="flow" x1="0%" x2="100%">
        <stop stop-color="var(--tail-bright)" stop-opacity="0" />
        <stop offset=".32" stop-color="var(--tail-bright)" />
        <stop offset=".58" stop-color="color-mix(in srgb, var(--tail-bright), var(--mode-bright))" />
        <stop offset=".81" stop-color="var(--mode-bright)" />
        <stop offset="1" stop-color="color-mix(in srgb, var(--mode-bright) 60%, white)" />
      </linearGradient>
    </defs>
    <g stroke="url(#flow)" fill="none">
      <path
        v-for="(d, i) in strokes" :key="i" :d="d" :opacity=".24 + .55 * (i / 71) ** 2"
        :stroke-width="i % 6 === 0 ? 1.2 : .8"
      />
    </g>
  </svg>
</template>

<style scoped>
.wave { position:absolute; pointer-events:none; overflow:visible }
</style>
