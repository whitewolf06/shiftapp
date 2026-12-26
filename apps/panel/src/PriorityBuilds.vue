<script setup lang="ts">
import type { PriorityBuild } from './agents'
import { ListOrdered } from '@lucide/vue'
import { WlButton } from 'legato-ui'
import { busy, run } from './model'

defineProps<{ builds: PriorityBuild[] }>()

const labels = {
  waiting: 'Ожидает',
  ready: 'Запускается',
  running: 'Собирается',
  done: 'Собрано',
  failed: 'Ошибка',
  cancelled: 'Отменено',
  expired: 'Время ожидания истекло',
}
const waitingReasons: Record<string, string> = {
  cpu: 'Нет запаса CPU',
  ram: 'Нет запаса памяти',
  capacity: 'Активные заявки заняли все места',
  game: 'Включена «Игра»',
  overload: 'Действует защита от перегрузки',
  unavailable: 'Ждём замера нагрузки',
}
</script>

<template>
  <section v-if="builds.length" class="surface priority">
    <h2 class="row">
      <ListOrdered :size="19" /> Приоритетные сборки
    </h2>
    <article v-for="build in builds" :key="build.id" class="row spread">
      <div>
        <b>{{ build.project }}</b>
        <small>{{ build.job }}</small>
      </div>
      <div class="row queue-action">
        <div>
          <b>{{ labels[build.phase] }}</b>
          <small v-if="build.phase === 'waiting'">{{ waitingReasons[build.reason] || 'По очереди' }}</small>
        </div>
        <WlButton
          v-if="build.phase === 'waiting' || build.phase === 'ready'"
          :disabled="busy" @click="run({ kind: 'cancel_priority', id: build.id })"
        >
          Отменить
        </WlButton>
      </div>
    </article>
  </section>
</template>

<style scoped>
.priority { padding:18px 20px }
h2 svg { color:var(--wl-text-accent) }
article { margin-top:12px; padding-top:12px; border-top:1px solid var(--line); gap:10px; flex-wrap:wrap }
small { display:block; margin-top:4px; color:var(--wl-text-2); overflow-wrap:anywhere }
.queue-action { gap:12px }
</style>
