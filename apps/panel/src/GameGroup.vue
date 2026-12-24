<script setup lang="ts">
import { Clock3, Plus } from '@lucide/vue'
import { WlButton, WlDialog } from 'legato-ui'
import { defineAsyncComponent, ref, watch } from 'vue'
import GroupSummary from './GroupSummary.vue'
import { busy, current, game, navigate, page, pages } from './model'

const Docker = defineAsyncComponent(() => import('./Docker.vue'))
const Projects = defineAsyncComponent(() => import('./Projects.vue'))
const Applications = defineAsyncComponent(() => import('./Applications.vue'))
const Servers = defineAsyncComponent(() => import('./Servers.vue'))
const tabs = ['group', 'projects', 'apps', 'docker', 'servers'] as const
const picking = ref(false)
watch([game, page], () => { picking.value = false })
</script>

<template>
  <Teleport to="#group-action">
    <WlButton variant="primary" :disabled="game || busy || !current?.apps" :title="game ? 'Добавлять программы можно в «Работе»' : undefined" @click="picking = true">
      <span class="row add"><Plus :size="16" /> Добавить приложение</span>
    </WlButton>
  </Teleport>
  <nav class="row" aria-label="Игровая группа">
    <button
      v-for="tab in tabs" :key="tab" class="row" :data-testid="tab === 'group' ? 'summary' : tab"
      :aria-current="page === tab ? 'page' : undefined" @click="navigate(tab)"
    >
      <Clock3 v-if="tab === 'servers'" :size="14" />
      {{ tab === 'group' ? 'Состав' : pages[tab] }}
    </button>
  </nav>
  <GroupSummary v-if="page === 'group'" />
  <Projects v-else-if="page === 'projects'" />
  <Applications v-else-if="page === 'apps'" />
  <Docker v-else-if="page === 'docker'" />
  <Servers v-else-if="page === 'servers'" :key="current?.navigation" />
  <WlDialog v-model:visible="picking" header="Добавить приложение" width="min(800px, 94vw)" dismissible>
    <Applications v-if="picking" picker @added="picking = false" />
  </WlDialog>
</template>

<style scoped>
.add { color:var(--wl-palette-on-accent); font-weight:600 }
nav { gap:4px; border-bottom:1px solid var(--line); margin-bottom:16px; flex-wrap:wrap }
button { gap:6px; font-weight:500; font-size:13.5px; padding:11px 12px; color:var(--wl-text-2); border-bottom:2px solid transparent }
button:last-child { margin-left:auto }
button:hover { color:var(--wl-text); background:var(--wl-bg-hover) }
button[aria-current] { color:var(--wl-text-accent); border-color:var(--mode) }
@media (max-width:820px) { button { padding:10px 7px } }
</style>
