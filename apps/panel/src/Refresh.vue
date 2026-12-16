<script setup lang="ts">
import { RefreshCw } from '@lucide/vue'
import { loading, refresh, updatedAt } from './model'
</script>

<template>
  <div class="row refresh">
    <span>{{ loading ? 'Обновляем…' : updatedAt ? `Обновлено в ${updatedAt}` : '' }}</span>
    <button
      class="icon" title="Обновить список проектов" aria-label="Обновить список проектов"
      :disabled="loading" @click="refresh"
    >
      <RefreshCw :size="15" />
    </button>
  </div>
</template>

<style scoped>
.refresh { color:var(--wl-text-3); font-size:12px; gap:4px; white-space:nowrap }
@media (max-width:920px) { .refresh span { display:none } }
</style>
