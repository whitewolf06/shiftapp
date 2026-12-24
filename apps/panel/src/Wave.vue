<script setup lang="ts">
const props = defineProps<{ mode: 'work' | 'game' }>()
const strokes = Array.from({ length: 46 }, (_, n) => {
  const t = n / 45
  return props.mode === 'work'
    ? `M-5 ${105 - t * 80} C90 ${186 - t * 165} 170 ${-46 + t * 157} 296 ${46 + t * 79} S453 ${25 - 86 * t} 515 ${86 - 60 * t}`
    : `M-5 ${118 - t * 84} C148 ${43 + t * 97} 215 ${182 - t * 161} 321 ${95 - t * 41} S420 ${-17 + t * 162} 510 ${4 + t * 121}`
})
</script>

<template>
  <svg class="wave" viewBox="0 0 480 158" preserveAspectRatio="none" aria-hidden="true">
    <defs>
      <linearGradient :id="mode" x1="0%" x2="100%">
        <stop stop-color="var(--tone)" stop-opacity="0" />
        <stop offset=".48" stop-color="var(--tone)" stop-opacity=".53" />
        <stop offset=".87" stop-color="var(--tone)" />
      </linearGradient>
    </defs>
    <g :stroke="`url(#${mode})`" fill="none">
      <path v-for="(d, i) in strokes" :key="i" :d="d" :opacity=".29 + .55 * (i / 45) ** 2" :stroke-width="i % 5 ? .82 : 1.2" />
    </g>
  </svg>
</template>

<style scoped>
.wave { position:absolute; pointer-events:none; mask-image:linear-gradient(transparent,#000 23%,#000 78%,transparent) }
</style>
