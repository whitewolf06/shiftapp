<script setup lang="ts">
import { inventoryError, loading, sampled } from './model'
</script>

<template>
  <div class="empty" role="status">
    <template v-if="inventoryError">
      {{ inventoryError }}
    </template>
    <template v-else-if="loading || !sampled">
      Ищем рабочие процессы…
    </template>
    <slot v-else>
      Рабочих процессов пока нет. Запусти проект и обнови список.
    </slot>
  </div>
</template>
