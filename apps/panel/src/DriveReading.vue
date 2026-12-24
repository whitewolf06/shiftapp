<script setup lang="ts">
import type { DriveValues } from './drive'
import { HardDrive } from '@lucide/vue'
import { computed } from 'vue'
import { driveNumber, driveValue } from './drive'
import { percent } from './selection'

const props = defineProps<{ data?: DriveValues<number | string | null> | null }>()
const busy = computed(() => driveValue(props.data?.disk_c_busy_pct, 100))
const age = computed(() => driveValue(props.data?.disk_c_age_ms, 3000))
</script>

<template>
  <section class="drive" aria-label="Замер диска C:">
    <b class="row"><HardDrive :size="16" />Диск C:<strong v-if="busy !== null">{{ percent(busy) }}</strong></b>
    <template v-if="busy !== null">
      <span>Чтение <strong>{{ driveNumber(driveValue(data?.disk_c_read_ms), ' мс') }}</strong></span>
      <span>Запись <strong>{{ driveNumber(driveValue(data?.disk_c_write_ms), ' мс') }}</strong></span>
      <span>Очередь <strong>{{ driveNumber(driveValue(data?.disk_c_queue)) }}</strong></span>
      <span v-if="age !== null" title="Сколько времени прошло между замером диска и записью этой строки">Возраст замера <strong>{{ driveNumber(age, ' мс') }}</strong></span>
    </template>
    <span v-else>Нет свежего замера</span>
  </section>
</template>

<style scoped>
.drive { display:flex; flex-wrap:wrap; align-items:center; gap:6px 18px; margin-top:10px; padding:9px 12px; border-radius:9px; background:var(--soft); font-size:12px; color:var(--wl-text-2); font-variant-numeric:tabular-nums }
b,strong { color:var(--wl-text); font-weight:600 }
b { font-size:13px; gap:6px }
svg { color:var(--disk) }
span { white-space:nowrap }
span strong { margin-left:3px }
</style>
