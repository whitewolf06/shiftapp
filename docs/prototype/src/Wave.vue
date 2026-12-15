<script setup lang="ts">
import { game } from './model'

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
        <stop stop-color="#8671ff" stop-opacity="0"/>
        <stop offset=".32" stop-color="#9881ff"/>
        <stop offset=".57" :stop-color="game ? '#ff819e' : '#63a3ff'"/>
        <stop offset=".81" :stop-color="game ? '#ffaf60' : '#45edc8'"/>
        <stop offset="1" :stop-color="game ? '#ffcf8a' : '#a6fff1'"/>
      </linearGradient>
    </defs>
    <g stroke="url(#flow)" fill="none">
      <path v-for="(d, i) in strokes" :key="i" :d="d" :opacity=".24 + .55 * (i / 71) ** 2"
        :stroke-width="i % 6 === 0 ? 1.2 : .8"/>
    </g>
  </svg>
</template>

<style scoped>
.wave { position:absolute; pointer-events:none; overflow:visible }
</style>
